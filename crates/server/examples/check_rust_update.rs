// Manual post-release test. Use an empty profile and never execute the download.
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use mineradio_core_types::{AppPaths, UpdateConfig, parse_latest_yml};
use mineradio_server::{ServerState, build_router};
use tower::ServiceExt;

#[tokio::main]
async fn main() {
    let manifest = std::fs::read_to_string("docs/update/latest-rust.yml").unwrap();
    let expected = parse_latest_yml(&manifest, &UpdateConfig::default()).unwrap();
    let previous = std::env::args()
        .nth(1)
        .expect("pass a previous Rust version");
    let profile = std::env::temp_dir().join(format!("mineradio-update-{}", rand::random::<u64>()));
    std::fs::create_dir(&profile).unwrap();
    for (version, available) in [(&previous, true), (&expected.version, false)] {
        let state = ServerState::from_paths(
            AppPaths::from_user_data_dir(&profile),
            profile.join("public"),
            profile.join("icon.ico"),
            version.as_str(),
        );
        let response = build_router(state.clone())
            .oneshot(
                Request::get("/api/update/latest")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(response.status().is_success());
        let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
        let data: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(data["ok"], true, "{data}");
        assert_eq!(data["currentVersion"], version.as_str());
        assert_eq!(data["latestVersion"], expected.version);
        assert_eq!(data["updateAvailable"], available);
        println!("{version} update available = {available}");
        if available {
            let item = state.newer_release().await.unwrap().unwrap();
            assert_eq!(item.installer_url, expected.installer_url);
            assert_eq!(item.sha512_base64, expected.sha512_base64);
            assert_eq!(item.size, expected.size);
            let exe = state.fetch_installer(&item, |_| {}).await.unwrap();
            assert_eq!(exe.len() as u64, expected.size);
            println!("Verified installer size and SHA-512, {} bytes", exe.len());
        }
    }
    std::fs::remove_dir(&profile).unwrap();
}
