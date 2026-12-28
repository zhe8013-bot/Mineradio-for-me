use crate::common::{CookieStore, HttpRuntime, ProviderError, parse_cookie_map};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use url::Url;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QishuiEntitlement {
    pub known: bool,
    pub is_vip: bool,
    pub is_svip: bool,
    pub vip_expire_ms: i64,
    pub svip_expire_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QishuiQualityTier {
    Standard,
    Lossless,
    HiRes,
}

/// Strict Qishui VIP / SVIP rights boundary mirroring `tests/qishui-tier-rights.test.js`:
/// - Unknown membership never grants a premium stream.
/// - VIP may use Lossless, never Hi-Res (reserved for explicit unexpired SVIP).
/// - Expired VIP/SVIP is evaluated independently.
pub fn evaluate_qishui_tier_rights(
    ent: &QishuiEntitlement,
    requested: QishuiQualityTier,
    track_svip_only: bool,
    now_ms: i64,
) -> bool {
    if !ent.known {
        return matches!(requested, QishuiQualityTier::Standard) && !track_svip_only;
    }
    let svip_active = ent.is_svip && (ent.svip_expire_ms == 0 || ent.svip_expire_ms > now_ms);
    let vip_active =
        svip_active || (ent.is_vip && (ent.vip_expire_ms == 0 || ent.vip_expire_ms > now_ms));

    if track_svip_only && !svip_active {
        return false;
    }
    match requested {
        QishuiQualityTier::Standard => true,
        QishuiQualityTier::Lossless => vip_active,
        QishuiQualityTier::HiRes => svip_active,
    }
}

/// Builds the Douyin cross-app scan URL sharing the same Qishui Passport QR token.
pub fn douyin_scan_url(
    qrcode_index_url: &str,
    computer_name: &str,
) -> Result<String, ProviderError> {
    let source = Url::parse(qrcode_index_url)
        .map_err(|e| ProviderError::InvalidInput(format!("invalid qrcode_index_url: {e}")))?;
    let token = source
        .query_pairs()
        .find(|(k, _)| k == "token")
        .map(|(_, v)| v.into_owned())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| ProviderError::InvalidInput("qrcode_index_url 缺少 token".into()))?;
    let mut target = Url::parse("https://bff-pc.qishui.com/light/invoke/scan_login")
        .map_err(|e| ProviderError::InvalidInput(e.to_string()))?;
    let host_name = if computer_name.trim().is_empty() {
        "Windows-PC"
    } else {
        computer_name.trim()
    };
    target
        .query_pairs_mut()
        .append_pair("token", &token)
        .append_pair("os", "Windows")
        .append_pair("computer_name", host_name);
    Ok(target.to_string().replace('+', "%20"))
}

pub struct QishuiProvider {
    http: HttpRuntime,
    cookies: CookieStore,
}

