pub(crate) mod platforms;
mod playlist;
mod radio;
use super::{ServerState, map_netease_song};
use axum::{
    Json, Router,
    extract::{OriginalUri, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use mineradio_providers::{NeteaseProvider, ProviderError};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc};

pub(super) fn routes() -> Router<Arc<ServerState>> {
    Router::new()
        .merge(platforms::routes())
        .merge(radio::routes())
        .route("/api/login/qr/key", get(qr))
        .route("/api/login/qr/create", get(qr))
        .route("/api/login/qr/check", get(qr))
        .route("/api/login/cookie", post(session))
        .route("/api/qq/login/cookie", post(session))
        .route("/api/kugou/login/cookie", post(session))
        .route("/api/podcast/search", get(podcast))
        .route("/api/podcast/hot", get(podcast))
        .route("/api/podcast/detail", get(podcast))
        .route("/api/podcast/programs", get(podcast))
        .route("/api/podcast/my", get(podcast))
        .route("/api/podcast/my/items", get(podcast))
        .route("/api/album/detail", get(details))
        .route("/api/artist/detail", get(details))
        .route("/api/song/comments", get(details).post(change))
        .route("/api/song/comments/like", post(change))
        .route("/api/song/like", post(change))
        .route("/api/playlist/subscribe", post(change))
        .route("/api/playlist/tracks", get(playlist::tracks))
        .route("/api/album/subscribe", post(change))
        .route("/api/playlist/create", post(change))
        .route("/api/playlist/add-song", post(change))
        .route("/api/album/subscribe/check", get(account))
        .route("/api/song/like/check", get(account))
        .route("/api/user/playlists", get(account))
        .route("/api/listen/total", get(account))
        .route("/api/listen/report", post(report))
}

type Params = HashMap<String, String>;
type Api = Result<Json<Value>, Failure>;
#[derive(Debug)]
enum Failure {
    Code(StatusCode, &'static str),
    Payload(StatusCode, Value),
}
fn bad_request(body: Value) -> Failure {
    Failure::Payload(StatusCode::BAD_REQUEST, body)
}
const INVALID: Failure = Failure::Code(StatusCode::BAD_REQUEST, "INVALID_ARGUMENT");
const LOGIN: Failure = Failure::Code(StatusCode::UNAUTHORIZED, "LOGIN_REQUIRED");
const UPSTREAM: Failure = Failure::Code(StatusCode::BAD_GATEWAY, "PROVIDER_UNAVAILABLE");
impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        match self {
            Self::Payload(status, body) => (status, Json(body)).into_response(),
            Self::Code(StatusCode::UNAUTHORIZED, code) => (
                StatusCode::UNAUTHORIZED,
                Json(json!({"loggedIn":false,"error":code})),
            )
                .into_response(),
            Self::Code(status, code) => (
                status,
                Json(json!({"ok":false,"success":false,"error":code})),
            )
                .into_response(),
        }
    }
}
impl From<ProviderError> for Failure {
    fn from(_: ProviderError) -> Self {
        UPSTREAM
    }
}
impl From<reqwest::Error> for Failure {
    fn from(_: reqwest::Error) -> Self {
        UPSTREAM
    }
}
impl From<std::io::Error> for Failure {
    fn from(_: std::io::Error) -> Self {
        Failure::Code(StatusCode::INTERNAL_SERVER_ERROR, "STORAGE_UNAVAILABLE")
    }
}
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}
fn first<'a>(v: &'a Value, keys: &[&str]) -> &'a Value {
    keys.iter()
        .find_map(|k| v.pointer(k).filter(|x| !x.is_null()))
        .unwrap_or(&Value::Null)
}
fn list<'a>(v: &'a Value, keys: &[&str]) -> &'a [Value] {
    keys.iter()
        .find_map(|k| v.pointer(k)?.as_array())
        .map(Vec::as_slice)
        .unwrap_or_default()
}
fn param<'a>(q: &'a Params, keys: &[&str]) -> Result<&'a str, Failure> {
    keys.iter()
        .find_map(|k| {
            q.get(*k)
                .map(|v| v.trim())
                .filter(|s| !s.is_empty() && s.len() <= 512)
        })
        .ok_or(INVALID)
}
// A renderer batch can be 200 numeric IDs or 50 full-length file hashes.
// Apply limits per entry, not the 512-byte limit for a single query value.
fn batch_ids<'a>(q: &'a Params, keys: &[&str], max: usize) -> Result<Vec<&'a str>, Failure> {
    let raw = keys
        .iter()
        .filter_map(|key| q.get(*key))
        .find(|v| !v.trim().is_empty())
        .ok_or(INVALID)?;
    let ids: Vec<_> = raw.split(',').map(str::trim).take(max + 1).collect();
    if ids.len() > max || ids.iter().any(|id| id.is_empty() || id.len() > 128) {
        return Err(INVALID);
    }
    Ok(ids)
}

