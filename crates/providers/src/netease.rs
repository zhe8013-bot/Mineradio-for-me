use crate::common::{CookieStore, HttpRuntime, ProviderError, render_qr_svg_data_url};
use aes::Aes128;
use aes::cipher::{BlockEncryptMut, KeyInit, KeyIvInit, block_padding::Pkcs7};
use base64::Engine;
use md5::{Digest, Md5};
use serde_json::{Value, json};
use std::path::PathBuf;

type Aes128EcbEnc = ecb::Encryptor<Aes128>;
type Aes128CbcEnc = cbc::Encryptor<Aes128>;

const EAPI_KEY: &[u8; 16] = b"e82ckenh8dichen8";
const WEAPI_PRESET_KEY: &[u8; 16] = b"0CoJUm6Qyw8W8jud";
const WEAPI_IV: &[u8; 16] = b"0102030405060708";

pub fn eapi_encrypt(api_path: &str, payload: &Value) -> String {
    let text = serde_json::to_string(payload).unwrap_or_else(|_| "{}".into());
    let digest_input = format!("nobody{api_path}use{text}md5forencrypt");
    let digest = hex::encode(Md5::digest(digest_input.as_bytes()));
    let plain = format!("{api_path}-36cd479b6b5-{text}-36cd479b6b5-{digest}");
    let buf = plain.as_bytes();
    let mut out = vec![0u8; buf.len() + 16];
    out[..buf.len()].copy_from_slice(buf);
    let ct = Aes128EcbEnc::new(EAPI_KEY.into())
        .encrypt_padded_mut::<Pkcs7>(&mut out, buf.len())
        .expect("eapi pkcs7 padding");
    hex::encode_upper(ct)
}

pub fn aes_cbc_base64(plain: &[u8], key: &[u8; 16], iv: &[u8; 16]) -> String {
    let mut buf = vec![0u8; plain.len() + 16];
    buf[..plain.len()].copy_from_slice(plain);
    let ct = Aes128CbcEnc::new(key.into(), iv.into())
        .encrypt_padded_mut::<Pkcs7>(&mut buf, plain.len())
        .expect("weapi pkcs7 padding");
    base64::engine::general_purpose::STANDARD.encode(ct)
}

pub fn weapi_encrypt_params(payload: &Value, secret_key: &[u8; 16]) -> String {
    let text = serde_json::to_string(payload).unwrap_or_else(|_| "{}".into());
    let first = aes_cbc_base64(text.as_bytes(), WEAPI_PRESET_KEY, WEAPI_IV);
    aes_cbc_base64(first.as_bytes(), secret_key, WEAPI_IV)
}

pub struct NeteaseProvider {
    http: HttpRuntime,
    cookies: CookieStore,
}

impl NeteaseProvider {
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

    pub fn has_login_cookie(&self) -> bool {
        let c = self.cookies.get();
        c.contains("MUSIC_U=")
    }

    pub async fn eapi_post(&self, api_path: &str, mut body: Value) -> Result<Value, ProviderError> {
        let cookie = if api_path.starts_with("/api/login/qrcode/") {
            String::new()
        } else {
            self.cookies.get()
        };
        if let Some(obj) = body.as_object_mut() {
            obj.insert(
                "header".into(),
                json!({
                    "os": "pc",
                    "appver": "3.0.18.203152",
                    "osver": "Microsoft-Windows-10-Professional-build-22631-64bit",
                    "channel": "netease",
                    "requestId": format!("{}", chrono::Utc::now().timestamp_millis()),
                })
                .to_string()
                .into(),
            );
        }
        let params = eapi_encrypt(api_path, &body);
        let url = format!(
            "https://interface.music.163.com{}",
            api_path.replacen("/api/", "/eapi/", 1)
        );
        let resp = self
            .http
            .client
            .post(&url)
            .header("Referer", "https://music.163.com/")
            .header("Cookie", format!("os=pc; appver=3.0.18.203152; {cookie}"))
            .form(&[("params", params)])
            .send()
            .await?;
        let status = resp.status();
        let session = if api_path == "/api/login/qrcode/client/login" && status.is_success() {
            resp.cookies()
                .find(|cookie| cookie.name() == "MUSIC_U" && !cookie.value().is_empty())
                .map(|cookie| format!("MUSIC_U={}", cookie.value()))
        } else {
            None
        };
        let text = resp.text().await?;
        if !status.is_success() {
            return Err(ProviderError::Upstream(format!("Netease HTTP {status}")));
        }
        let mut value: Value = serde_json::from_str(&text)?;
        if api_path == "/api/login/qrcode/client/login" && value["code"] == 803 {
            value["hasCookie"] = json!(session.is_some());
        }
        if value["code"] == 803
            && let Some(session) = session
        {
            self.set_cookie(&session)
                .map_err(|_| ProviderError::Upstream("Session storage unavailable".into()))?;
        }
        Ok(value)
    }

