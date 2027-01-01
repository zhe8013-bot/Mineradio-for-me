use super::*;

pub(super) fn routes() -> Router<Arc<ServerState>> {
    Router::new()
        .route("/api/qq/lyric", get(qq))
        .route("/api/qq/song/url", get(qq))
        .route("/api/qq/song/comments", get(qq))
        .route("/api/qq/artist/detail", get(qq))
        .route("/api/qq/album/detail", get(qq))
        .route("/api/qq/user/playlists", get(qq))
        .route("/api/qq/playlist/tracks", get(qq))
        .route("/api/qishui/lyric", get(qishui))
        .route("/api/qishui/song/url", get(qishui))
        .route("/api/qishui/song/comments", get(qishui).post(qishui_write))
        .route("/api/qishui/search", get(qishui))
        .route("/api/qishui/feed", get(qishui))
        .route("/api/qishui/user/playlists", get(qishui))
        .route("/api/qishui/playlist/tracks", get(qishui))
        .route("/api/qishui/song/like/check", get(qishui))
        .route("/api/qishui/song/like", post(qishui_write))
        .route("/api/qishui/album/collect", post(qishui_write))
        .route("/api/qishui/playlist/collect", post(qishui_write))
        .route("/api/qishui/playlist/add-song", post(qishui_write))
        .route("/api/kugou/lyric", get(kugou))
        .route("/api/kugou/song/url", get(kugou))
        .route("/api/kugou/recommendations", get(kugou))
        .route("/api/kugou/user/playlists", get(kugou))
        .route("/api/kugou/playlist/tracks", get(kugou))
        .route("/api/kugou/song/like/check", get(kugou))
        .route("/api/kugou/song/like", post(kugou_write))
        .route("/api/kugou/playlist/add-song", post(kugou_write))
}

