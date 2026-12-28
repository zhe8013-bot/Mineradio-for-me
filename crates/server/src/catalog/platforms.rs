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
    let v = first(
        v,
        &[
            "/media/track",
            "/entity/track",
            "/track",
            "/musicData",
            "/songInfo",
            "",
        ],
    );
    let artists = list(v, &["/artists", "/singer", "/singerinfo", "/Singers"]);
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
            song["id"] = first(v, &["/mid", "/songmid", "/id"]).clone();
            song["mid"] = mid.clone();
            song["type"] = json!("qq");
            song["songId"] = first(v, &["/id", "/songid"]).clone();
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
        _ => {
            song["id"] = json!(text(first(v, &["/id", "/track_id", "/media_id"])));
            song["providerSongId"] = song["id"].clone();
        }
    }
    song
}
pub(crate) fn songs(source: &str, rows: &[Value]) -> Vec<Value> {
    rows.iter()
        .map(|v| track(source, v))
        .filter(|v| !text(&v["id"]).is_empty())
        .collect()
}
fn playlist(source: &str, v: &Value) -> Value {
    let v = first(v, &["/playlist", "/entity/playlist", ""]);
    json!({"provider":source,"source":source,"id":first(v,&["/tid","/dissid","/listid","/playlist_id","/id"]),
        "name":first(v,&["/dirname","/dissname","/title","/name","/listname"]),"trackCount":first(v,&["/song_cnt","/songnum","/count","/track_count","/total"]),
        "cover":text(first(v,&["/logo","/pic","/img","/cover/urls/0","/url_cover/urls/0","/cover_url"])).replace("{size}","240")})
}
fn comments(provider: &str, rows: &[Value], total: &Value) -> Json<Value> {
    let comments:Vec<_>=rows.iter().map(|v|json!({"id":first(v,&["/commentid","/id","/comment_id"]),"content":first(v,&["/rootcommentcontent","/text","/content"]),
        "likedCount":first(v,&["/praisenum","/digg_count","/like_count"]),"time":first(v,&["/time","/create_time"]),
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
    let id = || param(&q, &["mid", "albumMid", "singerMid", "id"]);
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
        "/api/qq/lyric" => {
            let v: Value = get("lyric/fcgi-bin/fcg_query_lyric_new.fcg")
                .query(&[("songmid", id()?), ("nobase64", "1"), ("songtype", "0")])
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
            let v: Value = get("base/fcgi-bin/fcg_global_comment_h5.fcg")
                .query(&[
                    ("topid", param(&q, &["id", "songId"])?),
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
            Ok(comments(
                "qq",
                list(&v, &["/comment/commentlist", "/hot_comment/commentlist"]),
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
                json!({"provider":"qq","loggedIn":true,"playlists":rows,"hasMore":rows.len()==limit as usize}),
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
                json!({"playlist":playlist("qq",data),"tracks":songs("qq",rows_page),"hasMore":end<rows.len(),"total":rows.len(),"nextOffset":end}),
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
    if !s.qishui.has_login_cookie() {
        match path {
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
        "/api/qishui/playlist/tracks" if id()? == "qishui-feed" => {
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
            "/media_list",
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
    match path {
        "/api/qishui/user/playlists" => Ok(Json(
            json!({"provider":"qishui","loggedIn":true,"playlists":rows.iter().map(|p|playlist("qishui",p)).filter(|p|!p["id"].is_null()).collect::<Vec<_>>()}),
        )),
        "/api/qishui/song/like/check" => {
            let mut liked = json!({});
            for id in param(&q, &["ids", "id"])?.split(',') {
                if tracks.iter().any(|t| t["id"] == id) {
                    liked[id] = json!(true)
                } else if data["has_more"] == false {
                    liked[id] = json!(false)
                }
            }
            Ok(Json(
                json!({"provider":"qishui","loggedIn":true,"liked":liked}),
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
            json!({"playlist":playlist("qishui",data),"tracks":tracks,"nextOffset":offset as usize+rows.len(),"hasMore":data["has_more"]}),
        )),
        _ => Ok(Json(
            json!({"provider":"qishui","songs":tracks,"nextCursor":first(data,&["/next_cursor","/search_result/next_cursor"]),"nextOffset":offset as usize+rows.len(),"hasMore":first(data,&["/has_more","/search_result/has_more"])}),
        )),
    }
}
async fn qishui_write(
    State(s): State<Arc<ServerState>>,
    OriginalUri(uri): OriginalUri,
    Query(q): Query<Params>,
    Json(body): Json<Value>,
) -> Api {
    if !s.qishui.has_login_cookie() {
        return Err(LOGIN);
    }
    let mut id = text(first(
        &body,
        &[
            "/song/providerSongId",
            "/song/trackId",
            "/song/id",
            "/id",
            "/trackId",
            "/albumId",
            "/playlistId",
        ],
    ));
    if id.is_empty() {
        id = param(&q, &["id", "trackId"])?.to_string()
    }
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
    Ok(list(
        &v,
        &[
            "/data/info/lists",
            "/data/info/list",
            "/data/info",
            "/data/lists",
            "/data/list",
        ],
    )
    .to_vec())
}
async fn kg_favorite(s: &ServerState) -> Result<u64, Failure> {
    let lists = kg_lists(s).await?;
    let item = lists
        .iter()
        .find(|v| v["list_create_listid"] == 1 || v["listid"] == 1 || v["name"] == "我喜欢")
        .ok_or(UPSTREAM)?;
    numeric(&text(first(item, &["/list_create_listid", "/listid"])))
}
async fn kg_tracks(
    s: &ServerState,
    pid: u64,
    limit: u32,
    offset: u32,
) -> Result<Vec<Value>, Failure> {
    let v=kg_post(s,"/v4/get_list_all_file",json!({"listid":pid,"page":1+offset/limit,"pagesize":limit,"type":0,"area_code":1,"show_cover":1,"allplatform":1})).await?;
    Ok(songs(
        "kugou",
        list(
            &v,
            &["/data/info", "/data/list", "/data/files", "/data/info/list"],
        ),
    ))
}
async fn kugou(
    State(s): State<Arc<ServerState>>,
    OriginalUri(uri): OriginalUri,
    Query(q): Query<Params>,
) -> Api {
    let (limit, offset) = page(&q);
    let hash = || param(&q, &["hash", "id"]);
    match uri.path() {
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
            json!({"provider":"kugou","loggedIn":true,"playlists":kg_lists(&s).await?.iter().map(|v|playlist("kugou",v)).collect::<Vec<_>>()}),
        )),
        "/api/kugou/playlist/tracks" => {
            let pid = numeric(param(&q, &["listId", "id"])?)?;
            let tracks = kg_tracks(&s, pid, limit, offset).await?;
            Ok(Json(
                json!({"provider":"kugou","tracks":tracks,"playlist":{"id":pid},"hasMore":tracks.len()==limit as usize,"nextOffset":offset as usize+tracks.len()}),
            ))
        }
        "/api/kugou/song/like/check" if s.kugou.extract_auth().0.is_empty() => Ok(Json(
            json!({"provider":"kugou","loggedIn":false,"liked":{},"error":"KUGOU_AUTH_REQUIRED"}),
        )),
        "/api/kugou/song/like/check" => {
            let ids = param(&q, &["hashes", "ids", "hash", "id"])?;
            let rows = kg_tracks(&s, kg_favorite(&s).await?, 100, 0).await?;
            let mut liked = json!({});
            for id in ids.split(',') {
                let found = rows
                    .iter()
                    .any(|v| text(&v["hash"]).eq_ignore_ascii_case(id));
                if found || rows.len() < 100 {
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
    let song = first(&body, &["/song", ""]);
    let hash = text(first(song, &["/hash", "/fileHash", "/id"]));
    if hash.is_empty() {
        return Err(INVALID);
    }
    let favorite = uri.path().ends_with("/like");
    let pid = if favorite {
        kg_favorite(&s).await?
    } else {
        numeric(&text(first(&body, &["/pid", "/listId", "/playlistId"])))?
    };
    let liked = !favorite || body["like"] != false;
    if liked {
        kg_post(&s,"/v6/add_song",json!({"listid":pid,"list_ver":0,"type":0,"slow_upload":1,"data":[{"number":1,"name":song["name"],"hash":hash,
            "timelen":song["duration"],"album_id":song["albumId"],"mixsongid":song["albumAudioId"]}]})).await?;
    } else {
        let rows = kg_tracks(&s, pid, 100, 0).await?;
        let found = rows
            .iter()
            .find(|v| text(&v["hash"]).eq_ignore_ascii_case(&hash))
            .ok_or(INVALID)?;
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
    fn search_and_playlist_keep_playback_identifiers() {
        let song = track(
            "qq",
            &json!({"musicData":{"id":42,"mid":"test","file":{"media_mid":"media"},"interval":60}}),
        );
        assert_eq!(song["songId"], 42);
        assert_eq!(song["mediaMid"], "media");
        assert_eq!(song["duration"], 60000);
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