    pub async fn search(
        &self,
        keywords: &str,
        limit: u32,
        offset: u32,
        search_type: u32,
    ) -> Result<Value, ProviderError> {
        self.eapi_post(
            "/api/cloudsearch/pc",
            json!({
                "s": keywords,
                "type": search_type,
                "limit": limit,
                "offset": offset,
                "total": true,
            }),
        )
        .await
    }

    pub async fn song_url_v1(&self, id: &str, level: &str) -> Result<Value, ProviderError> {
        self.eapi_post(
            "/api/song/enhance/player/url/v1",
            json!({
                "ids": format!("[{id}]"),
                "level": level,
                "encodeType": "flac",
            }),
        )
        .await
    }

    pub async fn lyric(&self, id: &str) -> Result<Value, ProviderError> {
        self.eapi_post(
            "/api/song/lyric/v1",
            json!({
                "id": id,
                "cp": false,
                "tv": 0,
                "lv": 0,
                "rv": 0,
                "kv": 0,
                "yv": 0,
                "ytv": 0,
                "yrv": 0,
            }),
        )
        .await
    }

    pub async fn login_status(&self) -> Result<Value, ProviderError> {
        if !self.has_login_cookie() {
            return Ok(
                json!({"loggedIn":false,"vipType":0,"vipLevel":"none","isVip":false,"isSvip":false,"vipLabel":"无VIP"}),
            );
        }
        let body = self
            .eapi_post("/api/w/nuser/account/get", json!({}))
            .await?;
        let logged_in = body.pointer("/profile/userId").is_some();
        Ok(json!({
            "loggedIn": logged_in,
            "userId": body.pointer("/profile/userId"),
            "nickname":body.pointer("/profile/nickname"),
            "avatar":body.pointer("/profile/avatarUrl"),
            "vipType":body.pointer("/profile/vipType"),
            "profile": body.get("profile"),
        }))
    }

    pub async fn login_qr_key(&self) -> Result<Value, ProviderError> {
        self.eapi_post("/api/login/qrcode/unikey", json!({ "type": 1 }))
            .await
    }

    pub fn login_qr_create(&self, unikey: &str) -> Result<Value, ProviderError> {
        let qrurl = format!("https://music.163.com/login?codekey={unikey}");
        let qrimg = render_qr_svg_data_url(&qrurl, 220)?;
        Ok(json!({ "qrurl": qrurl, "qrimg": qrimg }))
    }

    pub async fn login_qr_check(&self, unikey: &str) -> Result<Value, ProviderError> {
        let check = || {
            self.eapi_post(
                "/api/login/qrcode/client/login",
                json!({ "key": unikey, "type": 1 }),
            )
        };
        let first = check().await?;
        if first["code"] == 803
            && first["hasCookie"] != true
            && let Ok(retry) = check().await
            && retry["hasCookie"] == true
        {
            return Ok(retry);
        }
        Ok(first)
    }

    pub async fn user_playlists(
        &self,
        uid: &str,
        limit: u32,
        offset: u32,
    ) -> Result<Value, ProviderError> {
        self.eapi_post(
            "/api/user/playlist",
            json!({ "uid": uid, "limit": limit, "offset": offset, "includeVideo": true }),
        )
        .await
    }

    pub async fn playlist_detail(&self, id: &str) -> Result<Value, ProviderError> {
        self.eapi_post(
            "/api/v6/playlist/detail",
            json!({ "id": id, "n": 100000, "s": 8 }),
        )
        .await
    }

    pub async fn recommend_songs(&self) -> Result<Value, ProviderError> {
        self.eapi_post("/api/v3/discovery/recommend/songs", json!({}))
            .await
    }

    pub async fn personalized(&self, limit: u32) -> Result<Value, ProviderError> {
        self.eapi_post(
            "/api/personalized/playlist",
            json!({ "limit": limit, "total": true, "n": 1000 }),
        )
        .await
    }

    pub async fn album_detail(&self, id: &str) -> Result<Value, ProviderError> {
        self.eapi_post(&format!("/api/v1/album/{id}"), json!({}))
            .await
    }

    pub async fn song_comments(
        &self,
        id: &str,
        limit: u32,
        offset: u32,
    ) -> Result<Value, ProviderError> {
        self.eapi_post(
            &format!("/api/v1/resource/comments/R_SO_4_{id}"),
            json!({ "rid": format!("R_SO_4_{id}"), "limit": limit, "offset": offset, "beforeTime": 0 }),
        )
        .await
    }

    pub async fn listen_data_total(&self) -> Result<Value, ProviderError> {
        self.eapi_post("/api/content/activity/listen/data/total", json!({}))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eapi_encrypt_produces_valid_uppercase_hex_blocks() {
        let hex_ct = eapi_encrypt("/api/song/lyric/v1", &json!({ "id": "186016" }));
        assert!(!hex_ct.is_empty());
        assert_eq!(hex_ct.len() % 32, 0);
        assert!(
            hex_ct
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_lowercase())
        );
    }
}