fn track(provider: &str, v: &Value) -> Value {
    if provider == "qishui" {
        return qishui_track(v);
    }
    let v = first(
        v,
        &[
            "/media/track",
            "/entity/track",
            "/track",
            "/musicData",
            "/songInfo",
            "/songinfo",
            "/track_info",
            "/song/track",
            "/song",
            "",
        ],
    );
    let artists = list(
        v,
        &["/artists", "/singer", "/singers", "/singerinfo", "/Singers"],
    );
    let names = artists
        .iter()
        .map(|a| text(first(a, &["/name", "/SingerName"])))
        .collect::<Vec<_>>()
        .join(" / ");
    let mut song = json!({"type":"song","source":provider,"provider":provider,
        "name":first(v,&["/name","/title","/songname","/SongName","/filename"]),
        "artist":if names.is_empty(){text(first(v,&["/artist/name","/SingerName","/singername"]))}else{names},
        "artistId":artists.first().map(|a|first(a,&["/mid","/id"])),"artists":artists,
        "album":first(v,&["/album/name","/albumname","/albuminfo/name","/AlbumName"]),
        "albumId":first(v,&["/album/id","/album_id","/AlbumID","/albuminfo/id"]),
        "duration":first(v,&["/duration","/timelen","/duration_ms"]),
        "cover":first(v,&["/album/url_cover/urls/0","/url_cover/urls/0","/cover_url","/cover","/img","/Image"])});
    match provider {
        "qq" => {
            let mid = first(v, &["/mid", "/songmid"]);
            let album = text(first(v, &["/album/mid", "/albummid"]));
            song["id"] = first(v, &["/mid", "/songmid", "/id", "/songid"]).clone();
            song["mid"] = mid.clone();
            song["artistMid"] = artists
                .first()
                .map(|a| a["mid"].clone())
                .unwrap_or_default();
            song["type"] = json!("qq");
            song["songId"] = first(v, &["/id", "/songid"]).clone();
            song["qqId"] = song["songId"].clone();
            song["mediaMid"] = first(v, &["/file/media_mid", "/strMediaMid"]).clone();
            song["albumMid"] = json!(album);
            song["duration"] = json!(v["interval"].as_u64().unwrap_or(0).saturating_mul(1000));
            if !album.is_empty() {
                song["cover"] = json!(format!(
                    "https://y.gtimg.cn/music/photo_new/T002R300x300M000{album}.jpg"
                ))
            }
        }
        "kugou" => {
            let hash = first(v, &["/hash", "/FileHash", "/filehash"]);
            song["id"] = hash.clone();
            song["hash"] = hash.clone();
            song["fileHash"] = hash.clone();
            song["albumAudioId"] =
                first(v, &["/album_audio_id", "/MixSongID", "/mixsongid"]).clone();
            song["fileId"] = first(v, &["/fileid", "/file_id"]).clone();
            song["cover"] = json!(text(&song["cover"]).replace("{size}", "400"));
            if let Some(d) = first(v, &["/Duration", "/duration"]).as_u64() {
                song["duration"] = json!(d.saturating_mul(1000))
            }
        }
        _ => {}
    }
    song
}
fn qishui_track(raw: &Value) -> Value {
    let entity = first(raw, &["/entity", "/data", ""]);
    let media = first(entity, &["/media", ""]);
    let track = first(
        media,
        &["/track_wrapper/track", "/track_entity", "/track", ""],
    );
    let base = first(track, &["/base_info", ""]);
    let related = first(track, &["/related_info", ""]);
    let id = [base, track, media, raw]
        .iter()
        .map(|row| {
            text(first(
                row,
                &["/id", "/track_id", "/media_id", "/item_id", "/song_id"],
            ))
        })
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let artists = [related, base, &track["display_info"], track, media]
        .into_iter()
        .map(|v| list(v, &["/artist_links", "/artists"]))
        .find(|rows| !rows.is_empty())
        .unwrap_or_default();
    let names = artists
        .iter()
        .map(|v| text(first(v, &["/name", "/display_name", "/artist_name"])))
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>()
        .join(" / ");
    let album = [related, base, track]
        .into_iter()
        .map(|v| first(v, &["/album_link", "/album"]))
        .find(|v| v.is_object())
        .unwrap_or(&Value::Null);
    let cover = [album, base, &track["display_info"], track, media, raw]
        .into_iter()
        .map(|v| {
            text(first(
                v,
                &[
                    "/url_cover/urls/0",
                    "/cover_url/urls/0",
                    "/cover/urls/0",
                    "/cover_url",
                    "/cover",
                    "/img",
                ],
            ))
        })
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let album_id = first(album, &["/id", "/album_id"]);
    json!({"type":"qishui","source":"qishui","provider":"qishui","id":id,"providerSongId":id,
        "name":first(base,&["/name","/title","/songname"]),
        "artist":if names.is_empty(){text(first(base,&["/artist/name","/artist_name","/author","/singername"]))}else{names},
        "artists":artists,"artistId":artists.first().map(|a|text(first(a,&["/id","/artist_id"]))),
        "album":first(album,&["/name","/title"]).as_str().or_else(||base["album_name"].as_str()),
        "albumId":text(if album_id.is_null() { &base["album_id"] } else { album_id }),"cover":cover,
        "duration":first(base,&["/duration_ms","/duration","/timelen"])})
}
pub(crate) fn songs(source: &str, rows: &[Value]) -> Vec<Value> {
    rows.iter()
        .map(|v| track(source, v))
        .filter(|v| !text(&v["id"]).is_empty())
        .collect()
}
fn playlist(source: &str, v: &Value) -> Value {
    let v = first(v, &["/playlist", "/entity/playlist", ""]);
    let id = first(v, &["/tid", "/dissid", "/listid", "/playlist_id", "/id"]);
    json!({"provider":source,"source":source,"id":if source == "qishui" && !id.is_null() {json!(text(id))} else {id.clone()},
        "name":first(v,&["/dirname","/dissname","/title","/name","/listname"]),"trackCount":first(v,&["/song_cnt","/songnum","/count","/track_count","/total"]),
        "cover":text(first(v,&["/logo","/pic","/img","/cover/urls/0","/url_cover/urls/0","/cover_url"])).replace("{size}","240")})
}
fn comment_time_ms(row: &Value) -> u64 {
    let time = text(first(
        row,
        &["/time", "/commenttime", "/create_time", "/createTime"],
    ))
    .parse::<u64>()
    .unwrap_or_default();
    if time < 10_000_000_000 {
        time * 1000
    } else {
        time
    }
}
fn comments(provider: &str, rows: &[Value], total: &Value) -> Json<Value> {
    let comments:Vec<_>=rows.iter().map(|v|json!({"id":first(v,&["/commentid","/id","/comment_id"]),"content":first(v,&["/rootcommentcontent","/text","/content"]),
        "likedCount":first(v,&["/praisenum","/digg_count","/like_count"]),"time":comment_time_ms(v),
        "user":{"nickname":first(v,&["/nick","/user/nickname","/author/nickname"]),"avatar":first(v,&["/avatarurl","/user/avatar_thumb/urls/0"])}})).collect();
    Json(json!({"provider":provider,"comments":comments,"total":total}))
}
fn stream(provider: &str, url: &str, trial: bool) -> Json<Value> {
    let playable = url.starts_with("https://") || url.starts_with("http://");
    Json(
        json!({"provider":provider,"url":if playable{Some(url)}else{None},"playable":playable,"trial":trial,
        "message":if playable{""}else{"平台未返回可用播放地址"}}),
    )
}
async fn qq(
    State(s): State<Arc<ServerState>>,
    OriginalUri(uri): OriginalUri,
    Query(q): Query<Params>,
) -> Api {
    let (limit, offset) = page(&q);
    let uin = s.qq.extract_uin();
    let id = || {
        param(
            &q,
            match uri.path() {
                "/api/qq/album/detail" => &["mid", "albummid", "albumMid", "id"],
                "/api/qq/artist/detail" => &["mid", "singermid", "singerMid", "id"],
                "/api/qq/playlist/tracks" => &["id", "disstid"],
                "/api/qq/lyric" => &["mid", "songmid", "id", "qqId"],
                _ => &["mid", "id"],
            },
        )
    };
    let get = |path: &str| {
        s.http
            .client
            .get(format!("https://c.y.qq.com/{path}"))
            .header("Referer", "https://y.qq.com/")
            .header("Cookie", s.qq.cookie())
            .query(&[
                ("format", "json"),
                ("platform", "yqq.json"),
                ("inCharset", "utf8"),
                ("outCharset", "utf-8"),
                ("loginUin", uin.as_str()),
            ])
    };
    match uri.path() {
        "/api/qq/album/detail" if id().is_err() => Err(bad_request(
            json!({"provider":"qq","error":"MISSING_ALBUM_MID","album":null,"songs":[]}),
        )),
        "/api/qq/artist/detail" if id().is_err() => Err(bad_request(
            json!({"provider":"qq","error":"MISSING_SINGER_MID","artist":null,"songs":[]}),
        )),
        "/api/qq/lyric" if id().is_err() => Err(bad_request(
            json!({"provider":"qq","error":"Missing QQ song mid or id","lyric":""}),
        )),
        "/api/qq/song/comments"
            if param(&q, &["id", "qqId", "songId", "mid", "songmid"]).is_err() =>
        {
            Ok(Json(
                json!({"provider":"qq","error":"Missing QQ song id","comments":[]}),
            ))
        }
        "/api/qq/song/url" if id().is_err() => Ok(Json(
            json!({"provider":"qq","url":"","error":"MISSING_MID","message":"Missing QQ song mid"}),
        )),
        "/api/qq/playlist/tracks" if uin.is_empty() => {
            Ok(Json(json!({"loggedIn":false,"provider":"qq","tracks":[]})))
        }
        "/api/qq/lyric" => {
            let field = if param(&q, &["mid", "songmid"]).is_ok() {
                "songmid"
            } else {
                "musicid"
            };
            let v: Value = get("lyric/fcgi-bin/fcg_query_lyric_new.fcg")
                .query(&[(field, id()?), ("nobase64", "1"), ("songtype", "0")])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            Ok(Json(json!({"lyric":v["lyric"],"tlyric":v["trans"]})))
        }
        "/api/qq/song/url" => {
            let v=s.qq.musicu_post(json!({"comm":{"uin":uin,"format":"json","ct":24,"cv":0},"req_0":{"module":"vkey.GetVkeyServer","method":"CgiGetVkey","param":{
                "guid":chrono::Utc::now().timestamp().to_string(),"songmid":[id()?],"songtype":[0],"uin":uin,"loginflag":if uin.is_empty(){0}else{1},"platform":"20"}}})).await?;
            let data = &v["req_0"]["data"];
            let info = &data["midurlinfo"][0];
            let purl = text(&info["purl"]);
            let base = text(&data["sip"][0]);
            let url = if purl.is_empty() || purl.starts_with("http") {
                purl
            } else {
                format!("{base}{purl}")
            };
            Ok(stream("qq", &url, info["ispreview"] == 1))
        }
        "/api/qq/album/detail" => {
            let v: Value = get("v8/fcg-bin/fcg_v8_album_info_cp.fcg")
                .query(&[("albummid", id()?)])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let data = &v["data"];
            if data.is_null() {
                return Err(UPSTREAM);
            }
            Ok(Json(
                json!({"provider":"qq","album":{"id":id()?,"mid":id()?,"name":data["name"],"artist":data["singername"],"desc":data["desc"],
                "cover":format!("https://y.gtimg.cn/music/photo_new/T002R300x300M000{}.jpg",id()?)},"songs":songs("qq",list(data,&["/list"]))}),
            ))
        }
        "/api/qq/artist/detail" => {
            let v=s.qq.musicu_post(json!({"singer":{"module":"music.web_singer_info_svr","method":"get_singer_detail_info",
                "param":{"sort":5,"singermid":id()?,"sin":offset,"num":limit}}})).await?;
            let data = &v["singer"]["data"];
            if data.is_null() {
                return Err(UPSTREAM);
            }
            Ok(Json(
                json!({"provider":"qq","artist":{"id":id()?,"mid":id()?,"name":first(data,&["/singer_info/name","/singer_name","/singer_info/singer_name"]),
                "cover":format!("https://y.gtimg.cn/music/photo_new/T001R300x300M000{}.jpg",id()?)},"songs":songs("qq",list(data,&["/songlist","/song_list","/list"]))}),
            ))
        }
        "/api/qq/song/comments" => {
            // Older saved songs only carry the alphanumeric mid.
            let topid = match param(&q, &["id", "qqId", "songId"]).and_then(numeric) {
                Ok(id) => id,
                Err(_) => {
                    let mid = param(&q, &["mid", "songmid"])?;
                    let v =
                        s.qq.musicu_post(json!({"songinfo":{
                        "module":"music.pf_song_detail_svr","method":"get_song_detail_yqq",
                        "param":{"song_mid":mid}}}))
                            .await?;
                    let track = &v["songinfo"]["data"]["track_info"];
                    numeric(&text(first(track, &["/id", "/songid"]))).map_err(|_| UPSTREAM)?
                }
            }
            .to_string();
            let v: Value = get("base/fcgi-bin/fcg_global_comment_h5.fcg")
                .query(&[
                    ("topid", topid.as_str()),
                    ("cid", "205360772"),
                    ("reqtype", "2"),
                    ("biztype", "1"),
                    ("cmd", "8"),
                    ("pagenum", &(offset / limit).to_string()),
                    ("pagesize", &limit.to_string()),
                ])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let hot = list(&v, &["/hot_comment/commentlist"]);
            let normal = list(&v, &["/comment/commentlist"]);
            if !v["comment"]["commentlist"].is_array() && hot.is_empty() {
                return Err(UPSTREAM);
            }
            Ok(comments(
                "qq",
                if offset == 0 && !hot.is_empty() {
                    hot
                } else {
                    normal
                },
                &v["comment"]["commenttotal"],
            ))
        }
        "/api/qq/user/playlists" => {
            if uin.is_empty() {
                return Ok(Json(
                    json!({"provider":"qq","loggedIn":false,"playlists":[]}),
                ));
            }
            let v: Value = get("rsc/fcgi-bin/fcg_user_created_diss")
                .query(&[
                    ("hostuin", &uin),
                    ("sin", &offset.to_string()),
                    ("size", &limit.to_string()),
                ])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let rows: Vec<_> = list(&v, &["/data/disslist"])
                .iter()
                .map(|p| playlist("qq", p))
                .collect();
            Ok(Json(
                json!({"provider":"qq","loggedIn":true,"playlists":rows,"hasMore":rows.len()==limit as usize,
                    "nextOffset":offset as usize+rows.len()}),
            ))
        }
        _ => {
            let v: Value = get("qzone/fcg-bin/fcg_ucc_getcdinfo_byids_cp.fcg")
                .query(&[("disstid", id()?), ("type", "1"), ("onlysong", "0")])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let data = &v["cdlist"][0];
            if data.is_null() {
                return Err(UPSTREAM);
            }
            let rows = list(data, &["/songlist"]);
            let end = (offset + limit) as usize;
            let rows_page = rows
                .get(offset as usize..end.min(rows.len()))
                .unwrap_or_default();
            Ok(Json(
                json!({"playlist":playlist("qq",data),"tracks":songs("qq",rows_page),"hasMore":end<rows.len(),"total":rows.len(),"nextOffset":offset as usize+rows_page.len()}),
            ))
        }
    }
}

