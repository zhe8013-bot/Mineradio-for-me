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

    pub fn parse_auth(raw: &str) -> (String, String) {
        let mut map = parse_cookie_map(raw);
        if let Some(encoded) = ["KuGoo", "kugou", "Kugou"].iter().find_map(|k| map.get(*k)) {
            let expanded = if encoded.contains('=') {
                encoded.clone()
            } else {
                url::form_urlencoded::parse(format!("v={}", encoded.replace('+', "%2B")).as_bytes())
                    .next()
                    .map(|(_, v)| v.into_owned())
                    .unwrap_or_default()
            };
            for item in expanded.split('&') {
                if let Some((key, val)) = item.split_once('=') {
                    map.entry(key.to_string())
                        .or_insert_with(|| val.to_string());
                }
            }
        }
        let field = |names: &[&str]| {
            names
                .iter()
                .find_map(|k| map.get(*k))
                .cloned()
                .unwrap_or_default()
        };
        let uid = field(&["userid", "UserId", "KugooID", "kugouID", "uid"]);
        let token = field(&["token", "Token", "t", "T"]);
        if uid.parse::<u64>().unwrap_or(0) == 0
            || token.is_empty()
            || token.len() > 4096
            || token.chars().any(char::is_control)
        {
            return Default::default();
        }
        (uid, token)
    }
    pub fn extract_auth(&self) -> (String, String) {
        Self::parse_auth(&self.cookie())
    }

    pub fn gateway_params(
        &self,
        radio: bool,
        body: &str,
    ) -> std::collections::BTreeMap<String, String> {
        use md5::{Digest, Md5};
        let (uid, token) = self.extract_auth();
        let cookies = parse_cookie_map(&self.cookie());
        let mid = cookies
            .get("kg_mid")
            .or_else(|| cookies.get("KG_MID"))
            .cloned()
            .unwrap_or_else(|| format!("{:x}", Md5::digest(format!("mineradio-kugou:{uid}"))));
        let dfid = cookies
            .get("kg_dfid")
            .or_else(|| cookies.get("KG_DFID"))
            .cloned()
            .unwrap_or_else(|| "-".into());
        let now = chrono::Utc::now().timestamp_millis();
        let mut params = std::collections::BTreeMap::<String, String>::from([
            ("mid".into(), mid),
            ("dfid".into(), dfid),
            ("userid".into(), uid),
            ("token".into(), token),
            (
                "clienttime".into(),
                (if radio { now / 1000 } else { now }).to_string(),
            ),
            ("appid".into(), if radio { "1005" } else { "1014" }.into()),
            (
                "clientver".into(),
                if radio { "20489" } else { "20000" }.into(),
            ),
            (
                "uuid".into(),
                if radio { "-".into() } else { now.to_string() },
            ),
        ]);
        if !radio {
            params.insert("srcappid".into(), "2919".into());
            params.insert("plat".into(), "1".into());
        }
        // Preserve the provider's existing request format. Hash the exact bytes sent.
        let salt = if radio {
            "OIlwieks28dk2k092lksi2UIkp"
        } else {
            "NVPh5oo715z5DIWAeQlhMDsWXXQV4hwt"
        };
        let fields = params
            .iter()
            .map(|(key, v)| format!("{key}={v}"))
            .collect::<String>();
        params.insert(
            "signature".into(),
            format!("{:x}", Md5::digest(format!("{salt}{fields}{body}{salt}"))),
        );
        params
    }
    pub fn login_status(&self) -> Value {
        let (userid, token) = self.extract_auth();
        let logged_in = !userid.is_empty() && !token.is_empty();
        if !logged_in {
            return json!({
                "provider":"kugou", "loggedIn":false, "userId":"", "nickname":"酷狗音乐",
                "avatar":"", "hasCookie":!self.cookie().is_empty(), "hasToken":false,
                "playbackReady":false, "playbackKeyReady":false, "vipType":0, "svipType":0,
                "vipLevel":"none","isVip":false,"isSvip":false,"vipLabel":"无VIP",
                "hasMusicPackage":false,"musicPackageType":0,"musicPackageExpiresAt":0,
                "membershipTier":"none","membershipKnown":false,"membershipVerified":false,
                "membershipStale":false,"vipSyncState":"unknown","membershipSource":"none","expiresAt":0,
                "membershipRights":{"level":"none","membershipTier":"none","hasMusicPackage":false,
                    "membershipKnown":false,"verified":false,"stale":false,"expiresAt":0,
                    "musicPackageExpiresAt":0,"syncState":"unknown","canPlayVipTracks":false,
                    "canPlaySvipTracks":false,"canPlayMusicPackageTracks":false,"maxQuality":"standard"}
            });
        }
        json!({
            "loggedIn": logged_in,"playbackReady":logged_in,"hasCookie":true,
            "provider":"kugou","userId":userid,"userid": userid,
            "hasToken": !token.is_empty(),
            "playbackKeyReady": logged_in,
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

#[test]
fn compound_session_needs_both_fields() {
    assert_eq!(
        KugouProvider::parse_auth("KuGoo=KugooID%3D42%26t%3Dabc%2Bxy"),
        ("42".into(), "abc+xy".into())
    );
    assert_eq!(
        KugouProvider::parse_auth("userid=0; token=x"),
        Default::default()
    );
    assert_eq!(KugouProvider::parse_auth("userid=42"), Default::default());
}

impl KugouProvider {
    pub async fn account_status(&self) -> Value {
        let mut status = self.login_status();
        if status["loggedIn"] != true {
            return status;
        }
        let cookie = self.cookie();
        let probe = async {
            let v: Value = self
                .http
                .client
                .get("https://vip.kugou.com/recharge/roleinfo")
                .query(&[("n", chrono::Utc::now().timestamp_millis())])
                .header("Cookie", &cookie)
                .header("Referer", "https://vip.kugou.com/")
                .header("X-Requested-With", "XMLHttpRequest")
                .timeout(std::time::Duration::from_millis(3000))
                .send()
                .await
                .ok()?
                .error_for_status()
                .ok()?
                .json()
                .await
                .ok()?;
            role(&v, status["userId"].as_str()?)
        }
        .await;
        if self.cookie() != cookie {
            return json!({"loggedIn":false,"stale":true});
        }
        let svip = matches!(probe, Some(6 | 11 | 13));
        status["isSvip"] = svip.into();
        status["isVip"] = (svip || matches!(probe, Some(1 | 2))).into();
        status["membershipKnown"] = probe.is_some().into();
        status["vipLevel"] = json!(if svip {
            "svip"
        } else if status["isVip"] == true {
            "vip"
        } else if probe.is_some() {
            "none"
        } else {
            "unknown"
        });
        status
    }
}
fn role(v: &Value, uid: &str) -> Option<u64> {
    let data = v.get("data").or_else(|| v.get("result")).unwrap_or(v);
    for obj in [v, data] {
        if obj["status"] == 0 || obj["status"] == "0" || obj["success"] == false {
            return None;
        }
        for name in ["errno", "error_code", "errorCode", "errcode", "err_code"] {
            if obj.get(name).is_some_and(|n| n != 0 && n != "0") {
                return None;
            }
        }
        for k in ["userid", "userId", "uid"] {
            if let Some(n) = obj.get(k) {
                if n != uid && n.to_string() != uid {
                    return None;
                }
            }
        }
    }
    ["role", "user_type", "userType", "user_y_type", "y_type"]
        .iter()
        .find_map(|k| {
            data[*k]
                .as_u64()
                .or_else(|| data[*k].as_str()?.parse().ok())
        })
}
#[test]
fn reject_other_account_membership() {
    let payload = json!({"data":{"uid":42,"role":6}});
    assert_eq!(role(&payload, "42"), Some(6));
    assert_eq!(role(&payload, "24"), None);
    assert_eq!(role(&json!({"status":0,"role":1}), "42"), None);
}
