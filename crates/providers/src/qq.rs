use crate::common::{CookieStore, HttpRuntime, ProviderError, parse_cookie_map};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;

pub const QQ_VIP_STALE_POSITIVE_GRACE_MS: i64 = 10 * 60 * 1000;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QqVipResolution {
    pub is_vip: bool,
    pub is_svip: bool,
    pub vip_type: i64,
    pub vip_level: i64,
    pub vip_state: String,
    pub expire_at: i64,
    pub resolved: bool,
}

fn canonical_key(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn primitive_signal(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()).map(|x| x > 0.0),
        Value::String(s) => {
            let t = s.trim().to_ascii_lowercase();
            if t.is_empty() {
                return None;
            }
            if let Ok(num) = t.parse::<f64>() {
                return Some(num > 0.0);
            }
            match t.as_str() {
                "true" | "yes" | "active" | "valid" | "opened" | "open" | "vip" | "svip"
                | "premium" | "member" | "已开通" | "有效" | "会员" | "绿钻" | "豪华绿钻" => {
                    Some(true)
                }
                "false" | "no" | "none" | "normal" | "ordinary" | "expired" | "inactive"
                | "closed" | "invalid" | "未开通" | "已过期" | "过期" | "普通用户" | "普通账号"
                | "非会员" => Some(false),
                _ => None,
            }
        }
        _ => None,
    }
}

fn normalize_expiry_ms(v: &Value) -> i64 {
    let raw = match v {
        Value::Number(n) => n.as_i64().unwrap_or(0),
        Value::String(s) => s.trim().parse::<i64>().unwrap_or(0),
        _ => 0,
    };
    if raw <= 0 {
        return 0;
    }
    if raw < 10_000_000_000 {
        raw * 1000
    } else {
        raw
    }
}

/// Strict account-scoped QQ Music VIP / SVIP normalizer mirroring `qq-vip-api.js`.
pub fn normalize_qq_vip_payload(payload: &Value, now_ms: i64) -> QqVipResolution {
    let mut res = QqVipResolution {
        vip_state: "unknown".into(),
        ..Default::default()
    };
    let mut saw_vip_signal: Option<bool> = None;
    let mut saw_svip_signal: Option<bool> = None;
    let mut vip_expiry = 0i64;
    let mut svip_expiry = 0i64;

    fn walk(
        node: &Value,
        depth: usize,
        saw_vip: &mut Option<bool>,
        saw_svip: &mut Option<bool>,
        vip_exp: &mut i64,
        svip_exp: &mut i64,
        vip_level: &mut i64,
    ) {
        if depth > 8 {
            return;
        }
        if let Some(obj) = node.as_object() {
            for (k, v) in obj {
                let ck = canonical_key(k);
                if matches!(
                    ck.as_str(),
                    "issvip"
                        | "isupervip"
                        | "inewsupervip"
                        | "svip"
                        | "issupervip"
                        | "supervip"
                        | "isluxuryvip"
                        | "luxuryvip"
                        | "sviptype"
                        | "sviplevel"
                        | "superviptype"
                        | "superviplevel"
                        | "greensvip"
                ) {
                    if let Some(sig) = primitive_signal(v) {
                        *saw_svip = Some(saw_svip.unwrap_or(false) || sig);
                    }
                } else if matches!(
                    ck.as_str(),
                    "isvip"
                        | "ivipflag"
                        | "inewvip"
                        | "vip"
                        | "vipflag"
                        | "isgreenvip"
                        | "greenvip"
                        | "viptype"
                        | "viplevel"
                        | "greenviptype"
                        | "greenviplevel"
                        | "greenlevel"
                        | "musicviptype"
                ) {
                    if let Some(sig) = primitive_signal(v) {
                        *saw_vip = Some(saw_vip.unwrap_or(false) || sig);
                    }
                    if ck.contains("level")
                        && let Some(lv) = v.as_i64()
                    {
                        *vip_level = (*vip_level).max(lv);
                    }
                } else if matches!(
                    ck.as_str(),
                    "svipexpiretime"
                        | "svipendtime"
                        | "supervipexpiretime"
                        | "supervipendtime"
                        | "superendtime"
                ) {
                    *svip_exp = (*svip_exp).max(normalize_expiry_ms(v));
                } else if matches!(
                    ck.as_str(),
                    "vipexpireat"
                        | "vipexpiretime"
                        | "vipexpirytime"
                        | "vipendtime"
                        | "greenvipexpiretime"
                        | "greenvipendtime"
                        | "expiretime"
                        | "endtime"
                ) {
                    *vip_exp = (*vip_exp).max(normalize_expiry_ms(v));
                }
                if v.is_object() || v.is_array() {
                    walk(
                        v,
                        depth + 1,
                        saw_vip,
                        saw_svip,
                        vip_exp,
                        svip_exp,
                        vip_level,
                    );
                }
            }
        } else if let Some(arr) = node.as_array() {
            for item in arr {
                walk(
                    item,
                    depth + 1,
                    saw_vip,
                    saw_svip,
                    vip_exp,
                    svip_exp,
                    vip_level,
                );
            }
        }
    }

    walk(
        payload,
        0,
        &mut saw_vip_signal,
        &mut saw_svip_signal,
        &mut vip_expiry,
        &mut svip_expiry,
        &mut res.vip_level,
    );

    let svip_expired = svip_expiry > 0 && svip_expiry <= now_ms;
    let vip_expired = vip_expiry > 0 && vip_expiry <= now_ms;

    res.is_svip = saw_svip_signal == Some(true) && !svip_expired;
    res.is_vip = res.is_svip || (saw_vip_signal == Some(true) && !vip_expired);
    res.expire_at = svip_expiry.max(vip_expiry);
    res.resolved = saw_vip_signal.is_some() || saw_svip_signal.is_some() || res.expire_at > 0;
    res.vip_type = if res.is_svip {
        2
    } else if res.is_vip {
        1
    } else {
        0
    };
    res.vip_state = if res.is_svip {
        "svip".into()
    } else if res.is_vip {
        "vip".into()
    } else if res.resolved {
        "ordinary".into()
    } else {
        "unknown".into()
    };
    res
}