pub(super) async fn qs_request(
    s: &ServerState,
    path: &str,
    args: Value,
    write: bool,
) -> Result<Value, Failure> {
    let url = format!("https://api.qishui.com/luna/pc/{path}");
    let req = if write {
        s.http.client.post(url).json(&args)
    } else {
        s.http.client.get(url).query(&args)
    };
    let data: Value = req
        .header("Cookie", s.qishui.cookie())
        .header("Referer", "https://www.qishui.com/")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let code = first(&data, &["/status_code", "/status/code", "/code"]);
    if code == 0 || code == 200 || (!write && code.is_null() && data["data"].is_object()) {
        Ok(data)
    } else {
        Err(UPSTREAM)
    }
}
async fn qishui(
    State(s): State<Arc<ServerState>>,
    OriginalUri(uri): OriginalUri,
    Query(q): Query<Params>,
) -> Api {
    let (limit, offset) = page(&q);
    let cursor = q
        .get("cursor")
        .cloned()
        .unwrap_or_else(|| offset.to_string());
    let id = || param(&q, &["id", "trackId"]);
    let path = uri.path();
    let logged_in = s.qishui.has_login_cookie();
    let feed =
        path == "/api/qishui/playlist/tracks" && id().unwrap_or("qishui-feed") == "qishui-feed";
    match path {
        "/api/qishui/lyric" if id().is_err() => {
            return Ok(Json(
                json!({"provider":"qishui","lyric":"","tlyric":"","source":"none","error":"Missing Qishui id"}),
            ));
        }
        "/api/qishui/song/comments" if id().is_err() => {
            return Ok(Json(
                json!({"provider":"qishui","id":"","comments":[],"total":0,"error":"Missing Qishui track id"}),
            ));
        }
        "/api/qishui/song/url" if id().is_err() => {
            return Ok(Json(
                json!({"provider":"qishui","playbackMode":"recommend-match","url":"","playable":false,"trial":false,"loggedIn":logged_in,"playbackKeyReady":false,"restriction":{"provider":"qishui","category":"missing_id","action":"switch_source","message":"Missing Qishui track id","playbackMode":"recommend-match","scope":"luna.openapi.platform.play_core"},"reason":"missing_id","message":"Missing Qishui track id"}),
            ));
        }
        "/api/qishui/search" if param(&q, &["keywords", "q"]).is_err() => {
            return Ok(Json(
                json!({"provider":"qishui","configured":logged_in,"songs":[],"message":s.qishui.status_snapshot()["message"]}),
            ));
        }
        _ => {}
    }
    if !logged_in {
        match path {
            "/api/qishui/feed" => {
                return Ok(Json(
                    json!({"provider":"qishui","configured":false,"songs":[],"error":"QISHUI_TOKEN_REQUIRED","message":s.qishui.status_snapshot()["message"]}),
                ));
            }
            "/api/qishui/playlist/tracks" if feed => {
                return Ok(Json(
                    json!({"provider":"qishui","loggedIn":false,"configured":false,"playlist":{"provider":"qishui","source":"qishui","type":"playlist","id":"qishui-feed","name":"汽水推荐","cover":"","trackCount":0,"playCount":0,"creator":"汽水音乐","subscribed":false,"virtual":true,"playbackMode":"recommend-match"},"tracks":[],"total":0,"error":"QISHUI_TOKEN_REQUIRED","message":s.qishui.status_snapshot()["message"]}),
                ));
            }
            "/api/qishui/user/playlists" => {
                return Ok(Json(json!({"provider":"qishui","loggedIn":false,
                "configured":false,"playlists":[],"error":"QISHUI_TOKEN_REQUIRED",
                "message":s.qishui.status_snapshot()["message"]})));
            }
            "/api/qishui/song/like/check" => {
                let ids: Vec<_> = q
                    .get("ids")
                    .or_else(|| q.get("id"))
                    .into_iter()
                    .flat_map(|v| v.split(','))
                    .map(str::trim)
                    .filter(|id| !id.is_empty())
                    .collect();
                return Ok(Json(
                    json!({"provider":"qishui","loggedIn":false,"ids":ids,"liked":{},"complete":false,"error":"QISHUI_COOKIE_REQUIRED"}),
                ));
            }
            _ => {}
        }
    }
    let (endpoint, args) = match path {
        "/api/qishui/search" => (
            "search/track",
            json!({"q":param(&q,&["keywords","q"])?,"count":limit,"cursor":cursor,"search_method":"input"}),
        ),
        "/api/qishui/feed" => (
            "feed/song-tab",
            json!({"cursor":cursor,"cnt":limit,"count":limit}),
        ),
        "/api/qishui/playlist/tracks" if feed => {
            ("feed/song-tab", json!({"cursor":cursor,"count":limit}))
        }
        "/api/qishui/playlist/tracks" => (
            "playlist/detail",
            json!({"playlist_id":id()?.trim_start_matches("qishui:"),"cursor":cursor,"count":limit}),
        ),
        "/api/qishui/user/playlists" => (
            "me/collection/mixed",
            json!({"cursor":cursor,"count":limit}),
        ),
        "/api/qishui/song/like/check" => ("me/collection/media", json!({"cursor":0,"count":100})),
        "/api/qishui/song/comments" => (
            "comments",
            json!({"group_id":id()?,"group_type":0,"count":limit,"cursor":cursor}),
        ),
        _ => ("track_v2", json!({"track_id":id()?,"media_type":"track"})),
    };
    let v = qs_request(&s, endpoint, args, false).await?;
    let data = first(&v, &["/data", ""]);
    let rows = list(
        data,
        &[
            "/search_result/items",
            "/search_result/tracks",
            "/playlist/media_resources",
            "/media_resources",
            "/medias",
            "/media",
            "/media_list",
            "/track_list",
            "/song_list",
            "/items",
            "/list",
            "/tracks",
            "/playlists",
            "/comments",
            "/songs",
            "",
        ],
    );
    let tracks = songs("qishui", rows);
    let next = text(first(data, &["/next_cursor", "/nextCursor"]));
    let more = first(data, &["/has_more", "/hasMore"]);
    let has_more =
        (*more == true || *more == 1) && !rows.is_empty() && !next.is_empty() && next != cursor;
    match path {
        "/api/qishui/user/playlists" => Ok(Json(
            json!({"provider":"qishui","loggedIn":true,"playlists":rows.iter().map(|p|playlist("qishui",p)).filter(|p|!p["id"].is_null()).collect::<Vec<_>>(),
                "hasMore":has_more,"nextCursor":next,"nextOffset":offset as usize+rows.len()}),
        )),
        "/api/qishui/song/like/check" => {
            let mut liked = json!({});
            for id in batch_ids(&q, &["ids", "id"], 40)? {
                if tracks.iter().any(|t| t["id"] == id) {
                    liked[id] = json!(true)
                } else if data["has_more"] == false {
                    liked[id] = json!(false)
                }
            }
            Ok(Json(
                json!({"provider":"qishui","loggedIn":true,"liked":liked,"complete":data["has_more"]==false}),
            ))
        }
        "/api/qishui/song/comments" => Ok(comments("qishui", rows, &data["total"])),
        "/api/qishui/lyric" => Ok(Json(
            json!({"lyric":first(data,&["/track/lyrics/content","/track/lyric/content","/lyrics/content","/lyric/content","/lyric"]),"tlyric":data["translation"]}),
        )),
        "/api/qishui/song/url" => Ok(stream(
            "qishui",
            &text(first(
                data,
                &[
                    "/track/play_url",
                    "/play_url",
                    "/audio/url",
                    "/track/audio/url",
                ],
            )),
            data["is_preview"] == true,
        )),
        "/api/qishui/playlist/tracks" => Ok(Json(
            json!({"playlist":playlist("qishui",data),"tracks":tracks,
                "nextCursor":next,"nextOffset":offset as usize+rows.len(),"hasMore":has_more}),
        )),
        _ => Ok(Json(
            json!({"provider":"qishui","songs":tracks,"nextCursor":first(data,&["/next_cursor","/search_result/next_cursor"]),"nextOffset":offset as usize+rows.len(),"hasMore":first(data,&["/has_more","/search_result/has_more"])}),
        )),
    }
}
fn qishui_target(path: &str, body: &Value, q: &Params) -> Result<String, Failure> {
    let fields: &[&str] = match path {
        "/api/qishui/album/collect" => &["/id", "/albumId"],
        "/api/qishui/playlist/collect" => &["/id", "/playlistId"],
        _ => &[
            "/song/providerSongId",
            "/song/trackId",
            "/song/id",
            "/providerSongId",
            "/trackId",
            "/id",
        ],
    };
    if let Some(id) = fields
        .iter()
        .filter_map(|key| body.pointer(key))
        .map(text)
        .find(|s| !s.trim().is_empty())
    {
        return Ok(id);
    }
    param(q, &["id", "trackId"]).map(str::to_owned)
}