impl QishuiProvider {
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
        let map = parse_cookie_map(&self.cookies.get());
        ["sessionid", "sessionid_ss", "sid_tt"]
            .iter()
            .any(|k| map.contains_key(*k))
    }

    pub fn status_snapshot(&self) -> Value {
        let logged_in = self.has_login_cookie();
        json!({
            "loggedIn": logged_in,
            "provider": "qishui", "label":"汽水音乐", "short":"QS",
            "qrSize":280, "webSession":logged_in,"cookieReady":logged_in,"configured":logged_in,
            "tokenConfigured":false, "oauthConfigured":false, "tokenSource":"",
            "userId":"","nickname":"","vipType":0,"vipLevel":"none","isVip":false,
            "isSvip":false,"vipLabel":"无VIP","membershipKnown":false,
            "scope":"luna.openapi.platform.play_core","oauthScope":"luna.openapi.platform.play_core",
            "playbackMode":if logged_in {"web-session"} else {"recommend-match"},
            "capabilities":{"search":true,"relatedMedia":false,"feedSongTab":logged_in,
                "lyric":true,"playableUrl":logged_in,"login":true,"webOAuth":false,
                "userPlaylists":logged_in,"playlistTracks":logged_in,"webSession":logged_in},
            "message":if logged_in {""} else {"请使用汽水音乐 App 扫描 Mineradio 中的汽水官方二维码；识别失败可改用抖音扫码。未登录时仅保留公开搜索匹配。"},
        })
    }

    pub async fn search(&self, q: &str, cursor: &str) -> Result<Value, ProviderError> {
        let cookie = self.cookies.get();
        let resp = self
            .http
            .client
            .get("https://api.qishui.com/luna/pc/search/track")
            .header("Referer", "https://music.douyin.com/")
            .header("Cookie", cookie)
            .query(&[("q", q), ("cursor", cursor), ("search_method", "input")])
            .send()
            .await?;
        Ok(resp.json().await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vip_can_use_lossless_but_not_hires() {
        let now = 1_750_000_000_000i64;
        let vip = QishuiEntitlement {
            known: true,
            is_vip: true,
            is_svip: false,
            vip_expire_ms: now + 86_400_000,
            svip_expire_ms: 0,
        };
        assert!(evaluate_qishui_tier_rights(
            &vip,
            QishuiQualityTier::Lossless,
            false,
            now
        ));
        assert!(!evaluate_qishui_tier_rights(
            &vip,
            QishuiQualityTier::HiRes,
            false,
            now
        ));
        assert!(!evaluate_qishui_tier_rights(
            &vip,
            QishuiQualityTier::Lossless,
            true,
            now
        ));
    }

    #[test]
    fn unknown_membership_never_grants_premium() {
        let unknown = QishuiEntitlement::default();
        assert!(!evaluate_qishui_tier_rights(
            &unknown,
            QishuiQualityTier::Lossless,
            false,
            100
        ));
        assert!(!evaluate_qishui_tier_rights(
            &unknown,
            QishuiQualityTier::HiRes,
            false,
            100
        ));
    }

    #[test]
    fn douyin_scan_url_preserves_token_and_percent20_spaces() {
        let u = douyin_scan_url("https://qishui.com/qr?token=abc123", "My PC").unwrap();
        assert!(u.contains("token=abc123"));
        assert!(u.contains("computer_name=My%20PC"));
        assert!(!u.contains('+'));
    }
}

pub fn session_fields(fields: &std::collections::HashMap<String, String>) -> Option<String> {
    let valid = |v: &str| {
        !v.is_empty() && v.len() <= 4096 && v.bytes().all(|b| b.is_ascii_graphic() && b != b';')
    };
    let keys = [
        "sessionid",
        "sessionid_ss",
        "sid_tt",
        "uid_tt",
        "uid_tt_ss",
        "sid_guard",
        "passport_csrf_token",
        "passport_csrf_token_default",
        "ttwid",
        "msToken",
    ];
    if !keys[..3]
        .iter()
        .any(|k| fields.get(*k).is_some_and(|v| valid(v)))
    {
        return None;
    }
    Some(
        keys.iter()
            .filter_map(|k| {
                fields
                    .get(*k)
                    .filter(|v| valid(v))
                    .map(|v| format!("{k}={v}"))
            })
            .collect::<Vec<_>>()
            .join("; "),
    )
}
impl QishuiProvider {
    pub async fn verify_session(&self, cookie: &str) -> Result<Value, ProviderError> {
        let v: Value = self
            .http
            .client
            .get("https://api.qishui.com/luna/pc/me")
            .query(&[
                ("aid", "386088"),
                ("app_name", "luna_pc"),
                ("device_platform", "PC"),
                ("version_code", "3.5.2"),
            ])
            .header("Cookie", cookie)
            .timeout(std::time::Duration::from_millis(6500))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        profile(&v)
    }
}
fn profile(v: &Value) -> Result<Value, ProviderError> {
    if v.get("status_code").is_some_and(|c| c != 0 && c != "0") {
        return Err(ProviderError::Unauthorized);
    }
    let data = v.get("data").unwrap_or(v);
    let user = [
        "my_info",
        "myInfo",
        "user",
        "user_info",
        "userInfo",
        "account",
        "me",
    ]
    .iter()
    .find_map(|k| data.get(k).filter(|v| v.is_object()))
    .unwrap_or(data);
    let field = |names: &[&str]| {
        names
            .iter()
            .find_map(|k| user.get(k).or_else(|| data.get(k)).filter(|v| !v.is_null()))
            .cloned()
            .unwrap_or_default()
    };
    let id = field(&["user_id", "userId", "uid", "id"]);
    if !id
        .as_str()
        .is_some_and(|s| !s.trim().is_empty() && s != "0")
        && id.as_u64().unwrap_or(0) == 0
    {
        return Err(ProviderError::Unauthorized);
    }
    Ok(
        json!({"provider":"qishui","loggedIn":true,"profileReady":true,"sessionValidated":true,"webSession":true,"userId":id,"nickname":field(&["nickname","nick_name","name"]),"avatar":field(&["avatar","avatar_url"]),"status":"confirmed"}),
    )
}
#[test]
fn rejects_invalid_session_and_missing_identity() {
    assert!(profile(&json!({"data":{}})).is_err());
    assert!(profile(&json!({"status_code":403,"user_id":1})).is_err());
    assert_eq!(
        profile(&json!({"data":{"my_info":{"uid":"423"}}})).unwrap()["userId"],
        "423"
    );
    assert!(session_fields(&parse_cookie_map("sessionid=bad\r\nvalue")).is_none());
    assert_eq!(
        session_fields(&parse_cookie_map("sessionid=example; unrelated=abc")).unwrap(),
        "sessionid=example"
    );
}