#[test]
fn accepts_renderer_like_batches_without_relaxing_single_params() {
    for (key, count, len) in [("ids", 200, 10), ("ids", 40, 19), ("hashes", 50, 32)] {
        let mut q = Params::from([(key.to_string(), vec!["1".repeat(len); count].join(","))]);
        assert!(param(&q, &[key]).is_err());
        assert_eq!(batch_ids(&q, &[key], count).unwrap().len(), count);
        q.get_mut(key).unwrap().push_str(",2");
        assert!(batch_ids(&q, &[key], count).is_err());
    }
}
fn number(q: &Params, key: &str, default: u32) -> u32 {
    q.get(key).and_then(|s| s.parse().ok()).unwrap_or(default)
}
fn page(q: &Params) -> (u32, u32) {
    (
        number(q, "limit", 30).clamp(1, 100),
        number(q, "offset", 0).min(100000),
    )
}
fn numeric(s: &str) -> Result<u64, Failure> {
    s.parse::<u64>().ok().filter(|n| *n > 0).ok_or(INVALID)
}
fn checked(v: Value) -> Result<Value, Failure> {
    match v["code"].as_i64() {
        Some(200) | Some(0) => Ok(v),
        Some(301 | 401) => Err(LOGIN),
        _ => Err(UPSTREAM),
    }
}
async fn qr(
    State(state): State<Arc<ServerState>>,
    OriginalUri(uri): OriginalUri,
    Query(q): Query<Params>,
) -> Api {
    let ne = &state.netease;
    if uri.path().ends_with("/key") {
        let v = ne.login_qr_key().await?;
        let key = first(&v, &["/unikey", "/data/unikey"])
            .as_str()
            .ok_or(UPSTREAM)?;
        state.qr_tokens.lock().await.insert(
            "netease".into(),
            (key.to_string(), std::time::Instant::now()),
        );
        return Ok(Json(json!({"key":key})));
    }
    let key = param(&q, &["key"])?;
    if !key
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return Err(INVALID);
    }
    if uri.path().ends_with("/create") {
        let v = ne.login_qr_create(key)?;
        return Ok(Json(json!({"img":v["qrimg"],"url":v["qrurl"]})));
    }
    let mut tokens = state.qr_tokens.lock().await;
    if !tokens
        .get("netease")
        .is_some_and(|(saved, at)| saved == key && at.elapsed().as_secs() < 180)
    {
        return Ok(Json(json!({"code":800,"loggedIn":false})));
    }
    let v = ne.login_qr_check(key).await?;
    if matches!(v["code"].as_u64(), Some(800 | 803)) {
        tokens.remove("netease");
    }
    drop(tokens);
    let mut status = json!({"hasCookie":false});
    if v["code"] == 803 && v["hasCookie"] == true {
        status = match ne.login_status().await {
            Ok(info) if info["loggedIn"] == true => info,
            _ => json!({"loggedIn":true,"pendingProfile":true,"nickname":"网易云用户"}),
        };
        status["hasCookie"] = json!(true);
    }
    status["code"] = v["code"].clone();
    status["message"] = v["message"].clone();
    Ok(Json(status))
}