#[test]
fn qishui_playlist_id_is_never_the_track_id() {
    let path = "/api/qishui/playlist/add-song";
    let q = Params::new();
    assert!(qishui_target(path, &json!({"playlistId":"42"}), &q).is_err());
    let body = json!({"playlistId":"42","song":{"trackId":"123"}});
    assert_eq!(qishui_target(path, &body, &q).unwrap(), "123");
    assert_eq!(
        qishui_target("/api/qishui/playlist/collect", &body, &q).unwrap(),
        "42"
    );
}

async fn qishui_write(
    State(s): State<Arc<ServerState>>,
    OriginalUri(uri): OriginalUri,
    Query(q): Query<Params>,
    Json(body): Json<Value>,
) -> Api {
    if !s.qishui.has_login_cookie() {
        return Err(Failure::Payload(
            StatusCode::UNAUTHORIZED,
            json!({"provider":"qishui","success":false,"loggedIn":false,"error":"QISHUI_COOKIE_REQUIRED"}),
        ));
    }
    let id = qishui_target(uri.path(), &body, &q)?;
    let on = first(&body, &["/like", "/collected"]) != false;
    let (path, data) = match uri.path() {
        "/api/qishui/song/like" => (
            if on {
                "me/collection/media"
            } else {
                "me/collection/media/delete"
            },
            json!({"media":[{"type":"track","id":id}],"scene":""}),
        ),
        "/api/qishui/album/collect" => (
            if on {
                "me/collection/album"
            } else {
                "me/collection/album/delete"
            },
            json!({"album_ids":[id]}),
        ),
        "/api/qishui/playlist/collect" => (
            if on {
                "me/collection/playlist"
            } else {
                "me/collection/playlist/delete"
            },
            json!({"playlist_ids":[id.trim_start_matches("qishui:")]}),
        ),
        "/api/qishui/playlist/add-song" => {
            let pid = text(first(&body, &["/pid", "/playlistId"]));
            if pid.is_empty() {
                return Err(INVALID);
            }
            (
                "me/playlist/media/append",
                json!({"playlist_id":pid.trim_start_matches("qishui:"),"media":[{"id":id,"type":"track"}]}),
            )
        }
        _ => {
            let content = text(first(&body, &["/text", "/content"]));
            if content.trim().is_empty() {
                return Err(INVALID);
            }
            (
                "comments/create",
                json!({"group_id":id,"text":content,"group_type":0}),
            )
        }
    };
    qs_request(&s, path, data, true).await?;
    Ok(Json(
        json!({"ok":true,"success":true,"id":id,"liked":on,"collected":on,"created":path=="comments/create","provider":"qishui"}),
    ))
}

