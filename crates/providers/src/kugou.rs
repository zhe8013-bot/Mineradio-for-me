use crate::common::{CookieStore, HttpRuntime, ProviderError, parse_cookie_map};
use base64::Engine;
use serde_json::{Value, json};
use std::path::PathBuf;

pub struct KugouProvider {
    http: HttpRuntime,
    cookies: CookieStore,
}

impl KugouProvider {
    pub fn new(http: HttpRuntime, cookie_path: PathBuf) -> Self {
        Self {
            http,
            cookies: CookieStore::new(cookie_path),
        }
    }

    pub fn cookie(&self) -> String {
        self.cookies.get()
    }

    pub fn set_cookie(&self, raw: &str) -> std::io::Result<()> {
        self.cookies.set(raw)
    }

    pub fn clear_cookie(&self) -> std::io::Result<()> {
        self.cookies.clear()
    }

    pub fn extract_auth(&self) -> (String, String) {
        let map = parse_cookie_map(&self.cookies.get());
        let token = map
            .get("t")
            .or_else(|| map.get("token"))
            .cloned()
            .unwrap_or_default();
        let userid = map
            .get("userid")
            .or_else(|| map.get("KugooID"))
            .cloned()
            .unwrap_or_default();
        (userid, token)
    }

    pub fn login_status(&self) -> Value {
        let (userid, token) = self.extract_auth();
        let logged_in = !userid.is_empty() && !token.is_empty();
        json!({
            "loggedIn": logged_in,
            "userid": userid,
            "hasToken": !token.is_empty(),
        })
    }

    pub async fn search(
        &self,
        keyword: &str,
        page: u32,
        pagesize: u32,
    ) -> Result<Value, ProviderError> {
        let resp = self
            .http
            .client
            .get("https://songsearch.kugou.com/song_search_v2")
            .query(&[
                ("keyword", keyword),
                ("page", &page.to_string()),
                ("pagesize", &pagesize.to_string()),
                ("platform", "WebFilter"),
            ])
            .send()
            .await?;
        Ok(resp.json().await?)
    }

    pub async fn lyric(
        &self,
        hash: &str,
        keyword: &str,
        duration_ms: u64,
    ) -> Result<Value, ProviderError> {
        let search: Value = self
            .http
            .client
            .get("https://krcs.kugou.com/search")
            .query(&[
                ("ver", "1"),
                ("man", "yes"),
                ("client", "mobi"),
                ("keyword", keyword),
                ("duration", &duration_ms.to_string()),
                ("hash", hash),
            ])
            .send()
            .await?
            .json()
            .await?;
        let Some(cand) = search
            .get("candidates")
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
        else {
            return Ok(json!({ "lrc": "", "tlyric": "" }));
        };
        let id = cand.get("id").and_then(Value::as_str).unwrap_or("");
        let accesskey = cand.get("accesskey").and_then(Value::as_str).unwrap_or("");
        if id.is_empty() || accesskey.is_empty() {
            return Ok(json!({ "lrc": "", "tlyric": "" }));
        }
        let dl: Value = self
            .http
            .client
            .get("https://lyrics.kugou.com/download")
            .query(&[
                ("ver", "1"),
                ("client", "pc"),
                ("id", id),
                ("accesskey", accesskey),
                ("fmt", "lrc"),
                ("charset", "utf8"),
            ])
            .send()
            .await?
            .json()
            .await?;
        let raw_b64 = dl.get("content").and_then(Value::as_str).unwrap_or("");
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(raw_b64)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        Ok(json!({ "lrc": decoded, "tlyric": "" }))
    }
}
