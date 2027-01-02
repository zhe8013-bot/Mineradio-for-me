mod catalog;
pub use mineradio_providers::KugouProvider;
pub mod desktop;
pub mod releases;
use axum::body::Body;
use axum::extract::{Query, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use mineradio_audio::TrackDecryptor;
use mineradio_core_types::{
    AppPaths, AppVersionResponse, AppVersionUpdateInfo, LoginEasterEggGate, UpdateConfig,
};
use mineradio_cuefield::{
    TransitionRequest, append_feedback, plan_transition, read_feedback_stats,
};
use mineradio_providers::{HttpRuntime, NeteaseProvider, QishuiProvider, QqProvider};
use serde_json::{Value, json};
use std::collections::HashMap;
mod beatmap_cache;
use beatmap_cache::{beatmap_cache_get, beatmap_cache_post, beatmap_cache_status};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tower_http::services::{ServeDir, ServeFile};

pub struct ServerState {
    pub wallpaper_files: RwLock<HashMap<(String, String), PathBuf>>,
    qr_tokens: tokio::sync::Mutex<HashMap<String, (String, std::time::Instant)>>,
    listen_lock: tokio::sync::Mutex<()>,
    pub paths: AppPaths,
    pub version: String,
    pub update_config: UpdateConfig,
    pub http: HttpRuntime,
    pub netease: NeteaseProvider,
    pub qq: QqProvider,
    pub kugou: KugouProvider,
    pub qishui: QishuiProvider,
    pub decryptor: TrackDecryptor,
    pub easter_egg: RwLock<LoginEasterEggGate>,
    pub public_dir: PathBuf,
    pub icon_path: PathBuf,
}

impl ServerState {
    pub async fn clear_sessions(&self) -> std::io::Result<()> {
        let mut pending = self.qr_tokens.lock().await;
        pending.clear();
        let results = [
            self.netease.clear_cookie(),
            self.qq.clear_cookie(),
            self.kugou.clear_cookie(),
            self.qishui.clear_cookie(),
        ];
        results.into_iter().collect()
    }

    pub fn new(app_root: impl Into<PathBuf>, version: impl Into<String>) -> Arc<Self> {
        let root = app_root.into();
        let paths = AppPaths::resolve(&root);
        let http = HttpRuntime::new();
        let easter_egg = LoginEasterEggGate::from_state_file(paths.login_easter_egg_file());
        Arc::new(Self {
            wallpaper_files: Default::default(),
            qr_tokens: Default::default(),
            listen_lock: tokio::sync::Mutex::new(()),
            netease: NeteaseProvider::new(http.clone(), paths.netease_cookie_file()),
            qq: QqProvider::new(http.clone(), paths.qq_cookie_file()),
            kugou: KugouProvider::new(http.clone(), paths.kugou_cookie_file()),
            qishui: QishuiProvider::new(http.clone(), paths.qishui_cookie_file()),
            decryptor: TrackDecryptor,
            easter_egg: RwLock::new(easter_egg),
            public_dir: root.join("public"),
            icon_path: root.join("build").join("icon.ico"),
            paths,
            version: version.into(),
            update_config: UpdateConfig::default(),
            http,
        })
    }

    pub fn from_paths(
        paths: AppPaths,
        public_dir: PathBuf,
        icon_path: PathBuf,
        version: impl Into<String>,
    ) -> Arc<Self> {
        let http = HttpRuntime::new();
        let easter_egg = LoginEasterEggGate::from_state_file(paths.login_easter_egg_file());
        Arc::new(Self {
            wallpaper_files: Default::default(),
            qr_tokens: Default::default(),
            listen_lock: tokio::sync::Mutex::new(()),
            netease: NeteaseProvider::new(http.clone(), paths.netease_cookie_file()),
            qq: QqProvider::new(http.clone(), paths.qq_cookie_file()),
            kugou: KugouProvider::new(http.clone(), paths.kugou_cookie_file()),
            qishui: QishuiProvider::new(http.clone(), paths.qishui_cookie_file()),
            decryptor: TrackDecryptor,
            easter_egg: RwLock::new(easter_egg),
            public_dir,
            icon_path,
            paths,
            version: version.into(),
            update_config: UpdateConfig::default(),
            http,
        })
    }
}

async fn easter_egg_guard(
    State(state): State<Arc<ServerState>>,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    if LoginEasterEggGate::is_protected_route(path) {
        let unlocked = state
            .easter_egg
            .write()
            .map(|mut g| {
                g.reload();
                g.is_unlocked()
            })
            .unwrap_or(false);
        if !unlocked {
            return (
                StatusCode::LOCKED,
                Json(json!({
                    "ok": false,
                    "unlocked": false,
                    "error": "LOGIN_EASTER_EGG_LOCKED",
                    "message": "请先完成登录彩蛋解锁。"
                })),
            )
                .into_response();
        }
    }
    next.run(req).await
}

async fn spotify_removed() -> impl IntoResponse {
    (
        StatusCode::NOT_FOUND,
        Json(json!({
            "ok": false,
            "error": "PROVIDER_REMOVED",
            "message": "该平台接口已从 Mineradio 移除。"
        })),
    )
}

async fn update_external_only() -> impl IntoResponse {
    (
        StatusCode::GONE,
        Json(json!({
            "ok": false,
            "externalOnly": true,
            "error": "UPDATE_EXTERNAL_ONLY",
            "message": "Mineradio 已停用客户端本地下载与快速补丁，请使用外部下载页面。"
        })),
    )
}

async fn app_version(State(state): State<Arc<ServerState>>) -> Json<AppVersionResponse> {
    let manifest_override = std::env::var("MINERADIO_UPDATE_MANIFEST")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    Json(AppVersionResponse {
        name: "mineradio".into(),
        product_name: "Mineradio".into(),
        version: state.version.clone(),
        update: AppVersionUpdateInfo {
            provider: state.update_config.provider.clone(),
            configured: !state.update_config.disabled,
            owner: state.update_config.owner.clone(),
            repo: state.update_config.repo.clone(),
            preview: state.update_config.preview,
            manifest_override,
        },
    })
}

async fn update_latest(State(state): State<Arc<ServerState>>) -> Json<Value> {
    let result = state.newer_release().await;
    let latest = result.as_ref().ok().and_then(|r| r.as_ref());
    let url = releases::RELEASES;
    Json(
        json!({"ok":result.is_ok(),"configured":!state.update_config.disabled,"currentVersion":state.version,
    "latestVersion":latest.map(|i|&i.version).unwrap_or(&state.version),"updateAvailable":latest.is_some(),"hasUpdate":latest.is_some(),
    "release":{"htmlUrl":url,"downloadPageUrl":url,"summary":result.as_ref().err()},"error":result.as_ref().err()}),
    )
}

async fn platform_capabilities(State(state): State<Arc<ServerState>>) -> Json<Value> {
    let qishui_logged = state.qishui.has_login_cookie();
    Json(json!({
        "netease": {
            "playlists": true,
            "likeRead": true,
            "likeWrite": true,
            "albumRead": true,
            "albumCollect": true,
            "commentsRead": true,
            "commentsWrite": true,
            "listenReport": "experimental-unverified"
        },
        "qq": {
            "playlists": true,
            "likeRead": true,
            "likeWrite": false,
            "albumRead": true,
            "albumCollect": false,
            "commentsRead": true,
            "commentsWrite": false,
            "listenReport": false
        },
        "kugou": {
            "playlists": true,
            "likeRead": true,
            "likeWrite": true,
            "albumRead": false,
            "albumCollect": false,
            "commentsRead": false,
            "commentsWrite": false,
            "listenReport": false
        },
        "qishui": {
            "playlists": true,
            "likeRead": true,
            "likeWrite": qishui_logged,
            "albumRead": false,
            "albumCollect": qishui_logged,
            "commentsRead": qishui_logged,
            "commentsWrite": qishui_logged,
            "recentPlayReport": qishui_logged,
            "listenReport": false
        }
    }))
}

fn map_netease_song(s: &Value) -> Value {
    let raw_artists = s
        .get("ar")
        .or_else(|| s.get("artists"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let artists: Vec<Value> = raw_artists
        .iter()
        .filter_map(|a| {
            let name = a.get("name").and_then(Value::as_str)?.trim();
            if name.is_empty() {
                return None;
            }
            Some(json!({
                "id": a.get("id").cloned().unwrap_or(Value::Null),
                "name": name,
            }))
        })
        .collect();
    let artist_joined = artists
        .iter()
        .filter_map(|a| a.get("name").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join(" / ");
    let first_artist_id = artists
        .first()
        .and_then(|a| a.get("id"))
        .cloned()
        .unwrap_or(Value::Null);
    let album = s
        .get("al")
        .or_else(|| s.get("album"))
        .unwrap_or(&Value::Null);

    json!({
        "provider": "netease",
        "source": "netease",
        "type": "song",
        "id": s.get("id").cloned().unwrap_or(Value::Null),
        "name": s.get("name").and_then(Value::as_str).unwrap_or(""),
        "artist": artist_joined,
        "artists": artists,
        "artistId": first_artist_id,
        "album": album.get("name").and_then(Value::as_str).unwrap_or(""),
        "albumId": album.get("id").cloned().unwrap_or_else(|| json!("")),
        "cover": album.get("picUrl").or_else(|| album.get("coverUrl")).and_then(Value::as_str).unwrap_or(""),
        "duration": s.get("dt").or_else(|| s.get("duration")).and_then(Value::as_u64).unwrap_or(0),
        "popularity": s.get("pop").and_then(Value::as_f64).unwrap_or(0.0),
        "searchRank": Value::Null,
        "fee": s.get("fee").cloned().unwrap_or(Value::Null),
    })
}

async fn discover_home(State(state): State<Arc<ServerState>>) -> Json<Value> {
    let now = chrono::Utc::now().timestamp_millis();
    if !state.netease.has_login_cookie() {
        let playlists = state
            .netease
            .personalized(8)
            .await
            .ok()
            .and_then(|b| {
                b.get("result")
                    .or_else(|| b.get("data"))
                    .and_then(Value::as_array)
                    .cloned()
            })
            .unwrap_or_default()
            .into_iter()
            .take(8)
            .map(|pl| {
                json!({
                    "provider": "netease",
                    "source": "netease",
                    "type": "playlist",
                    "id": pl.get("id").cloned().unwrap_or(Value::Null),
                    "name": pl.get("name").and_then(Value::as_str).unwrap_or(""),
                    "cover": pl.get("picUrl").or_else(|| pl.get("coverImgUrl")).and_then(Value::as_str).unwrap_or(""),
                    "trackCount": pl.get("trackCount").and_then(Value::as_u64).unwrap_or(0),
                    "playCount": pl.get("playCount").and_then(Value::as_u64).unwrap_or(0),
                    "creator": "",
                    "tag": "推荐歌单"
                })
            })
            .collect::<Vec<_>>();

        return Json(json!({
            "loggedIn": false,
            "user": Value::Null,
            "dailySongs": [],
            "dailySongTotal": 0,
            "dailySongsComplete": true,
            "playlists": playlists,
            "podcasts": [],
            "mode": "starter",
            "updatedAt": now,
        }));
    }

    let daily_raw = state
        .netease
        .recommend_songs()
        .await
        .ok()
        .and_then(|b| {
            b.pointer("/data/dailySongs")
                .or_else(|| b.pointer("/data/recommend"))
                .and_then(Value::as_array)
                .cloned()
        })
        .unwrap_or_default();
    let daily_songs: Vec<Value> = daily_raw.iter().map(map_netease_song).collect();

    Json(json!({
        "loggedIn": true,
        "dailySongs": daily_songs,
        "dailySongTotal": daily_songs.len(),
        "dailySongsComplete": true,
        "playlists": [],
        "podcasts": [],
        "updatedAt": now,
    }))
}

async fn cuefield_transition(
    State(state): State<Arc<ServerState>>,
    Json(mut req): Json<TransitionRequest>,
) -> Response {
    let (from, to) = (req.from_key.trim(), req.to_key.trim());
    if from.is_empty() || to.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"ok":false,"error":"CUEFIELD_CACHE_KEYS_REQUIRED"})),
        )
            .into_response();
    }
    if from == to {
        return Json(json!({"ok": false, "error": "CUEFIELD_INVALID_PAIR"})).into_response();
    }
    if req.from_map.is_null() {
        req.from_map = beatmap_cache::read_map(&state, from);
    }
    if req.to_map.is_null() {
        req.to_map = beatmap_cache::read_map(&state, to);
    }
    if req.from_map.is_null() || req.to_map.is_null() {
        return Json(json!({
            "ok": false, "error": "CUEFIELD_CACHE_MISS",
            "needFromMap": req.from_map.is_null(), "needToMap": req.to_map.is_null()
        }))
        .into_response();
    }
    Json(plan_transition(&req).playback_response()).into_response()
}