async fn kg_post(s: &ServerState, path: &str, mut data: Value) -> Result<Value, Failure> {
    let (uid, token) = s.kugou.extract_auth();
    if uid.is_empty() || token.is_empty() {
        return Err(LOGIN);
    }
    let radio = path == "/v1/app_song_list_offset";
    if radio {
        data["uid"] = json!(numeric(&uid)?);
    } else {
        data["userid"] = json!(numeric(&uid)?);
        data["token"] = json!(token);
    }
    let body = data.to_string();
    let params = s.kugou.gateway_params(radio, &body);
    let router = if path == "/v1/app_song_list_offset" {
        "fm.service.kugou.com"
    } else {
        "cloudlist.service.kugou.com"
    };
    let v: Value = s
        .http
        .client
        .post(format!("https://gateway.kugou.com{path}"))
        .header("x-router", router)
        .header("Cookie", s.kugou.cookie())
        .header("Content-Type", "application/json")
        .header("mid", &params["mid"])
        .header("dfid", &params["dfid"])
        .header("clienttime", &params["clienttime"])
        .query(&params)
        .body(body)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    if v["status"] == 1 || v["errcode"] == 0 || v["error_code"] == 0 {
        Ok(v)
    } else {
        Err(UPSTREAM)
    }
}
async fn kg_lists(s: &ServerState) -> Result<Vec<Value>, Failure> {
    let v = kg_post(
        s,
        "/v7/get_all_list",
        json!({"type":2,"page":1,"pagesize":100,"total_ver":979}),
    )
    .await?;
    Ok(kg_playlists(&v))
}

