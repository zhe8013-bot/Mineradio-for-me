use super::*;

pub(super) async fn tracks(State(state): State<Arc<ServerState>>, Query(q): Query<Params>) -> Api {
    let id = param(&q, &["id"])
        .map_err(|_| bad_request(json!({"error":"Missing playlist id","tracks":[]})))?;
    let ne = &state.netease;
    let detail = checked(ne.playlist_detail(id).await?)?;
    let offset = number(&q, "offset", 0) as usize;
    let limit = number(&q, "limit", 0).min(1000) as usize;
    playlist_page(id, &detail["playlist"], offset, limit, |ids| async move {
        let body = json!({"c":ids.to_string()});
        checked(ne.eapi_post("/api/v3/song/detail", body).await?)
    })
    .await
}

fn song_id(row: &Value) -> Option<u64> {
    numeric(&text(first(row, &["/id", "/songId", "/trackId", ""]))).ok()
}

async fn playlist_page<F, Fut>(
    id: &str,
    pl: &Value,
    offset: usize,
    requested: usize,
    mut fetch: F,
) -> Api
where
    F: FnMut(Value) -> Fut,
    Fut: Future<Output = Result<Value, Failure>>,
{
    let embedded = list(pl, &["/tracks"]);
    let index = list(pl, &["/trackIds"]);
    let rows = if index.is_empty() { embedded } else { index };
    if !pl.is_object()
        || (index.is_empty() && pl["trackCount"].as_u64().unwrap_or(0) > embedded.len() as u64)
    {
        return Err(UPSTREAM);
    }
    let total = rows.len();
    let paged = requested > 0 || offset > 0;
    let limit = if requested > 0 {
        requested
    } else if paged {
        48
    } else {
        total
    };
    // The embedded tracks may be a preview. Page by index positions even if a
    // removed song has no details or the detail service reorders the batch.
    let by_id: HashMap<_, _> = embedded
        .iter()
        .filter_map(|row| Some((song_id(row)?, row)))
        .collect();
    let mut next = offset;
    let tracks = loop {
        let page = &rows[next.min(total)..next.saturating_add(limit).min(total)];
        next = next.saturating_add(page.len());
        let ids: Vec<_> = page.iter().filter_map(song_id).collect();
        let missing: Vec<_> = ids
            .iter()
            .filter(|id| !by_id.contains_key(id))
            .map(|id| json!({"id":id}))
            .collect();
        let mut details = HashMap::new();
        for batch in missing.chunks(500) {
            let result = fetch(json!(batch)).await?;
            let songs = first(&result, &["/songs", "/tracks"])
                .as_array()
                .ok_or(UPSTREAM)?;
            for song in songs {
                if let Some(id) = song_id(song) {
                    details.insert(id, map_netease_song(song));
                }
            }
        }
        let tracks: Vec<_> = ids
            .iter()
            .filter_map(|id| {
                by_id
                    .get(id)
                    .map(|s| map_netease_song(s))
                    .or_else(|| details.get(id).cloned())
            })
            .collect();
        // The renderer treats an empty page as end-of-list.
        if !tracks.is_empty() || next >= total {
            break tracks;
        }
    };
    Ok(Json(json!({
        "playlist": {"id":id, "name":text(&pl["name"]), "cover":text(&pl["coverImgUrl"]), "trackCount":total},
        "tracks":tracks,"total":total,"partial":paged,"offset":offset,"limit":limit,
        "nextOffset":next,"hasMore":next<total,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_fully_unavailable_page_does_not_hide_the_rest_of_the_playlist() {
        let pl = json!({"trackIds":[1,2,3,4],"tracks":[{"id":3}]});
        let Json(page) = playlist_page("test", &pl, 0, 2, |_| async { Ok(json!({"songs":[]})) })
            .await
            .unwrap();
        assert_eq!(page["tracks"][0]["id"], 3);
        assert_eq!(page["nextOffset"], 4);
        assert_eq!(page["hasMore"], false);
    }

    #[tokio::test]
    async fn page_fills_only_missing_metadata_and_advances_past_deleted_songs() {
        let pl = json!({"trackIds":[1,{"id":"2"},{"songId":3},{"id":4},{"trackId":5},6],
            "tracks":[{"id":1},{"id":2,"name":"embedded"}]});
        let Json(page) = playlist_page("test", &pl, 1, 4, |ids| async move {
            assert_eq!(ids, json!([{"id":3},{"id":4},{"id":5}]));
            Ok(json!({"songs":[{"id":5},{"id":3}]}))
        })
        .await
        .unwrap();
        assert_eq!(page["total"], 6);
        assert_eq!(page["nextOffset"], 5);
        assert_eq!(page["hasMore"], true);
        assert_eq!(page["tracks"][0]["name"], "embedded");
        assert_eq!(page["tracks"][1]["id"], 3);
        assert_eq!(page["tracks"][2]["id"], 5);
        assert_eq!(page["tracks"].as_array().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn complete_embedded_list_needs_no_lookup_and_failed_lookup_is_not_empty_success() {
        let fail = |_| async { Err(UPSTREAM) };
        let Json(page) = playlist_page("test", &json!({"tracks":[{"id":7}]}), 0, 0, fail)
            .await
            .unwrap();
        assert_eq!(page["tracks"][0]["id"], 7);
        assert_eq!(page["hasMore"], false);
        assert!(
            playlist_page("test", &json!({"trackIds":[1]}), 0, 0, fail)
                .await
                .is_err()
        );
    }

    // The live handler loads remote metadata before parsing the query. Check its
    // wiring as well as exercising the real number() and playlist_page() offline.
    #[test]
    fn playlist_page_handler_forwards_bounded_query() {
        let handler = include_str!("playlist.rs")
            .split_once("fn song_id(")
            .unwrap()
            .0;
        let compact = |s: &str| s.split_whitespace().collect::<String>();
        assert!(compact(handler).contains(&compact(
            r#"
            let offset = number(&q, "offset", 0) as usize;
            let limit = number(&q, "limit", 0).min(1000) as usize;
            playlist_page(id, &detail["playlist"], offset, limit,
        "#
        )));
    }

    async fn fixture_page(data: &Value, query: &Params) -> Result<Value, Failure> {
        let offset = number(query, "offset", 0) as usize;
        let limit = number(query, "limit", 0).min(1000) as usize;
        let Json(page) = playlist_page("p", &data["playlist"], offset, limit, |ids| async move {
            assert_eq!(ids, json!([{"id":2}]));
            Ok(json!({"songs":[]}))
        })
        .await?;
        Ok(page)
    }

    #[tokio::test]
    async fn playlist_pages_follow_index_positions() {
        let fixtures = crate::tests::offline_contracts();
        for row in fixtures["pages"].as_array().unwrap() {
            let q = serde_json::from_value(row["query"].clone()).unwrap();
            let page = fixture_page(&fixtures, &q).await.unwrap();
            let ids: Vec<_> = page["tracks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| &t["id"])
                .collect();
            assert_eq!(json!(ids), row["rust"]["ids"]);
            assert_eq!(page["playlist"]["trackCount"], row["rust"]["total"]);
            for key in [
                "total",
                "offset",
                "limit",
                "nextOffset",
                "hasMore",
                "partial",
            ] {
                assert_eq!(page[key], row["rust"][key], "{key}: {row}");
            }
        }
    }

    #[tokio::test]
    async fn playlist_page_defaults_each_query_parameter_independently() {
        let data = json!({"playlist": {
            "name": "Mix", "coverImgUrl": "cover.png",
            "tracks": [{"id": 1}, {"id": 3}]
        }});
        let track = |id: u32| {
            json!({
                "provider": "netease", "source": "netease", "type": "song", "id": id,
                "name": "", "artist": "", "artists": [], "artistId": null, "album": "",
                "albumId": "", "cover": "", "duration": 0, "popularity": 0.0,
                "searchRank": null, "fee": null
            })
        };
        let playlist = json!({"id": "p", "name": "Mix", "cover": "cover.png", "trackCount": 2});
        let whole = json!({
            "playlist": playlist, "tracks": [track(1), track(3)], "total": 2,
            "partial": false, "offset": 0, "limit": 2, "nextOffset": 2, "hasMore": false
        });
        let first = json!({
            "playlist": playlist, "tracks": [track(1)], "total": 2,
            "partial": true, "offset": 0, "limit": 1, "nextOffset": 1, "hasMore": true
        });
        let tail = json!({
            "playlist": playlist, "tracks": [track(3)], "total": 2,
            "partial": true, "offset": 1, "limit": 48, "nextOffset": 2, "hasMore": false
        });
        let overflow = format!("{}0", usize::MAX);
        for raw in [
            None,
            Some(""),
            Some("0"),
            Some("-1"),
            Some("bad"),
            Some("4294967296"),
            Some(&overflow),
        ] {
            let mut query = HashMap::new();
            if let Some(value) = raw {
                query.insert("offset".into(), value.to_owned());
                query.insert("limit".into(), value.to_owned());
            }
            assert_eq!(
                fixture_page(&data, &query).await.unwrap(),
                whole,
                "{query:?}"
            );
            for (key, expected) in [("limit", &first), ("offset", &tail)] {
                let mut mixed = query.clone();
                mixed.insert(key.into(), "1".into());
                assert_eq!(
                    &fixture_page(&data, &mixed).await.unwrap(),
                    expected,
                    "{mixed:?}"
                );
            }
        }
    }

    #[tokio::test]
    async fn playlist_page_bounds_preserve_the_requested_offset_and_actual_slice() {
        let tracks: Vec<_> = (1..=1002).map(|id| json!({"id": id})).collect();
        let data = json!({"playlist": {"tracks": tracks}});
        // The 1000-track cap applies only to an explicit limit.
        let whole = fixture_page(&data, &HashMap::new()).await.unwrap();
        assert_eq!(whole["partial"], false);
        assert_eq!(whole["limit"], 1002);
        assert_eq!(whole["tracks"].as_array().unwrap().len(), 1002);
        assert_eq!(whole["nextOffset"], 1002);
        assert_eq!(whole["hasMore"], false);

        for (offset, limit, expected_limit, next, more) in [
            (1, None, 48, 49, true),
            (0, Some("1000"), 1000, 1000, true),
            (1, Some("1001"), 1000, 1001, true),
            (1001, Some("2"), 2, 1002, false),
            (1003, Some("1"), 1, 1003, false),
            (u32::MAX as usize, Some("2"), 2, u32::MAX as usize, false),
        ] {
            let mut query = HashMap::from([("offset".into(), offset.to_string())]);
            if let Some(value) = limit {
                query.insert("limit".into(), value.to_owned());
            }
            let page = fixture_page(&data, &query).await.unwrap();
            let ids: Vec<_> = page["tracks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| &t["id"])
                .collect();
            assert_eq!(
                json!(ids),
                json!((offset..next).map(|i| i + 1).collect::<Vec<_>>()),
                "{query:?}"
            );
            assert_eq!(page["total"], 1002);
            assert_eq!(page["playlist"]["trackCount"], 1002);
            assert_eq!(page["partial"], true);
            assert_eq!(page["offset"], offset);
            assert_eq!(page["limit"], expected_limit);
            assert_eq!(page["nextOffset"], next);
            assert_eq!(page["hasMore"], more);
        }
    }

    #[tokio::test]
    async fn playlist_page_without_track_details_has_empty_defaults() {
        let empty = json!({
            "playlist": {"id": "p", "name": "", "cover": "", "trackCount": 0},
            "tracks": [], "total": 0, "partial": false, "offset": 0,
            "limit": 0, "nextOffset": 0, "hasMore": false
        });
        for data in [
            json!({"playlist": {}}),
            json!({"playlist": {"tracks": null, "name": null, "coverImgUrl": null}}),
            json!({"playlist": {"tracks": []}}),
        ] {
            assert_eq!(
                fixture_page(&data, &HashMap::new()).await.unwrap(),
                empty,
                "{data}"
            );
        }
    }

    #[tokio::test]
    async fn playlist_page_distinguishes_missing_incomplete_and_unavailable_lists() {
        for data in [
            json!({}),
            json!({"playlist":{"trackCount":2,"tracks":[{"id":1}]}}),
        ] {
            assert!(matches!(
                fixture_page(&data, &Params::new()).await,
                Err(Failure::Code(
                    StatusCode::BAD_GATEWAY,
                    "PROVIDER_UNAVAILABLE"
                ))
            ));
        }
        let data = json!({"playlist":{"trackIds":[2]}});
        assert_eq!(
            fixture_page(&data, &Params::new()).await.unwrap(),
            json!({
                "playlist":{"id":"p","name":"","cover":"","trackCount":1},
                "tracks":[], "total":1, "partial":false, "offset":0,
                "limit":1, "nextOffset":1, "hasMore":false
            })
        );
    }

    #[tokio::test]
    async fn playlist_page_internal_offset_saturates_beyond_query_range() {
        let pl = json!({"tracks":[{"id":1}]});
        let Json(page) = playlist_page("p", &pl, usize::MAX, 2, |_| async { Err(UPSTREAM) })
            .await
            .unwrap();
        assert_eq!(page["tracks"], json!([]));
        assert_eq!(page["total"], 1);
        assert_eq!(page["offset"], usize::MAX);
        assert_eq!(page["limit"], 2);
        assert_eq!(page["nextOffset"], usize::MAX);
        assert_eq!(page["hasMore"], false);
        assert_eq!(page["partial"], true);
    }
}