async fn cuefield_feedback_get(State(state): State<Arc<ServerState>>) -> Json<Value> {
    let stats = read_feedback_stats(&state.paths.cuefield_feedback_file());
    Json(json!({ "ok": true, "stats": stats }))
}

async fn cuefield_feedback_post(
    State(state): State<Arc<ServerState>>,
    Json(body): Json<Value>,
) -> Response {
    match append_feedback(&state.paths.cuefield_feedback_file(), &body) {
        Ok(record) => Json(json!({ "ok": true, "record": record })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn netease_login_status(State(state): State<Arc<ServerState>>) -> Response {
    match state.netease.login_status().await {
        Ok(val) => Json(val).into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "loggedIn": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn netease_logout(State(state): State<Arc<ServerState>>) -> Json<Value> {
    state.qr_tokens.lock().await.remove("netease");
    if state.netease.clear_cookie().is_err() {
        return Json(json!({"ok":false,"error":"STORAGE_UNAVAILABLE"}));
    }
    Json(json!({ "ok": true }))
}

async fn netease_search(
    State(state): State<Arc<ServerState>>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let kw = q
        .get("keywords")
        .or_else(|| q.get("q"))
        .cloned()
        .unwrap_or_default();
    let limit: u32 = q
        .get("limit")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(20)
        .clamp(1, 50);
    let offset: u32 = q
        .get("offset")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    if kw.trim().is_empty() {
        return Json(json!({
            "songs": [],
            "offset": offset,
            "limit": limit,
            "nextOffset": offset,
            "hasMore": false
        }))
        .into_response();
    }
    match state.netease.search(&kw, limit, offset, 1).await {
        Ok(v) => {
            let raw = v
                .pointer("/result/songs")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let songs: Vec<Value> = raw.iter().map(map_netease_song).collect();
            let count = songs.len() as u32;
            Json(json!({
                "songs": songs,
                "offset": offset,
                "limit": limit,
                "nextOffset": offset + count,
                "hasMore": count >= limit,
            }))
            .into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string(), "songs": [] })),
        )
            .into_response(),
    }
}

async fn netease_song_url(
    State(state): State<Arc<ServerState>>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let Some(id) = q.get("id").filter(|s| !s.trim().is_empty()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Missing song id" })),
        )
            .into_response();
    };
    let level = match q.get("quality").map(String::as_str).unwrap_or("") {
        "lossless" | "flac" => "lossless",
        "hires" => "hires",
        _ => "exhigh",
    };
    let logged_in = state.netease.has_login_cookie();
    match state.netease.song_url_v1(id, level).await {
        Ok(v) => {
            let item = v.pointer("/data/0").cloned().unwrap_or_else(|| json!({}));
            let url = item.get("url").and_then(Value::as_str).unwrap_or("");
            let free_trial = item.get("freeTrialInfo").filter(|x| !x.is_null());
            let br = item.get("br").and_then(Value::as_u64).unwrap_or(0);
            if !url.is_empty() {
                Json(json!({
                    "provider": "netease",
                    "source": "netease",
                    "url": url,
                    "playable": true,
                    "trial": free_trial.is_some(),
                    "trialInfo": free_trial,
                    "level": level,
                    "quality": level,
                    "br": br,
                    "loggedIn": logged_in,
                    "vipType": 0,
                    "vipLevel": "none",
                    "isVip": false,
                    "isSvip": false,
                    "vipLabel": if logged_in { "已登录" } else { "无VIP" }
                }))
                .into_response()
            } else {
                Json(json!({
                    "provider": "netease",
                    "source": "netease",
                    "url": Value::Null,
                    "playable": false,
                    "trial": false,
                    "reason": "url_unavailable",
                    "message": "当前曲目在未登录或当前音源下暂无直连流",
                    "loggedIn": logged_in,
                }))
                .into_response()
            }
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string(), "playable": false })),
        )
            .into_response(),
    }
}