async fn session(
    State(state): State<Arc<ServerState>>,
    OriginalUri(uri): OriginalUri,
    Json(body): Json<Value>,
) -> Api {
    let raw = body["cookie"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() < 16384 && s.bytes().all(|b| (32..127).contains(&b)))
        .ok_or(INVALID)?;
    let fields = mineradio_providers::common::parse_cookie_map(raw);
    let status = match uri.path() {
        "/api/login/cookie" if fields.contains_key("MUSIC_U") => {
            let old = state.netease.cookie();
            state.netease.set_cookie(raw)?;
            let status = state.netease.login_status().await;
            if !matches!(&status,Ok(s) if s["loggedIn"]==true) {
                state.netease.set_cookie(&old)?;
            }
            status?
        }
        "/api/qq/login/cookie" if mineradio_providers::QqProvider::session_user(raw).is_some() => {
            let old = state.qq.cookie();
            state.qq.set_cookie(raw)?;
            let status = state.qq.login_status().await;
            if !matches!(&status,Ok(s) if s["loggedIn"]==true) {
                state.qq.set_cookie(&old)?;
            }
            status?
        }
        "/api/kugou/login/cookie"
            if !mineradio_providers::KugouProvider::parse_auth(raw)
                .0
                .is_empty() =>
        {
            state.kugou.set_cookie(raw)?;
            state.kugou.account_status().await
        }
        _ => return Err(INVALID),
    };
    Ok(Json(status))
}
fn radio(v: &Value) -> Value {
    let id = first(v, &["/id", "/rid", "/radioId"]);
    json!({"id":id,"rid":id,"name":first(v,&["/name","/radioName"]),"cover":first(v,&["/picUrl","/coverUrl","/coverImgUrl"]),
        "djName":first(v,&["/dj/nickname","/creator/nickname","/djName"]),"desc":first(v,&["/desc","/description","/rcmdText"]),
        "category":v["category"],"programCount":v["programCount"],"subCount":v["subCount"]})
}
fn program(v: &Value) -> Value {
    let song = first(v, &["/mainSong", "/song", "/mainTrack"]);
    let mut item = map_netease_song(song);
    let r = radio(&v["radio"]);
    item["id"] = first(
        v,
        &[
            "/mainSong/id",
            "/song/id",
            "/mainSongId",
            "/songId",
            "/mainTrack/id",
        ],
    )
    .clone();
    item["programId"] = v["id"].clone();
    item["radioId"] = r["id"].clone();
    item["type"] = json!("podcast");
    item["source"] = json!("podcast");
    for (key, val) in [
        ("name", &v["name"]),
        ("cover", &v["coverUrl"]),
        ("artist", &r["name"]),
        ("album", &r["name"]),
        ("radioName", &r["name"]),
        ("duration", &v["duration"]),
        ("createTime", &v["createTime"]),
        ("desc", &v["description"]),
    ] {
        if !val.is_null() {
            item[key] = val.clone();
        }
    }
    item
}
fn podcast_group(key: &str, items: &[Value]) -> Value {
    let (title, sub) = match key {
        "collect" => ("收藏播客", "你收藏的播客"),
        "created" => ("创建播客", "你创建的播客"),
        "liked" => ("喜欢的声音", "收藏或最近喜欢的声音"),
        _ => ("付费播客", ""),
    };
    json!({"key":key,"title":title,"sub":sub,"itemType":if key=="liked"{"voice"}else{"radio"},
        "count":items.len(),"cover":items.first().and_then(|v|v["cover"].as_str()).unwrap_or("")})
}
async fn collection(
    ne: &NeteaseProvider,
    key: &str,
    limit: u32,
    offset: u32,
) -> Result<Value, Failure> {
    let path = match key {
        "collect" => "/api/djradio/get/subed",
        "created" => "/api/djradio/get/byuser",
        "paid" => "/api/djradio/home/paygift/list",
        "liked" => "/api/voice/sati/resource/sub/list",
        _ => return Err(INVALID),
    };
    let mut args = json!({"limit":limit,"offset":offset});
    if key == "created" {
        args["userId"] = ne.login_status().await?["userId"].clone();
    }
    let data = checked(ne.eapi_post(path, args).await?)?;
    let items: Vec<_> = list(
        &data,
        &["/djRadios", "/djradios", "/data/list", "/data", "/list"],
    )
    .iter()
    .map(|v| if key == "liked" { program(v) } else { radio(v) })
    .collect();
    let mut group = podcast_group(key, &items);
    group["items"] = Value::Array(items);
    group["loggedIn"] = json!(true);
    Ok(group)
}
async fn podcast(
    State(state): State<Arc<ServerState>>,
    OriginalUri(uri): OriginalUri,
    Query(q): Query<Params>,
) -> Api {
    let ne = &state.netease;
    let (limit, offset) = page(&q);
    let path = uri.path();
    if path.starts_with("/api/podcast/my") {
        let keys = ["collect", "created", "liked"];
        if !ne.has_login_cookie() {
            if path.ends_with("/items") {
                return Ok(Json(json!({"loggedIn":false,"items":[]})));
            }
            let groups = keys.map(|k| podcast_group(k, &[]));
            return Ok(Json(json!({"loggedIn":false,"collections":groups})));
        }
        if path.ends_with("/items") {
            let limit = number(&q, "limit", 48).clamp(1, 100);
            return Ok(Json(
                collection(ne, param(&q, &["key"]).unwrap_or("collect"), limit, offset).await?,
            ));
        }
        let (a, b, c) = tokio::join!(
            collection(ne, "collect", 12, 0),
            collection(ne, "created", 12, 0),
            collection(ne, "liked", 12, 0)
        );
        let groups: Vec<_> = keys
            .into_iter()
            .zip([a, b, c])
            .map(|(key, result)| {
                let mut meta = result.unwrap_or_else(|_| podcast_group(key, &[]));
                if let Some(map) = meta.as_object_mut() {
                    map.remove("items");
                    map.remove("loggedIn");
                }
                meta
            })
            .collect();
        return Ok(Json(json!({"loggedIn":true,"collections":groups})));
    }
    let id = || {
        numeric(param(&q, &["id", "rid"]).map_err(|_| {
            bad_request(if path.ends_with("/programs") {
                json!({"error":"Missing podcast id","programs":[]})
            } else {
                json!({"error":"Missing podcast id"})
            })
        })?)
    };
    let data = checked(match path {
        "/api/podcast/search" => {
            let Ok(keyword) = param(&q, &["keywords", "q"]) else {
                return Ok(Json(json!({"podcasts":[]})));
            };
            ne.search(keyword, limit, offset, 1009).await?
        }
        "/api/podcast/hot" => ne
            .eapi_post(
                "/api/djradio/hot/v1",
                json!({"limit":limit,"offset":offset}),
            )
            .await
            .map_err(|_| {
                Failure::Payload(
                    StatusCode::BAD_GATEWAY,
                    json!({"podcasts":[],"error":"PROVIDER_UNAVAILABLE"}),
                )
            })?,
        "/api/podcast/detail" => {
            ne.eapi_post("/api/djradio/v2/get", json!({"id":id()?}))
                .await?
        }
        _ => {
            ne.eapi_post(
                "/api/dj/program/byradio",
                json!({"radioId":id()?,"limit":limit,"offset":offset,"asc":false}),
            )
            .await?
        }
    })?;
    if path.ends_with("/detail") {
        return Ok(Json(
            json!({"podcast":radio(first(&data,&["/data","/djRadio","/radio"]))}),
        ));
    }
    if path.ends_with("/programs") {
        let rows = list(&data, &["/programs", "/data/list", "/data/programs"]);
        let programs: Vec<_> = rows
            .iter()
            .map(program)
            .filter(|v| !v["id"].is_null())
            .collect();
        return Ok(Json(
            json!({"programs":programs,"radio":rows.first().map(|p|radio(&p["radio"])),"more":data["more"],"total":data["count"]}),
        ));
    }
    let rows: Vec<_> = list(
        &data,
        &[
            "/result/djRadios",
            "/result/djradios",
            "/djRadios",
            "/djradios",
            "/radios",
            "/data",
        ],
    )
    .iter()
    .map(radio)
    .collect();
    Ok(Json(
        json!({"podcasts":rows,"total":data["result"]["djRadiosCount"].as_u64().unwrap_or(rows.len() as u64),"more":data["hasMore"]}),
    ))
}