fn kg_list_id(id: &str) -> Result<u64, Failure> {
    if let Some(rest) = id.strip_prefix("collection_") {
        return numeric(rest.split('_').nth(2).ok_or(INVALID)?);
    }
    numeric(id)
}
fn kg_playlist(v: &Value) -> Value {
    let id = [
        "/list_create_listid",
        "/listid",
        "/list_id",
        "/global_collection_id",
        "/id",
        "/specialid",
    ]
    .iter()
    .find_map(|key| kg_list_id(&text(v.pointer(key)?)).ok())
    .map(|n| n.to_string());
    json!({"provider":"kugou","source":"kugou","id":id,"listId":id,
        "name":first(v,&["/name","/listname","/specialname","/title"]),
        "trackCount":first(v,&["/count","/m_count","/song_count","/total","/list_count"]),
        "cover":text(first(v,&["/pic","/img","/imgurl","/sizable_cover","/create_user_pic"])).replace("{size}","240"),
        "default":text(first(v,&["/is_default","/default"]))=="1"})
}

fn kg_playlists(v: &Value) -> Vec<Value> {
    let data = &v["data"];
    let info = first(data, &["/info", ""]);
    let mut seen = std::collections::HashSet::new();
    ["", "/collect", "/love", "/self", "/list", "/lists"]
        .iter()
        .flat_map(|key| list(info, &[key]))
        .chain(list(data, &["/list", "/lists"]))
        .map(kg_playlist)
        .filter(|row| {
            row["id"]
                .as_str()
                .is_some_and(|id| seen.insert(id.to_owned()))
        })
        .collect()
}
fn kg_favorite_id(lists: &[Value]) -> Result<u64, Failure> {
    let item = lists
        .iter()
        .find(|v| {
            let n = text(&v["name"]).to_lowercase();
            n.contains("我喜欢") || n.contains("liked music") || n.contains("my favorite")
        })
        .or_else(|| lists.iter().find(|v| text(&v["name"]).contains("我的收藏")))
        .or_else(|| lists.iter().find(|v| v["default"] == true))
        .or_else(|| lists.iter().find(|v| v["id"] == "1"))
        .ok_or(UPSTREAM)?;
    numeric(&text(&item["id"]))
}

struct KgPage {
    tracks: Vec<Value>,
    total: Option<u64>,
    next: u32,
    more: bool,
}
fn kg_page(v: &Value, limit: u32, offset: u32) -> Result<KgPage, Failure> {
    let data = &v["data"];
    let rows = [
        "/info",
        "/info/file",
        "/info/list",
        "/list",
        "/files",
        "/songs",
        "/lists",
        "/file",
    ]
    .iter()
    .find_map(|key| data.pointer(key)?.as_array())
    .ok_or(UPSTREAM)?;
    let slice = rows.get((offset % limit) as usize..).unwrap_or_default();
    let next = offset + slice.len() as u32;
    let total = text(first(data, &["/count", "/total"])).parse().ok();
    let more =
        !slice.is_empty() && total.map_or(rows.len() == limit as usize, |n| u64::from(next) < n);
    Ok(KgPage {
        tracks: songs("kugou", slice),
        total,
        next,
        more,
    })
}
async fn kg_tracks(s: &ServerState, pid: u64, limit: u32, offset: u32) -> Result<KgPage, Failure> {
    let limit = limit.min(50);
    let v=kg_post(s,"/v4/get_list_all_file",json!({"listid":pid,"page":1+offset/limit,"pagesize":limit,"type":0,"area_code":1,"show_cover":1,"allplatform":1})).await?;
    kg_page(&v, limit, offset)
}

async fn kg_matches(
    s: &ServerState,
    pid: u64,
    ids: &[&str],
) -> Result<(HashMap<String, Value>, bool), Failure> {
    scan_favorites(ids, |offset| kg_tracks(s, pid, 50, offset)).await
}

