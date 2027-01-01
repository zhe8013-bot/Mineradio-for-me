use crate::{ServerState, build_router};
use axum::{
    Router,
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use std::{io, sync::Arc};

pub async fn desktop_router(state: Arc<ServerState>, port: u16, library: Library) -> Router {
    build_router(state.clone())
        .route(
            "/api/local/wallpaper/{kind}/{id}",
            axum::routing::get(wallpaper).with_state(state),
        )
        .route(
            "/api/local/audio/{id}",
            axum::routing::get(local_audio).with_state(library),
        )
        .layer(middleware::from_fn_with_state(port, dispatch))
}

async fn dispatch(State(port): State<u16>, req: Request, next: Next) -> Response {
    let host = format!("127.0.0.1:{port}");
    let headers = req.headers();
    if headers.get(header::HOST).and_then(|h| h.to_str().ok()) != Some(&host)
        || headers
            .get(header::ORIGIN)
            .is_some_and(|v| v != format!("http://{host}").as_str())
        || headers
            .get("sec-fetch-site")
            .is_some_and(|v| v == "cross-site" || v == "same-site")
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    if req.uri().path() == "/api/desktop/runtime" {
        return axum::Json(serde_json::json!({"backend":"rust","node":false})).into_response();
    }
    next.run(req).await
}

pub type Library = Arc<std::sync::Mutex<mineradio_audio::LocalMusicLibrary>>;

async fn local_audio(
    State(library): State<Library>,
    axum::extract::Path(id): axum::extract::Path<String>,
    req: Request,
) -> Response {
    let path = library.lock().ok().and_then(|lib| {
        lib.get(&id)
            .map(|t| std::path::PathBuf::from(&t.local_path))
    });
    let Some(path) = path else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if mineradio_audio::audio_mime_for_path(&path).is_none()
        || mineradio_audio::local_library::local_file_id(&path) != id
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    use tower::ServiceExt;
    tower_http::services::ServeFile::new(path)
        .oneshot(req)
        .await
        .unwrap()
        .into_response()
}

pub async fn serve(
    listener: tokio::net::TcpListener,
    state: Arc<ServerState>,
    library: Library,
) -> io::Result<()> {
    let port = listener.local_addr()?.port();
    let router = desktop_router(state, port, library).await;
    axum::serve(listener, router).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::body::to_bytes;
    use mineradio_core_types::AppPaths;
    use tower::ServiceExt;

    async fn get(app: &Router, path: &str, site: &str) -> Response {
        app.clone()
            .oneshot(
                Request::builder()
                    .uri(path)
                    .header("host", "127.0.0.1:38761")
                    .header("sec-fetch-site", site)
                    .header("range", "bytes=1-3")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn desktop_wallpaper_serves_only_indexed_media_and_previews() {
        let dir = std::env::temp_dir().join(format!("trial-wall-{}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("壁纸.mp4");
        std::fs::write(&file, b"abcdef").unwrap();
        let state = ServerState::from_paths(
            AppPaths::from_user_data_dir(&dir),
            dir.join("public"),
            dir.join("icon.ico"),
            "test",
        );
        for kind in ["media", "preview", "scene"] {
            state
                .wallpaper_files
                .write()
                .unwrap()
                .insert((kind.into(), "sample".into()), file.canonicalize().unwrap());
        }
        let library = mineradio_audio::LocalMusicLibrary::open(&dir);
        let router = desktop_router(state, 38761, Arc::new(std::sync::Mutex::new(library))).await;
        for kind in ["media", "preview"] {
            let url = format!("/api/local/wallpaper/{kind}/sample");
            let response = get(&router, &url, "same-origin").await;
            assert_eq!(response.status(), 206);
            assert_eq!(to_bytes(response.into_body(), 10).await.unwrap(), "bcd");
            assert_eq!(get(&router, &url, "cross-site").await.status(), 403);
        }
        for url in [
            "/api/local/wallpaper/media/unknown",
            "/api/local/wallpaper/scene/sample",
        ] {
            assert_eq!(get(&router, url, "same-origin").await.status(), 404);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn desktop_local_audio_supports_ranges_and_rejects_cross_site_requests() {
        let dir = std::env::temp_dir().join(format!("trial-audio-{}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sample.mp3");
        std::fs::write(&file, b"abcdef").unwrap();
        let mut library = mineradio_audio::LocalMusicLibrary::open(&dir);
        let tracks = library.import_paths(&[file]).unwrap();
        let id = &tracks[0].local_file_id;
        let legacy = serde_json::json!({"version":1,"playlists":[{
            "id":"fixture","name":"test","createdAt":0,"updatedAt":0,
            "tracks":[{"type":"local","localFileId":id,"localUrl":format!("mineradio-local://audio/{id}?v=1")}]
        }]});
        std::fs::write(dir.join("built-in-playlists.json"), legacy.to_string()).unwrap();
        let playlists = mineradio_core_types::BuiltInPlaylistLibrary::open(&dir);
        let page = playlists.read_page("fixture", 0, 1).unwrap();
        let url = page.tracks[0]["localUrl"].as_str().unwrap();
        assert_eq!(url, tracks[0].local_url);
        assert_eq!(page.tracks[0]["localKey"], *id);
        let state = ServerState::from_paths(
            AppPaths::from_user_data_dir(&dir),
            dir.join("public"),
            dir.join("icon.ico"),
            "test",
        );
        let router = desktop_router(state, 38761, Arc::new(std::sync::Mutex::new(library))).await;
        let runtime = get(&router, "/api/desktop/runtime", "same-origin").await;
        let data: serde_json::Value =
            serde_json::from_slice(&to_bytes(runtime.into_body(), 1024).await.unwrap()).unwrap();
        assert_eq!(data["node"], false);
        assert_eq!(data["backend"], "rust");
        let res = get(&router, url, "same-origin").await;
        assert_eq!(res.status(), 206);
        assert_eq!(to_bytes(res.into_body(), 10).await.unwrap(), "bcd");
        assert_eq!(get(&router, url, "cross-site").await.status(), 403);
        assert_eq!(
            get(&router, "/api/local/audio/unknown", "same-origin")
                .await
                .status(),
            404
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}

async fn wallpaper(
    State(state): State<Arc<ServerState>>,
    axum::extract::Path(key): axum::extract::Path<(String, String)>,
    req: Request,
) -> Response {
    use tower::ServiceExt;
    if !matches!(key.0.as_str(), "media" | "preview") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(path) = state.wallpaper_files.read().unwrap().get(&key).cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if std::fs::canonicalize(&path).ok().as_ref() != Some(&path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    tower_http::services::ServeFile::new(path)
        .oneshot(req)
        .await
        .unwrap()
        .into_response()
}