async fn details(
    State(state): State<Arc<ServerState>>,
    OriginalUri(uri): OriginalUri,
    Query(q): Query<Params>,
) -> Api {
    let ne = &state.netease;
    let id = numeric(param(&q, &["id", "albumId"]).map_err(|_| {
        bad_request(match uri.path() {
            "/api/album/detail" => {
                json!({"provider":"netease","error":"Missing album id","album":null,"songs":[]})
            }
            "/api/artist/detail" => json!({"error":"Missing artist id","songs":[]}),
            _ => json!({"error":"Missing song id","comments":[]}),
        })
    })?)?;
    let (limit, offset) = page(&q);
    match uri.path() {
        "/api/artist/detail" => {
            let (meta, songs) = tokio::try_join!(
                ne.eapi_post("/api/artist/head/info/get", json!({"id":id})),
                ne.eapi_post(
                    "/api/v1/artist/songs",
                    json!({"id":id,"work_type":1,"order":"hot","limit":limit,"offset":offset})
                )
            )?;
            let v = checked(meta)?;
            let a = &v["data"]["artist"];
            let songs = checked(songs)?;
            Ok(Json(
                json!({"artist":{"id":id,"name":a["name"],"cover":a["cover"],"desc":a["briefDesc"],"musicSize":a["musicSize"]},
                "songs":list(&songs,&["/songs"]).iter().map(map_netease_song).collect::<Vec<_>>()}),
            ))
        }
        "/api/album/detail" => {
            let v = checked(ne.album_detail(&id.to_string()).await?)?;
            let mut album = v["album"].clone();
            if !album.is_object() {
                return Err(UPSTREAM);
            }
            album["cover"] = album["picUrl"].clone();
            album["artist"] = album["artist"]["name"].clone();
            Ok(Json(
                json!({"provider":"netease","album":album,"songs":list(&v,&["/songs"]).iter().skip(offset as usize).take(limit as usize).map(map_netease_song).collect::<Vec<_>>()}),
            ))
        }
        _ => {
            let data = checked(ne.song_comments(&id.to_string(), limit, offset).await?)?;
            let hot = offset == 0
                && data["hotComments"]
                    .as_array()
                    .is_some_and(|a| !a.is_empty());
            let rows = list(&data, &[if hot { "/hotComments" } else { "/comments" }]);
            let comments:Vec<_>=rows.iter().map(|c|json!({"id":c["commentId"],"content":c["content"],"time":c["time"],"liked":c["liked"],"likedCount":c["likedCount"],
                "user":{"id":c["user"]["userId"],"nickname":c["user"]["nickname"],"avatar":c["user"]["avatarUrl"]}})).collect();
            Ok(Json(
                json!({"id":id,"comments":comments,"hot":hot,"total":data["total"]}),
            ))
        }
    }
}