// Match Electron's bounded scan of both ends. Unknown likes stay unknown.
async fn scan_favorites<F, Fut>(
    ids: &[&str],
    mut fetch: F,
) -> Result<(HashMap<String, Value>, bool), Failure>
where
    F: FnMut(u32) -> Fut,
    Fut: Future<Output = Result<KgPage, Failure>>,
{
    let mut found = HashMap::new();
    let mut last_page = None;
    for step in 0..12u32 {
        let index = match last_page {
            Some(last) if step % 2 == 1 => last - step / 2,
            Some(_) => step / 2,
            None => step,
        };
        let page = fetch(index * 50).await?;
        if step == 0 {
            last_page = page
                .total
                .map(|total| (total.saturating_sub(1) / 50).min(100_000) as u32);
        }
        for song in page.tracks {
            let hash = text(&song["hash"]);
            if let Some(&id) = ids.iter().find(|id| hash.eq_ignore_ascii_case(id)) {
                found.insert(id.to_string(), song);
            }
        }
        if found.len() == ids.len()
            || (last_page.is_none() && !page.more)
            || last_page == Some(step)
        {
            return Ok((found, true));
        }
    }
    Ok((found, false))
}
async fn kugou(
    State(s): State<Arc<ServerState>>,
    OriginalUri(uri): OriginalUri,
    Query(q): Query<Params>,
) -> Api {
    let (limit, offset) = page(&q);
    let hash = || param(&q, &["hash", "id"]);
    let (uid, token) = s.kugou.extract_auth();
    let anonymous = uid.is_empty() || token.is_empty();
    match uri.path() {
        "/api/kugou/lyric" if hash().is_err() => Err(bad_request(
            json!({"provider":"kugou","error":"Missing Kugou hash","lyric":""}),
        )),
        "/api/kugou/song/url" if hash().is_err() => Ok(Json(
            json!({"provider":"kugou","url":"","playable":false,"error":"MISSING_HASH","message":"缺少酷狗歌曲 hash"}),
        )),
        "/api/kugou/playlist/tracks" if anonymous => Ok(Json(
            json!({"provider":"kugou","tracks":[],"total":0,"error":"KUGOU_AUTH_REQUIRED","message":"酷狗登录未完成"}),
        )),
        "/api/kugou/recommendations" if anonymous => Ok(Json(
            json!({"provider":"kugou","loggedIn":false,"songs":[],"error":"KUGOU_AUTH_REQUIRED"}),
        )),
        "/api/kugou/lyric" => {
            let duration = number(&q, "duration", 0) as u64;
            let result = s
                .kugou
                .lyric(
                    hash()?,
                    param(&q, &["keyword", "name"]).unwrap_or(""),
                    if duration < 10000 {
                        duration * 1000
                    } else {
                        duration
                    },
                )
                .await?;
            Ok(Json(
                json!({"lyric":result["lrc"],"tlyric":result["tlyric"]}),
            ))
        }
        "/api/kugou/song/url" => {
            let v: Value = s
                .http
                .client
                .get("https://wwwapi.kugou.com/play/songinfo")
                .header("Referer", "https://www.kugou.com/")
                .header("Cookie", s.kugou.cookie())
                .query(&[
                    ("hash", hash()?),
                    ("album_id", param(&q, &["albumId"]).unwrap_or("0")),
                    (
                        "album_audio_id",
                        param(&q, &["albumAudioId"]).unwrap_or("0"),
                    ),
                ])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            Ok(stream(
                "kugou",
                &text(first(
                    &v,
                    &["/data/play_url", "/data/play_backup_url", "/play_url"],
                )),
                v["data"]["is_free_part"] == 1,
            ))
        }
        "/api/kugou/user/playlists" if s.kugou.extract_auth().0.is_empty() => Ok(Json(
            json!({"provider":"kugou","loggedIn":false,"playbackReady":false,"playlists":[],
                   "error":"KUGOU_AUTH_REQUIRED","message":"酷狗登录未完成，请重新网页登录"}),
        )),
        "/api/kugou/user/playlists" => Ok(Json(
            json!({"provider":"kugou","loggedIn":true,"playlists":kg_lists(&s).await?}),
        )),
        "/api/kugou/playlist/tracks" => {
            let pid = kg_list_id(param(&q, &["listId", "id", "global_collection_id"])?)?;
            let page = kg_tracks(&s, pid, limit, offset).await?;
            Ok(Json(
                json!({"provider":"kugou","tracks":page.tracks,"playlist":{"id":pid},"total":page.total,"hasMore":page.more,"nextOffset":page.next}),
            ))
        }
        "/api/kugou/song/like/check" if s.kugou.extract_auth().0.is_empty() => Ok(Json(
            json!({"provider":"kugou","loggedIn":false,"liked":{},"error":"KUGOU_AUTH_REQUIRED"}),
        )),
        "/api/kugou/song/like/check" => {
            let ids = batch_ids(&q, &["hashes", "ids", "hash", "id"], 50)?;
            let pid = kg_favorite_id(&kg_lists(&s).await?)?;
            let (matches, complete) = kg_matches(&s, pid, &ids).await?;
            let mut liked = json!({});
            for id in ids {
                let found = matches.contains_key(id);
                if found || complete {
                    liked[id] = json!(found)
                }
            }
            Ok(Json(
                json!({"provider":"kugou","loggedIn":true,"liked":liked}),
            ))
        }
        _ => {
            let v=kg_post(&s,"/v1/app_song_list_offset",json!({"area_code":1,"data":[{"fmid":"0","fmtype":2,"offset":-1,"size":limit.min(20)}]})).await?;
            Ok(Json(
                json!({"provider":"kugou","loggedIn":true,"songs":songs("kugou",list(&v,&["/data/0/songlist","/data/songlist","/data/info","/data/list"]))}),
            ))
        }
    }
}
async fn kugou_write(
    State(s): State<Arc<ServerState>>,
    OriginalUri(uri): OriginalUri,
    Json(body): Json<Value>,
) -> Api {
    let (uid, token) = s.kugou.extract_auth();
    if uid.is_empty() || token.is_empty() {
        return Err(Failure::Payload(
            StatusCode::UNAUTHORIZED,
            json!({"provider":"kugou","success":false,"error":"KUGOU_AUTH_REQUIRED"}),
        ));
    }
    let song = first(&body, &["/song", ""]);
    let hash = text(first(song, &["/hash", "/fileHash", "/id"]));
    if hash.is_empty() {
        return Err(INVALID);
    }
    let favorite = uri.path().ends_with("/like");
    let pid = if favorite {
        kg_favorite_id(&kg_lists(&s).await?)?
    } else {
        kg_list_id(&text(first(&body, &["/pid", "/listId", "/playlistId"])))?
    };
    let liked = !favorite || body["like"] != false;
    if liked {
        kg_post(&s,"/v6/add_song",json!({"listid":pid,"list_ver":0,"type":0,"slow_upload":1,"data":[{"number":1,"name":song["name"],"hash":hash,
            "timelen":song["duration"],"album_id":song["albumId"],"mixsongid":song["albumAudioId"]}]})).await?;
    } else {
        let (matches, _) = kg_matches(&s, pid, &[&hash]).await?;
        let found = matches.get(&hash).ok_or(INVALID)?;
        let file = numeric(&text(&found["fileId"]))?;
        kg_post(
            &s,
            "/v4/delete_songs",
            json!({"listid":pid,"type":0,"list_ver":0,"data":[{"fileid":file}]}),
        )
        .await?;
    }
    Ok(Json(
        json!({"provider":"kugou","success":true,"liked":liked,"listId":pid}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn qishui_nested_media_retains_precise_song_and_album_ids() {
        let raw = json!({"entity":{"media":{"track_entity":{
            "base_info":{"id":9007199254740993u64,"name":"Test","duration_ms":30100},
            "related_info":{"artist_links":[{"display_name":"A"}],"album_link":{"id":9007199254740995u64,"name":"B"}}
        }}}});
        let row = track("qishui", &raw);
        assert_eq!(row["id"], "9007199254740993");
        assert_eq!(row["albumId"], "9007199254740995");
        assert_eq!(row["artist"], "A");
        assert_eq!(row["name"], "Test");
    }
    #[test]
    fn grouped_kugou_collections_and_offsets_match_the_renderer() {
        let lists = kg_playlists(&json!({"data":{"info":{
            "collect":[{"global_collection_id":"collection_1_2_77_4"}],
            "love":[{"listname":"我喜欢的音乐","list_create_listid":34}],
            "self":[{"listid":77},{"list_id":15}]
        }}}));
        assert_eq!(lists.len(), 3);
        assert_eq!(lists[0]["id"], "77");
        assert_eq!(kg_favorite_id(&lists).unwrap(), 34);
        let page = kg_page(
            &json!({"data":{"count":7,"info":{"file":[
                {"hash":"1"},{"hash":"2","fileid":"23"},{"hash":"3"}
            ]}}}),
            3,
            4,
        )
        .unwrap();
        assert_eq!(page.tracks[0]["fileId"], "23");
        assert_eq!(page.next, 6);
        assert!(page.more);
        assert!(kg_page(&json!({"data":{}}), 50, 0).is_err());
    }

    #[tokio::test]
    async fn kugou_finds_the_file_id_for_unlike_and_leaves_unchecked_hashes_unknown() {
        let mut offsets = Vec::new();
        let (found, complete) = scan_favorites(&["abc", "unknown"], |offset| {
            offsets.push(offset);
            async move {
                let hash = if offset == 950 { "ABC" } else { "other" };
                kg_page(
                    &json!({"data":{"count":1000,"file":[{"hash":hash,"fileid":31}]}}),
                    50,
                    offset,
                )
            }
        })
        .await
        .unwrap();
        assert_eq!(&offsets[..2], &[0, 950]);
        assert_eq!(offsets.len(), 12);
        assert_eq!(found["abc"]["fileId"], 31);
        assert!(!complete);
        assert!(!found.contains_key("unknown"));
    }
    #[test]
    fn search_and_playlist_keep_playback_identifiers() {
        assert_eq!(
            playlist("qishui", &json!({"id":9007199254740993u64}))["id"],
            "9007199254740993"
        );
        let song = track(
            "qq",
            &json!({"musicData":{"id":42,"mid":"test","file":{"media_mid":"media"},"interval":60}}),
        );
        assert_eq!(song["songId"], 42);
        assert_eq!(song["qqId"], 42);
        let old = track(
            "qq",
            &json!({"track_info":{"songid":45,"songmid":"m","singer":[{"mid":"a"}]}}),
        );
        assert_eq!(old["qqId"], 45);
        assert_eq!(old["artistMid"], "a");
        assert_eq!(old["id"], "m");
        assert_eq!(song["mediaMid"], "media");
        assert_eq!(song["duration"], 60000);
        assert_eq!(
            comment_time_ms(&json!({"time":"1700000000"})),
            1700000000000
        );
        assert_eq!(
            comment_time_ms(&json!({"create_time":1700000000000u64})),
            1700000000000
        );
        let kg = track(
            "kugou",
            &json!({"FileHash":"test","MixSongID":21,"Duration":30}),
        );
        assert_eq!(kg["albumAudioId"], 21);
        assert_eq!(kg["duration"], 30000);
        assert_eq!(
            track(
                "qishui",
                &json!({"media":{"track":{"id":"9007199254740993"}}})
            )["id"],
            "9007199254740993"
        );
    }
}
