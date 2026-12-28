use base64::Engine;
use mineradio_core_types::atomic_write_text;
use qrcode::{QrCode, render::svg};
use reqwest::Client;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::Duration;
use thiserror::Error;

pub const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Upstream timeout")]
    Timeout,
    #[error("Authentication required")]
    Unauthorized,
    #[error("Invalid input: {0}")]
    InvalidInput(String),
    #[error("Upstream error: {0}")]
    Upstream(String),
}

#[derive(Clone)]
pub struct HttpRuntime {
    pub client: Client,
}

impl HttpRuntime {
    pub fn new() -> Self {
        let client = Client::builder()
            .user_agent(DEFAULT_UA)
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(15))
            .pool_max_idle_per_host(12)
            .build()
            .expect("failed to build reqwest client");
        Self { client }
    }
}

impl Default for HttpRuntime {
    fn default() -> Self {
        Self::new()
    }
}

pub struct CookieStore {
    path: PathBuf,
    cached: RwLock<String>,
}

impl CookieStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let initial = fs::read_to_string(&path)
            .unwrap_or_default()
            .trim()
            .to_string();
        Self {
            path,
            cached: RwLock::new(initial),
        }
    }

    pub fn get(&self) -> String {
        self.cached.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn reload(&self) -> String {
        let next = fs::read_to_string(&self.path)
            .unwrap_or_default()
            .trim()
            .to_string();
        if let Ok(mut guard) = self.cached.write() {
            *guard = next.clone();
        }
        next
    }

    pub fn set(&self, cookie: &str) -> std::io::Result<()> {
        let normalized = cookie.trim().to_string();
        atomic_write_text(&self.path, &normalized)?;
        if let Ok(mut guard) = self.cached.write() {
            *guard = normalized;
        }
        Ok(())
    }

    pub fn clear(&self) -> std::io::Result<()> {
        if self.path.exists() {
            fs::remove_file(&self.path)?;
        }
        if let Ok(mut guard) = self.cached.write() {
            guard.clear();
        }
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

pub fn parse_cookie_map(raw: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for part in raw.split(';') {
        if let Some((k, v)) = part.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            if !key.is_empty() && !val.is_empty() {
                map.insert(key.to_string(), val.to_string());
            }
        }
    }
    map
}

/// Renders a crisp scalable SVG data URL for 280x280 QR login panels.
pub fn render_qr_svg_data_url(content: &str, size_px: u32) -> Result<String, ProviderError> {
    let code = QrCode::new(content.as_bytes())
        .map_err(|e| ProviderError::InvalidInput(format!("QR encode failed: {e}")))?;
    let svg_xml = code
        .render::<svg::Color<'_>>()
        .min_dimensions(size_px, size_px)
        .quiet_zone(true)
        .dark_color(svg::Color("#000000"))
        .light_color(svg::Color("#ffffff"))
        .build();
    let encoded = base64::engine::general_purpose::STANDARD.encode(svg_xml.as_bytes());
    Ok(format!("data:image/svg+xml;base64,{encoded}"))
}