async fn account(
    State(state): State<Arc<ServerState>>,
    OriginalUri(uri): OriginalUri,
    Query(q): Query<Params>,
) -> Api {
    let ne = &state.netease;
    let path = uri.path();
    if path == "/api/listen/total" && q.get("provider").is_some_and(|s| s != "netease") {
        return Ok(Json(
            json!({"provider":q["provider"],"supported":false,"accountDurationSync":"unsupported"}),
        ));
    }
    if !ne.has_login_cookie() {
        if path == "/api/user/playlists" {
            return Ok(Json(json!({"loggedIn":false,"playlists":[]})));
        }
        return Err(LOGIN);
    }
    if path == "/api/listen/total" {
        return Ok(Json(
            json!({"provider":"netease","supported":true,"readOnly":true,"body":checked(ne.listen_data_total().await?)?}),
        ));
    }
    let user = ne.login_status().await?;
    let uid = text(&user["userId"]);
    if uid.is_empty() {
        return Err(LOGIN);
    }
    if path == "/api/user/playlists" {
        let (limit, offset) = page(&q);
        let paged = q.contains_key("limit") || q.contains_key("offset") || q.contains_key("paged");
        let count = if paged { limit } else { 100 };
        let mut playlists = vec![];
        let mut more;
        loop {
            let v = checked(
                ne.user_playlists(&uid, count, offset + playlists.len() as u32)
                    .await?,
            )?;
            let rows = list(&v, &["/playlist"]);
            playlists.extend(rows.iter().map(|v|json!({"id":v["id"],"provider":"netease","name":v["name"],"cover":v["coverImgUrl"],
                "creator":v["creator"]["nickname"],"trackCount":v["trackCount"],"subscribed":v["subscribed"],"userId":v["userId"]})));
            more = v["more"] == true && !rows.is_empty();
            if !more || paged || playlists.len() >= 5000 {
                break;
            }
        }
        return Ok(Json(
            json!({"loggedIn":true,"userId":uid,"playlists":playlists,"hasMore":more,"more":more,"offset":offset,"nextOffset":offset as usize+playlists.len()}),
        ));
    }
    let ids = batch_ids(&q, &["ids", "id"], 200)?
        .into_iter()
        .map(numeric)
        .collect::<Result<Vec<_>, _>>()?;
    let mut set = std::collections::HashSet::new();
    let field = if path == "/api/song/like/check" {
        let v = checked(
            ne.eapi_post("/api/song/like/get", json!({"uid":uid}))
                .await?,
        )?;
        set.extend(list(&v, &["/ids"]).iter().map(text));
        "liked"
    } else {
        for offset in (0..5000).step_by(50) {
            let v = checked(
                ne.eapi_post("/api/album/sublist", json!({"limit":50,"offset":offset}))
                    .await?,
            )?;
            set.extend(
                list(&v, &["/data", "/albums"])
                    .iter()
                    .map(|a| text(&a["id"])),
            );
            if v["hasMore"] != true {
                break;
            }
        }
        "subscribed"
    };
    let flags: serde_json::Map<_, _> = ids
        .iter()
        .map(|id| (id.to_string(), json!(set.contains(&id.to_string()))))
        .collect();
    Ok(Json(
        json!({"provider":"netease","loggedIn":true,"ids":ids,(field):flags}),
    ))
}