async fn netease_lyric(
    State(state): State<Arc<ServerState>>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let Some(id) = q.get("id").filter(|s| !s.trim().is_empty()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Missing song id", "lyric": "" })),
        )
            .into_response();
    };
    match state.netease.lyric(id).await {
        Ok(body) => Json(json!({
            "lyric": body.pointer("/lrc/lyric").and_then(Value::as_str).unwrap_or(""),
            "tlyric": body.pointer("/tlyric/lyric").and_then(Value::as_str).unwrap_or(""),
            "yrc": body.pointer("/yrc/lyric").and_then(Value::as_str).unwrap_or(""),
            "ytlrc": body.pointer("/ytlrc/lyric").and_then(Value::as_str).unwrap_or(""),
            "romalrc": body.pointer("/romalrc/lyric").and_then(Value::as_str).unwrap_or(""),
            "yromalrc": body.pointer("/yromalrc/lyric").and_then(Value::as_str).unwrap_or(""),
            "source": "lyric_v1_rust"
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string(), "lyric": "" })),
        )
            .into_response(),
    }
}

async fn qq_login_status(State(state): State<Arc<ServerState>>) -> Response {
    match state.qq.login_status().await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "loggedIn": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn qq_logout(State(state): State<Arc<ServerState>>) -> Json<Value> {
    if state.qq.clear_cookie().is_err() {
        return Json(json!({"ok":false,"error":"STORAGE_UNAVAILABLE"}));
    }
    Json(json!({"provider":"qq","ok":true,"loggedIn":false}))
}

async fn qq_search(
    State(state): State<Arc<ServerState>>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let kw = q
        .get("keywords")
        .or_else(|| q.get("q"))
        .cloned()
        .unwrap_or_default();
    let limit = q
        .get("limit")
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|n| *n != 0)
        .unwrap_or(12)
        .clamp(4, 30);
    let offset = q
        .get("offset")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    if kw.trim().is_empty() {
        return Json(json!({"provider":"qq","songs":[],"offset":offset,"limit":limit,"nextOffset":offset,"hasMore":false})).into_response();
    }
    let page = q
        .get("page")
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| (offset / limit).saturating_add(1))
        .max(1);
    match state.qq.search(&kw, page, limit).await {
        Ok(v) => {
            let list = v
                .pointer("/req_1/data/body/song/list")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let count = list.len() as u32;
            let songs = catalog::platforms::songs("qq", &list);
            Json(json!({
                "provider": "qq",
                "songs": songs,
                "offset": offset,
                "limit": limit,
                "nextOffset": offset.saturating_add(count),
                "hasMore": count >= limit,
            }))
            .into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "provider": "qq", "error": e.to_string(), "songs": [] })),
        )
            .into_response(),
    }
}

