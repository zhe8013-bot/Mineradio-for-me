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
}