fn comment_input(body: &Value, q: &Params) -> Result<(String, String), Failure> {
    let mut id = text(&body["id"]);
    if id.trim().is_empty() {
        id = param(q, &["id"])?.to_owned();
    }
    let content = ["content", "text"]
        .iter()
        .filter_map(|k| body[*k].as_str())
        .map(str::trim)
        .find(|s| !s.is_empty())
        .ok_or(INVALID)?;
    Ok((id, content.to_owned()))
}

#[test]
fn comment_accepts_renderer_and_legacy_fields() {
    let q = Params::from([("id".into(), "123".into())]);
    assert_eq!(
        comment_input(&json!({"text":" sample "}), &q).unwrap(),
        ("123".into(), "sample".into())
    );
    assert_eq!(
        comment_input(&json!({"id":456,"content":"ok"}), &q).unwrap(),
        ("456".into(), "ok".into())
    );
}

async fn change(
    State(state): State<Arc<ServerState>>,
    OriginalUri(uri): OriginalUri,
    Query(q): Query<Params>,
    Json(body): Json<Value>,
) -> Api {
    let ne = &state.netease;
    if !ne.has_login_cookie() {
        return Err(LOGIN);
    }
    let path = uri.path();
    let (id, content) = if path == "/api/song/comments" {
        comment_input(&body, &q)?
    } else {
        (
            text(first(&body, &["/id", "/albumId", "/playlistId", "/ids"])),
            String::new(),
        )
    };
    if path != "/api/playlist/create" && path != "/api/playlist/add-song" {
        numeric(&id)?;
    }
    let sub = body["subscribed"] != false;
    let liked = first(&body, &["/like", "/liked"]) != false;
    let cid = text(first(&body, &["/commentId", "/cid"]));
    let (endpoint, data) = match path {
        "/api/song/like" => (
            "/api/radio/like",
            json!({"trackId":id,"like":liked,"time":3,"alg":"itembased"}),
        ),
        "/api/album/subscribe" => (
            if sub {
                "/api/album/sub"
            } else {
                "/api/album/unsub"
            },
            json!({"id":id}),
        ),
        "/api/playlist/subscribe" => (
            if sub {
                "/api/playlist/subscribe"
            } else {
                "/api/playlist/unsubscribe"
            },
            json!({"id":id}),
        ),
        "/api/playlist/create" => {
            let name = body["name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or(INVALID)?;
            (
                "/api/playlist/create",
                json!({"name":name,"privacy":body["privacy"].as_u64().unwrap_or(0),"type":"NORMAL"}),
            )
        }
        "/api/playlist/add-song" => {
            let pid = numeric(&text(&body["pid"]))?;
            let ids = id.split(',').map(numeric).collect::<Result<Vec<_>, _>>()?;
            (
                "/api/playlist/manipulate/tracks",
                json!({"pid":pid,"op":"add","trackIds":json!(ids).to_string(),"imme":"true"}),
            )
        }
        "/api/song/comments" => (
            "/api/resource/comments/add",
            json!({"threadId":format!("R_SO_4_{id}"),"content":content}),
        ),
        _ => {
            numeric(&cid)?;
            (
                if liked {
                    "/api/v1/comment/like"
                } else {
                    "/api/v1/comment/unlike"
                },
                json!({"threadId":format!("R_SO_4_{id}"),"commentId":cid}),
            )
        }
    };
    let result = checked(ne.eapi_post(endpoint, data).await?)?;
    Ok(Json(
        json!({"loggedIn":true,"provider":"netease","id":id,"pid":body["pid"],"commentId":cid,"success":true,"created":true,
        "liked":liked,"subscribed":sub,"playlist":first(&result,&["/playlist","/data"]),"code":result["code"]}),
    ))
}

fn nonempty(v: &Value, keys: &[&str]) -> String {
    keys.iter()
        .filter_map(|k| v.pointer(k))
        .map(text)
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}

async fn report(State(state): State<Arc<ServerState>>, Json(body): Json<Value>) -> Api {
    use sha1::{Digest, Sha1};
    let song = &body["song"];
    let raw = nonempty(
        &body,
        &[
            "/provider",
            "/song/provider",
            "/song/source",
            "/song/sourceKey",
            "/song/type",
            "/song/resolvedPlaybackProvider",
        ],
    );
    let (provider, id) = match raw.trim().to_ascii_lowercase().as_str() {
        "qq" => ("qq", nonempty(song, &["/qqId", "/mid", "/mediaMid", "/id"])),
        "kugou" => (
            "kugou",
            nonempty(song, &["/hash", "/mixSongId", "/providerSongId", "/id"]),
        ),
        "qishui" => (
            "qishui",
            nonempty(song, &["/providerSongId", "/trackId", "/id"]),
        ),
        "netease" | "cloud" | "song" => ("netease", nonempty(song, &["/id", "/providerSongId"])),
        "spotify" => (
            "spotify",
            nonempty(song, &["/spotifyId", "/providerSongId", "/id"])
                .trim_start_matches("spotify:track:")
                .to_owned(),
        ),
        _ => ("unknown", nonempty(song, &["/id", "/providerSongId"])),
    };
    let session: String = text(&body["sessionId"]).trim().chars().take(160).collect();
    let millis = |v: &Value| {
        v.as_f64()
            .or_else(|| v.as_str()?.parse().ok())
            .unwrap_or_default()
            .round()
            .clamp(0., 43_200_000.) as u64
    };
    let duration = millis(&body["durationMs"]);
    let ms = millis(&body["listenMs"]).min(if duration == 0 {
        43_200_000
    } else {
        duration + 2500
    });
    let required = match duration {
        0 => 30000,
        1..=30000 => (duration * 4).div_ceil(5),
        _ => duration.div_ceil(2).min(30000),
    };
    let eligible = ms >= required.max(5000)
        && session.chars().count() >= 8
        && provider != "unknown"
        && !id.is_empty()
        && song["trial"] != true
        && song["type"] != "local"
        && song["type"] != "podcast"
        && song["source"] != "podcast";
    let mut out = json!({"provider":provider,"songId":id,"sessionId":session,"eligible":eligible,
        "listenMs":ms,"durationMs":duration,"accepted":eligible,"localRecorded":true,
        "historySynced":false,"platformSubmitted":false,"accountDurationSync":"unsupported"});
    if !eligible {
        out["reason"] = json!("LISTEN_REPORT_NOT_ELIGIBLE");
        out["requiredMs"] = json!(required);
        return Ok(Json(out));
    }
    let reason = match provider {
        "netease" if !state.netease.has_login_cookie() => Some("NETEASE_LOGIN_REQUIRED"),
        "qishui" if !state.qishui.has_login_cookie() => Some("QISHUI_LOGIN_REQUIRED"),
        "netease" | "qishui" => None,
        _ => Some("PLATFORM_DURATION_WRITE_UNAVAILABLE"),
    };
    if let Some(reason) = reason {
        out["reason"] = json!(reason);
        return Ok(Json(out));
    }
    // Scope duplicate suppression to the current session. Never persist credentials.
    let _guard = state.listen_lock.lock().await;
    let identity = if provider == "netease" {
        state.netease.cookie()
    } else {
        state.qishui.cookie()
    };
    if identity.is_empty() {
        return Err(LOGIN);
    }
    let key = format!(
        "{:x}",
        Sha1::digest(format!("{provider}\0{identity}\0{session}"))
    );
    let path = state.paths.listen_sync_journal_file();
    let mut journal: Vec<String> = std::fs::read(&path)
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default();
    let legacy_account = format!("{:x}", sha2::Sha256::digest(identity.as_bytes()));
    let duplicate = journal.contains(&format!("{provider}:{}:{session}", &legacy_account[..16]))
        || journal.contains(&key)
        || (provider == "netease" && journal.contains(&format!("{id}:{session}")));
    if provider == "netease" {
        numeric(&id)?;
        if !duplicate {
            let source = nonempty(&body["context"], &["/playlistId", "/id", "/sourceId"]);
            let source = source.parse::<u64>().unwrap_or(0);
            let logs = json!([{"action":"play","json":{"id":id,"sourceId":source,"time":ms/1000,"type":"song"}}]);
            checked(
                state
                    .netease
                    .eapi_post("/api/feedback/weblog", json!({"logs":logs.to_string()}))
                    .await?,
            )?;
        }
        out["platformCode"] = json!(200);
        out["accountDurationSync"] = json!("submitted_unverified");
    } else {
        if !duplicate {
            platforms::qs_request(
                &state,
                "me/recently-played-media",
                json!({"media":[{"type":"track","id":id}]}),
                true,
            )
            .await?;
        }
        out["historySynced"] = json!(true);
        out["note"] = json!(
            "Qishui accepted a recent-play item, but its PC endpoint carries no listening duration."
        );
    }
    if duplicate {
        out["duplicate"] = json!(true);
    } else {
        journal.insert(0, key);
        journal.truncate(600);
        mineradio_core_types::atomic_write_json(&path, &journal)?;
    }
    out["platformSubmitted"] = json!(true);
    Ok(Json(out))
}