async fn kugou_login_status(State(state): State<Arc<ServerState>>) -> Json<Value> {
    Json(state.kugou.account_status().await)
}

async fn kugou_logout(State(state): State<Arc<ServerState>>) -> Json<Value> {
    if state.kugou.clear_cookie().is_err() {
        return Json(json!({"ok":false,"error":"STORAGE_UNAVAILABLE"}));
    }
    Json(json!({"provider":"kugou","ok":true,"loggedIn":false}))
}

async fn kugou_search(
    State(state): State<Arc<ServerState>>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let kw = q
        .get("keywords")
        .or_else(|| q.get("q"))
        .cloned()
        .unwrap_or_default();
    let limit = q
        .get("limit")
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|n| *n != 0)
        .unwrap_or(12)
        .clamp(4, 20);
    let offset = q
        .get("offset")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    if kw.trim().is_empty() {
        return Json(json!({"provider":"kugou","songs":[],"offset":offset,"limit":limit,"nextOffset":offset,"hasMore":false})).into_response();
    }
    let page = q
        .get("page")
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| (offset / limit).saturating_add(1))
        .max(1);
    match state.kugou.search(&kw, page, limit).await {
        Ok(v) => {
            let list = v
                .pointer("/data/lists")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let count = list.len() as u32;
            let songs = catalog::platforms::songs("kugou", &list);
            Json(json!({ "provider": "kugou", "songs": songs,"offset": offset,"limit":limit,"nextOffset":offset.saturating_add(count),"hasMore":count>=limit })).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "provider": "kugou", "error": e.to_string(), "songs": [] })),
        )
            .into_response(),
    }
}

