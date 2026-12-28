use crate::desktop_core::DesktopCore;
use mineradio_server::ServerState;
use serde_json::{Value, json};
use std::sync::Arc;
use tauri::{Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

// Each sign-in starts a new in-private provider window. It has no application IPC
// capability and shares neither the main window's profile nor an external browser.
#[tauri::command]
pub async fn provider_login(
    win: WebviewWindow,
    core: State<'_, Arc<DesktopCore>>,
    api: State<'_, Arc<ServerState>>,
    provider: String,
) -> Result<Value, String> {
    if !core.easter_egg_status().unlocked {
        return Err("LOGIN_EASTER_EGG_LOCKED".into());
    }
    let (name, url, domains, keys): (&str, &str, &[&str], &[&str]) = match provider.as_str() {
        "netease" => (
            "网易云音乐",
            "https://music.163.com/#/login",
            &["163.com", "music.126.net"],
            &["MUSIC_U", "__csrf", "MUSIC_A"],
        ),
        "qq" => (
            "QQ 音乐",
            "https://y.qq.com/n/ryqq/profile",
            &["qq.com", "weixin.qq.com"],
            &[
                "uin",
                "qqmusic_uin",
                "p_uin",
                "wxuin",
                "login_type",
                "wxopenid",
                "qqmusic_key",
                "qm_keyst",
                "music_key",
                "wxskey",
            ],
        ),
        "kugou" => (
            "酷狗音乐",
            "https://www.kugou.com/",
            &["kugou.com", "qq.com"],
            &[
                "userid", "UserId", "KugooID", "kugouID", "token", "Token", "t", "T", "kg_mid",
                "kg_dfid", "KG_MID", "KG_DFID", "KuGoo", "kugou", "Kugou",
            ],
        ),
        _ => return Err("UNKNOWN_PROVIDER".into()),
    };
    #[cfg(windows)]
    if rfd::MessageDialog::new().set_parent(&win).set_title("Mineradio 测试版 · 账号登录")
        .set_description(format!("前往{name}官方页面登录？确认登录后，测试版将在本机数据目录保存该平台的登录会话，用于访问你的歌单和播放服务。关闭登录窗口可取消。"))
        .set_buttons(rfd::MessageButtons::YesNo).show()!=rfd::MessageDialogResult::Yes{
        return Ok(json!({"ok":false,"message":"已取消登录"}))
    }
    let origin: tauri::Url = url.parse().map_err(|_| "INVALID_ORIGIN")?;
    let label = format!("login-{provider}");
    let window = WebviewWindowBuilder::new(
        win.app_handle(),
        &label,
        WebviewUrl::External(origin.clone()),
    )
    .incognito(true)
    .data_directory(core.paths.user_data_dir.join(&label))
    .title(format!("登录{name}"))
    .inner_size(980., 740.)
    .center()
    .focused(true)
    .on_page_load(move |webview, payload| {
        // Only surface the site's login launcher on the original landing page.
        // Leave credential forms, provider selection and confirmation to the user.
        if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished)
            && payload.url().as_str().split('#').next() == url.split('#').next()
        {
            let _ = webview.eval(include_str!("login-launcher.js"));
        }
    })
    .on_navigation(move |u| {
        u.scheme() == "https"
            && u.host_str().is_some_and(|h| {
                domains
                    .iter()
                    .any(|d| h == *d || h.ends_with(&format!(".{d}")))
            })
    })
    .build()
    .map_err(|e| e.to_string())?;
    let result = async {
        for _ in 0..180 {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            if win.get_webview_window(&label).is_none() {
                return Err("登录已取消".into());
            }
            if !core.easter_egg_status().unlocked {
                return Err("登录已锁定".into());
            }
            let cookies = window
                .cookies_for_url(origin.clone())
                .map_err(|_| "官方窗口会话不可用")?;
            let fields: Vec<_> = cookies
                .iter()
                .filter(|c| keys.contains(&c.name()) && !c.value().is_empty())
                .collect();
            let has = |key: &str| fields.iter().any(|c| c.name() == key);
            let session = fields
                .iter()
                .map(|c| format!("{}={}", c.name(), c.value()))
                .collect::<Vec<_>>()
                .join("; ");
            let ready = match provider.as_str() {
                "qq" => mineradio_providers::QqProvider::session_user(&session).is_some(),
                "netease" => has("MUSIC_U"),
                "kugou" => !mineradio_providers::KugouProvider::parse_auth(&session)
                    .0
                    .is_empty(),
                _ => false,
            };
            if !ready {
                continue;
            }
            match provider.as_str() {
                "netease" => api.netease.set_cookie(&session),
                "qq" => api.qq.set_cookie(&session),
                "kugou" => api.kugou.set_cookie(&session),
                _ => return Err("UNKNOWN_PROVIDER".into()),
            }
            .map_err(|_| "无法保存登录会话")?;
            return Ok(json!({"ok":true,"nativeSession":true}));
        }
        Err("官方页面登录超时".into())
    }
    .await;
    let _ = window.destroy();
    result
}