pub struct QqProvider {
    http: HttpRuntime,
    cookies: CookieStore,
}

impl QqProvider {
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

    pub fn session_user(raw: &str) -> Option<String> {
        let map = parse_cookie_map(raw);
        if !["qm_keyst", "qqmusic_key", "music_key", "wxskey"]
            .iter()
            .any(|k| map.contains_key(*k))
        {
            return None;
        }
        let names =
            if map.contains_key("wxopenid") || map.get("login_type").is_some_and(|s| s == "2") {
                ["wxuin", "uin", "p_uin", "qqmusic_uin"]
            } else {
                ["uin", "qqmusic_uin", "wxuin", "p_uin"]
            };
        names
            .iter()
            .filter_map(|name| map.get(*name))
            .filter_map(|v| v.trim_start_matches('o').parse::<u64>().ok())
            .find(|v| *v != 0)
            .map(|v| v.to_string())
    }
    pub fn extract_uin(&self) -> String {
        Self::session_user(&self.cookie()).unwrap_or_default()
    }
    async fn profile(&self, uid: &str) -> Option<Value> {
        let v: Value = self
            .http
            .client
            .get("https://c.y.qq.com/rsc/fcgi-bin/fcg_get_profile_homepage.fcg")
            .query(&[
                ("cid", "205360838"),
                ("userid", uid),
                ("reqfrom", "1"),
                ("g_tk", "5381"),
                ("loginUin", uid),
                ("hostUin", "0"),
                ("format", "json"),
                ("inCharset", "utf8"),
                ("outCharset", "utf-8"),
                ("notice", "0"),
                ("platform", "yqq.json"),
                ("needNewCode", "0"),
            ])
            .header("Referer", "https://y.qq.com/")
            .header("Cookie", self.cookie())
            .timeout(std::time::Duration::from_secs(7))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .json()
            .await
            .ok()?;
        if v["code"] == 1000 || v["result"] == 301 {
            return None;
        }
        [
            "/data/creator",
            "/data/user",
            "/data/profile",
            "/creator",
            "/data",
        ]
        .into_iter()
        .find_map(|key| v.pointer(key).filter(|v| v.is_object()))
        .cloned()
    }