async fn qishui_status(State(state): State<Arc<ServerState>>) -> Json<Value> {
    if !state.qishui.has_login_cookie() {
        return Json(state.qishui.status_snapshot());
    }
    Json(
        match state.qishui.verify_session(&state.qishui.cookie()).await {
            Ok(v) => {
                let mut info = state.qishui.status_snapshot();
                if let (Some(fields), Some(profile)) = (info.as_object_mut(), v.as_object()) {
                    fields.extend(profile.clone());
                }
                info
            }
            Err(mineradio_providers::ProviderError::Unauthorized) => {
                json!({"provider":"qishui","loggedIn":false,"reauthRequired":true})
            }
            Err(_) => {
                json!({"provider":"qishui","loggedIn":false,"stale":true,"error":"ACCOUNT_CHECK_FAILED"})
            }
        },
    )
}

async fn qishui_logout(State(state): State<Arc<ServerState>>) -> Json<Value> {
    state.qr_tokens.lock().await.remove("qishui");
    if state.qishui.clear_cookie().is_err() {
        return Json(json!({"ok":false,"error":"STORAGE_UNAVAILABLE"}));
    }
    let mut status = state.qishui.status_snapshot();
    status["ok"] = json!(true);
    Json(status)
}

async fn proxy_cover(
    State(state): State<Arc<ServerState>>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let Some(target) = q
        .get("url")
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
    else {
        return (
            StatusCode::BAD_REQUEST,
            [(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")],
            "Invalid cover url",
        )
            .into_response();
    };
    let Ok(resp) = state
        .http
        .client
        .get(target)
        .header("Referer", "https://music.163.com/")
        .send()
        .await
    else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::OK);
    let ct = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .cloned()
        .unwrap_or_else(|| HeaderValue::from_static("image/jpeg"));
    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, ct)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header("Cross-Origin-Resource-Policy", "cross-origin")
        .header(header::CACHE_CONTROL, "public, max-age=86400");
    if let Some(cl) = resp.headers().get(header::CONTENT_LENGTH) {
        builder = builder.header(header::CONTENT_LENGTH, cl);
    }
    builder
        .body(Body::from_stream(resp.bytes_stream()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn proxy_audio(
    State(state): State<Arc<ServerState>>,
    Query(q): Query<HashMap<String, String>>,
    req: Request,
) -> Response {
    let Some(target) = q
        .get("url")
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
    else {
        return (StatusCode::BAD_REQUEST, "Missing url").into_response();
    };
    let mut upstream = state
        .http
        .client
        .get(target)
        .header("Referer", "https://music.163.com/");
    if let Some(range) = req.headers().get(header::RANGE) {
        upstream = upstream.header(header::RANGE, range);
    }
    let Ok(resp) = upstream.send().await else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::OK);
    if let Some(spade_a) = q.get("spadeA").filter(|s| !s.trim().is_empty()) {
        let Ok(raw) = resp.bytes().await else {
            return StatusCode::BAD_GATEWAY.into_response();
        };
        return match state.decryptor.decrypt(&raw, spade_a, None, None) {
            Ok(dec) => {
                let mime = if dec.meta.is_flac {
                    "audio/flac"
                } else {
                    "audio/mp4"
                };
                Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, mime)
                    .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                    .header(header::CACHE_CONTROL, "no-store")
                    .body(Body::from(dec.buffer))
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
            }
            Err(_) => StatusCode::BAD_GATEWAY.into_response(),
        };
    }

    let mut builder = Response::builder()
        .status(status)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    for key in [
        header::CONTENT_TYPE,
        header::CONTENT_LENGTH,
        header::CONTENT_RANGE,
    ] {
        if let Some(v) = resp.headers().get(&key) {
            builder = builder.header(key, v);
        }
    }
    builder
        .body(Body::from_stream(resp.bytes_stream()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

pub fn build_router(state: Arc<ServerState>) -> Router {
    let static_service = ServeDir::new(&state.public_dir).append_index_html_on_directories(true);
    let favicon_service = ServeFile::new(&state.icon_path);

    catalog::routes()
        .route("/api/spotify", any(spotify_removed))
        .route("/api/spotify/{*rest}", any(spotify_removed))
        .route("/api/app/version", get(app_version))
        .route("/api/update/latest", get(update_latest))
        .route("/api/platform/capabilities", get(platform_capabilities))
        .route("/api/discover/home", get(discover_home))
        .route("/api/update/download", any(update_external_only))
        .route("/api/update/download/status", any(update_external_only))
        .route("/api/update/patch", any(update_external_only))
        .route("/api/update/patch/status", any(update_external_only))
        .route("/api/beatmap/cache/status", get(beatmap_cache_status))
        .route(
            "/api/beatmap/cache",
            get(beatmap_cache_get).post(beatmap_cache_post),
        )
        .route("/api/cuefield/transition", post(cuefield_transition))
        .route(
            "/api/cuefield/feedback",
            get(cuefield_feedback_get).post(cuefield_feedback_post),
        )
        .route("/api/login/status", get(netease_login_status))
        .route("/api/logout", post(netease_logout).get(netease_logout))
        .route("/api/search", get(netease_search))
        .route("/api/song/url", get(netease_song_url))
        .route("/api/lyric", get(netease_lyric))
        .route("/api/qq/login/status", get(qq_login_status))
        .route("/api/qq/logout", post(qq_logout).get(qq_logout))
        .route("/api/qq/search", get(qq_search))
        .route("/api/kugou/login/status", get(kugou_login_status))
        .route("/api/kugou/logout", post(kugou_logout).get(kugou_logout))
        .route("/api/kugou/search", get(kugou_search))
        .route("/api/qishui/status", get(qishui_status))
        .route("/api/qishui/login/status", get(qishui_status))
        .route("/api/qishui/logout", post(qishui_logout).get(qishui_logout))
        .route("/api/cover", get(proxy_cover))
        .route("/api/audio", get(proxy_audio))
        .route("/api/proxy/audio", get(proxy_audio))
        .route_service("/favicon.ico", favicon_service)
        .fallback_service(static_service)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            easter_egg_guard,
        ))
        .with_state(state)
}

pub async fn serve_tcp(
    listener: tokio::net::TcpListener,
    state: Arc<ServerState>,
) -> std::io::Result<()> {
    let router = build_router(state);
    axum::serve(listener, router).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tower::ServiceExt;

    pub(super) fn offline_contracts() -> Value {
        let fixtures: Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/offline-contracts.json"
        ))
        .unwrap();
        let required: Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/required-offline-cases.json"
        ))
        .unwrap();
        for group in ["providers", "pages"] {
            let mut seen = std::collections::HashSet::new();
            for row in fixtures[group].as_array().unwrap() {
                let key = if group == "providers" {
                    assert!(row.get("core").is_some(), "{row}");
                    row["input"].clone()
                } else {
                    json!([row["query"]["offset"], row["query"]["limit"]])
                };
                assert!(seen.insert(key), "duplicate {group}: {row}");
            }
            let keys = required[group].as_array().unwrap();
            assert!(!keys.is_empty());
            for key in keys {
                assert!(seen.contains(key), "missing {group}: {key}");
            }
        }
        fixtures
    }

    #[test]
    fn provider_aliases_are_entry_specific() {
        for row in offline_contracts()["providers"].as_array().unwrap() {
            let provider = mineradio_core_types::ProviderId::parse(row["input"].as_str().unwrap());
            assert_eq!(json!(provider.map(|p| p.as_str())), row["core"], "{row}");
        }
    }

    #[tokio::test]
    async fn playlist_page_errors_keep_status_and_body_offline() {
        // Fail before any network I/O, including when the host has a proxy configured.
        struct Offline;
        impl reqwest::dns::Resolve for Offline {
            fn resolve(&self, _: reqwest::dns::Name) -> reqwest::dns::Resolving {
                Box::pin(async { Err("offline fixture".into()) })
            }
        }
        let client = reqwest::Client::builder()
            .no_proxy()
            .dns_resolver(Arc::new(Offline))
            .build()
            .unwrap();
        let dir = std::env::temp_dir().join(format!("mineradio-page-{}", rand::random::<u64>()));
        let mut state = ServerState::from_paths(
            AppPaths::from_user_data_dir(&dir),
            dir.clone(),
            dir.join("icon.ico"),
            "fixture",
        );
        Arc::get_mut(&mut state).unwrap().netease =
            NeteaseProvider::new(HttpRuntime { client }, dir.join(".cookie"));
        let app = build_router(state);
        for (query, status, expected) in [
            (
                "id=%20%09",
                StatusCode::BAD_REQUEST,
                json!({"error":"Missing playlist id","tracks":[]}),
            ),
            (
                "id=fixture&offset=bad&limit=-1",
                StatusCode::BAD_GATEWAY,
                json!({"ok":false,"success":false,"error":"PROVIDER_UNAVAILABLE"}),
            ),
        ] {
            let req = Request::builder()
                .uri(format!("/api/playlist/tracks?{query}"))
                .body(Body::empty())
                .unwrap();
            let response = app.clone().oneshot(req).await.unwrap();
            assert_eq!(response.status(), status, "{query}");
            let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
                .await
                .unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                expected,
                "{query}"
            );
        }
    }

    #[tokio::test]
    async fn api_contract_matches_electron_server() {
        let dir = std::env::temp_dir().join(format!("mineradio-srv-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let state = ServerState::from_paths(
            AppPaths::from_user_data_dir(&dir),
            dir.clone(),
            dir.join("icon.ico"),
            "2.2.4",
        );
        let app = build_router(state);

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/app/version")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 1024 * 64)
            .await
            .unwrap();
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["version"], "2.2.4");

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/spotify/status")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/update/download")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::GONE);

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/login/qr/key")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::LOCKED);

        for (path, expected) in [
            ("/api/qishui/login/qrcode", StatusCode::LOCKED),
            ("/api/playlist/tracks", StatusCode::BAD_REQUEST),
            ("/api/qq/lyric", StatusCode::BAD_REQUEST),
            ("/api/listen/total", StatusCode::UNAUTHORIZED),
            ("/api/podcast/my", StatusCode::OK),
        ] {
            let response = app
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), expected, "{path}");
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