    pub async fn musicu_post(&self, payload: Value) -> Result<Value, ProviderError> {
        let cookie = self.cookies.get();
        let resp = self
            .http
            .client
            .post("https://u.y.qq.com/cgi-bin/musicu.fcg")
            .header("Referer", "https://y.qq.com/")
            .header("Origin", "https://y.qq.com")
            .header("Cookie", cookie)
            .json(&payload)
            .send()
            .await?;
        Ok(resp.json().await?)
    }

    pub async fn search(&self, query: &str, page: u32, num: u32) -> Result<Value, ProviderError> {
        self.musicu_post(json!({
            "req_1": {
                "method": "DoSearchForQQMusicDesktop",
                "module": "music.search.SearchCgiService",
                "param": {
                    "num_per_page": num,
                    "page_num": page,
                    "query": query,
                    "search_type": 0,
                }
            }
        }))
        .await
    }

    pub async fn login_status(&self) -> Result<Value, ProviderError> {
        let uin = self.extract_uin();
        if uin.is_empty() {
            return Ok(json!({
                "loggedIn": false,
                "provider":"qq","hasCookie": !self.cookie().is_empty()
            }));
        }
        let vip_request = self.musicu_post(json!({
            "vip": {
                "module": "music.usercenter.VipQueryServer_V2",
                "method": "GetUserVipInfo",
                "param": { "uin": uin }
            }
        }));
        let (profile, probe) = tokio::join!(self.profile(&uin), vip_request);
        if self.extract_uin() != uin {
            return Ok(json!({"loggedIn":false,"stale":true}));
        }
        let profile = profile.unwrap_or_default();
        let probe = probe.unwrap_or_default();
        let vip = normalize_qq_vip_payload(&probe, chrono::Utc::now().timestamp_millis());
        Ok(json!({
            "loggedIn": true,
            "provider":"qq","uin":uin,"userId":uin,
            "profileUnavailable":profile.is_null(),
            "nickname":profile.get("nick").or_else(||profile.get("nickname")).or_else(||profile.get("name")),
            "avatar":profile.get("headpic").or_else(||profile.get("avatar")),
            "playbackKeyReady": true,
            "isVip": vip.is_vip,
            "isSvip": vip.is_svip,
            "vipType": vip.vip_type,
            "vipLevel": vip.vip_level,
            "vipState": vip.vip_state,
            "expireAt": vip.expire_at,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expired_qq_vip_is_demoted_to_ordinary() {
        let now = 2_000_000_000_000i64;
        let payload = json!({
            "iVipFlag": 1,
            "vipExpireTime": 1_700_000_000
        });
        let res = normalize_qq_vip_payload(&payload, now);
        assert!(!res.is_vip);
        assert_eq!(res.vip_state, "ordinary");
    }

    #[test]
    fn active_svip_grants_both_svip_and_vip() {
        let now = 1_700_000_000_000i64;
        let payload = json!({
            "iSuperVip": 1,
            "svipExpireTime": 1_900_000_000
        });
        let res = normalize_qq_vip_payload(&payload, now);
        assert!(res.is_svip);
        assert!(res.is_vip);
        assert_eq!(res.vip_state, "svip");
    }
}

#[test]
fn requires_playback_session_and_matches_wechat() {
    assert!(QqProvider::session_user("uin=123").is_none());
    assert_eq!(
        QqProvider::session_user("uin=o00123; music_key=test").as_deref(),
        Some("123")
    );
    assert_eq!(
        QqProvider::session_user("uin=123; wxuin=456; login_type=2; wxskey=test").as_deref(),
        Some("456")
    );
}
