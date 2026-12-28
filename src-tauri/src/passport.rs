use crate::desktop_core::DesktopCore;
use md5::{Digest, Md5};
use mineradio_server::ServerState;
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::sync::oneshot;
const API: &str = "https://api.qishui.com";
type Reply = (u32, oneshot::Sender<Value>);
#[derive(Default)]
pub struct Passport {
    epoch: std::sync::atomic::AtomicU64,
    reply: Mutex<Option<Reply>>,
    flow: tokio::sync::Mutex<Option<Flow>>,
}
struct Flow {
    window: WebviewWindow,
    token: String,
    created: Instant,
    params: Value,
    portrait: String,
}
impl Drop for Flow {
    fn drop(&mut self) {
        let _ = self.window.destroy();
    }
}

#[tauri::command]
pub fn passport_reply(win: WebviewWindow, state: State<'_, Passport>, id: u32, value: Value) {
    if win.label() != "passport" {
        return;
    }
    let mut slot = state.reply.lock().unwrap();
    if slot.as_ref().is_some_and(|(key, _)| *key == id) {
        let _ = slot.take().unwrap().1.send(value);
    }
}

impl Passport {
    async fn call(&self, w: &WebviewWindow, input: Value, seconds: u64) -> Result<Value, String> {
        let id = rand::random::<u32>();
        let (tx, mut rx) = oneshot::channel();
        *self.reply.lock().unwrap() = Some((id, tx));
        let script = format!("window.passportCall({id},{input})");
        w.eval(script).map_err(|_| "汽水安全窗口不可用")?;
        for _ in 0..seconds * 4 {
            match tokio::time::timeout(Duration::from_millis(250), &mut rx).await {
                Ok(Ok(v)) if v["failed"] != true => return Ok(v),
                Ok(_) => return Err("汽水官方组件未就绪或网络请求失败".into()),
                Err(_) if w.get_webview_window("passport").is_none() => {
                    return Err("已关闭安全窗口".into());
                }
                _ => {}
            }
        }
        self.reply.lock().unwrap().take();
        Err("汽水验证已超时".into())
    }
    async fn create(&self, main: &WebviewWindow, core: &DesktopCore) -> Result<Flow, String> {
        let (tx, rx) = oneshot::channel();
        let tx = Mutex::new(Some(tx));
        let window=WebviewWindowBuilder::new(main.app_handle(),"passport",WebviewUrl::App("passport/index.html".into()))
        .visible(false).incognito(true).data_directory(core.paths.user_data_dir.join("Passport"))
        .title("汽水音乐安全验证").inner_size(980.,760.).center()
        .on_navigation(|u|matches!(u.host_str(),Some("tauri.localhost"|"localhost"))&&u.path()=="/passport/index.html")
        .on_document_title_changed(move |_,title|{if title=="Mineradio SDK ready"{if let Some(sender)=tx.lock().unwrap().take(){let _=sender.send(());}}})
        .initialization_script("if(window===window.top)window.addEventListener('load',()=>document.title='Mineradio SDK ready')")
        .build().map_err(|_|"无法创建汽水安全窗口")?;
        let mut flow = Flow {
            window,
            token: String::new(),
            created: Instant::now(),
            params: json!({}),
            portrait: format!("{}.login", rand::random::<u128>()),
        };
        tokio::time::timeout(Duration::from_secs(20), rx)
            .await
            .map_err(|_| "汽水安全页加载超时")?
            .map_err(|_| "汽水安全页已关闭")?;
        flow.window
            .eval(include_str!("passport.js"))
            .map_err(|_| "无法连接官方组件")?;
        let init = self.call(&flow.window, json!({"kind":"init"}), 20).await?;
        let did = rand::random_range(8000000000000000u64..9000000000000000).to_string();
        let iid = rand::random_range(800000000000000u64..900000000000000).to_string();
        flow.params = json!({"aid":"386088","language":"zh","passport_jssdk_version":"2.4.13","passport_jssdk_type":"normal","account_sdk_source":"web","is_from_ttaccountsdk":"1","p_js_v":"2.4.13","p_js_t":"pro","p_zt":"3.3.5","p_ver":"1.0.29","is_new_login":"1","is_from_iesaccountsaas":"1","device_platform":"PC","version_code":"3.5.2","device_id":did,"did":did,"install_id":iid,"iid":iid,"account_sdk_source_info":init["browser"],"msToken":init["token"]});
        Ok(flow)
    }
    async fn request(&self, flow: &Flow, extra: Option<&Value>) -> Result<Value, String> {
        let create = flow.token.is_empty();
        let path = if create {
            "get_qrcode"
        } else {
            "check_qrconnect"
        };
        let mut url = url::Url::parse(&format!("{API}/passport/web/{path}/")).unwrap();
        let trace = format!("{:08x}", rand::random::<u32>());
        for (k, v) in flow.params.as_object().unwrap() {
            if let Some(v) = v.as_str().filter(|s| !s.is_empty()) {
                url.query_pairs_mut().append_pair(k, v);
            }
        }
        url.query_pairs_mut().append_pair("biz_trace_id", &trace);
        let mut headers = json!({"Accept":"application/json","x-tt-passport-verify-portrait":flow.portrait,"x-tt-passport-trace-id":trace});
        let mut body = None;
        let common = [
            ("next", API),
            ("need_logo", "false"),
            ("need_short_url", "false"),
        ];
        if create {
            url.query_pairs_mut().extend_pairs(common);
        } else {
            let mut data = url::form_urlencoded::Serializer::new(String::new());
            data.extend_pairs(common).extend_pairs([
                ("token", flow.token.as_str()),
                ("is_new_login", "1"),
                ("is_frontier", "true"),
            ]);
            if let Some(extra) = extra {
                url.query_pairs_mut().append_pair("isResend", "true");
                for (k, v) in business(extra) {
                    if !matches!(
                        k.as_str(),
                        "token"
                            | "next"
                            | "is_new_login"
                            | "is_frontier"
                            | "need_logo"
                            | "need_short_url"
                    ) {
                        data.append_pair(&k, &v);
                    }
                }
            }
            let text = data.finish();
            headers["Content-Type"] = json!("application/x-www-form-urlencoded");
            headers["x-ss-stub"] = json!(format!("{:X}", Md5::digest(text.as_bytes())));
            body = Some(text);
        }
        self.call(&flow.window,json!({"url":url.as_str(),"method":if create{"GET"}else{"POST"},"headers":headers,"body":body,"timeout":30000}),35).await
    }
}
fn business(v: &Value) -> Vec<(String, String)> {
    let decoded = if let Some(s) = v.as_str() {
        match serde_json::from_str(s) {
            Ok(o) => o,
            Err(_) => {
                return url::form_urlencoded::parse(s.as_bytes())
                    .into_owned()
                    .collect();
            }
        }
    } else {
        v.clone()
    };
    decoded
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, v)| !v.is_null())
        .map(|(k, v)| {
            (
                k.clone(),
                v.as_str()
                    .map(String::from)
                    .unwrap_or_else(|| v.to_string()),
            )
        })
        .collect()
}
fn error_code(v: &Value) -> i64 {
    v["error_code"]
        .as_i64()
        .or_else(|| v["error_code"].as_str()?.parse().ok())
        .unwrap_or(-1)
}

#[tauri::command]
pub async fn passport_begin(
    win: WebviewWindow,
    state: State<'_, Passport>,
    core: State<'_, Arc<DesktopCore>>,
    api: State<'_, Arc<ServerState>>,
    token: Option<String>,
) -> Result<Value, String> {
    if !core.easter_egg_status().unlocked {
        return Err("LOGIN_EASTER_EGG_LOCKED".into());
    }
    let epoch = state.epoch.load(std::sync::atomic::Ordering::Acquire);
    let mut slot = state.flow.try_lock().map_err(|_| "汽水验证正在进行")?;
    let Some(token) = token else {
        drop(slot.take());
        let mut flow = state.create(&win, &core).await?;
        let v = state.request(&flow, None).await?;
        let d = &v["data"];
        if error_code(d) != 0 {
            return Err("汽水二维码请求未通过".into());
        }
        flow.token = d["token"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 512)
            .ok_or("二维码缺少标识")?
            .into();
        let image = d["qrcode"]
            .as_str()
            .filter(|s| s.starts_with("data:image/"))
            .ok_or("二维码无效")?;
        let second = mineradio_providers::douyin_scan_url(
            d["qrcode_index_url"].as_str().unwrap_or_default(),
            "Windows-PC",
        )
        .and_then(|u| mineradio_providers::render_qr_svg_data_url(&u, 360))
        .ok();
        let response = json!({"provider":"qishui","qrcode":image,"douyinQrcode":second,"token":flow.token,"expireTime":d["expire_time"]});
        if epoch != state.epoch.load(std::sync::atomic::Ordering::Acquire) {
            return Err("登录已取消".into());
        }
        *slot = Some(flow);
        return Ok(response);
    };
    let expired = json!({"provider":"qishui","loggedIn":false,"status":"expired","errorCode":2});
    let Some(flow) = slot.as_ref().filter(|f| f.token == token) else {
        return Ok(expired);
    };
    if flow.created.elapsed() > Duration::from_secs(180) {
        slot.take();
        return Ok(expired);
    }
    let mut v = state.request(flow, None).await?;
    if error_code(&v["data"]) == 2046 {
        let mut decision = v.clone();
        if let Some(obj) = decision.as_object_mut() {
            obj.remove("data");
            if let Some(d) = v["data"].as_object() {
                obj.extend(d.clone());
            }
        }
        if decision["verify_portrait_id"].is_null() {
            decision["verify_portrait_id"] = json!(flow.portrait);
        }
        let _ = flow.window.show();
        let _ = flow.window.set_focus();
        let verified=state.call(&flow.window,json!({"kind":"verify","decision":decision,"general":{"did":flow.params["did"],"iid":flow.params["iid"],"device_id":flow.params["did"],"install_id":flow.params["iid"],"device_platform":"PC","version_code":"3.5.2"}}),180).await;
        let _ = flow.window.hide();
        if !verified.is_ok_and(|v| v["verified"] == true) {
            slot.take();
            return Ok(json!({"status":"mfa_cancelled","loggedIn":false}));
        }
        v = state.request(flow, Some(&decision["biz_params"])).await?;
    }
    let d = &v["data"];
    let code = error_code(d);
    if code == 2 || code == 2046 {
        slot.take();
        return Ok(expired);
    }
    if code != 0
        || !(d["status"] == 3
            || d["status"] == "3"
            || d["status"] == "confirmed"
            || d["session_cookie"].is_string())
    {
        return Ok(
            json!({"provider":"qishui","loggedIn":false,"status":d["status"],"errorCode":code,"retryAfterMs":if code==7{60000}else{4500}}),
        );
    }
    let mut fields = mineradio_providers::common::parse_cookie_map(
        d["session_cookie"].as_str().unwrap_or_default(),
    );
    for c in flow
        .window
        .cookies_for_url(API.parse().unwrap())
        .unwrap_or_default()
    {
        fields
            .entry(c.name().to_string())
            .or_insert_with(|| c.value().to_string());
    }
    let cookie =
        mineradio_providers::qishui::session_fields(&fields).ok_or("汽水未返回有效登录会话")?;
    let profile = match api.qishui.verify_session(&cookie).await {
        Ok(v) => v,
        Err(mineradio_providers::ProviderError::Unauthorized) => {
            slot.take();
            return Ok(json!({"loggedIn":false,"reauthRequired":true,"status":"reauth_required"}));
        }
        Err(_) => return Ok(json!({"loggedIn":false,"status":"verifying"})),
    };
    if epoch != state.epoch.load(std::sync::atomic::Ordering::Acquire)
        || !core.easter_egg_status().unlocked
        || win.get_webview_window("passport").is_none()
    {
        return Err("登录已取消".into());
    }
    api.qishui
        .set_cookie(&cookie)
        .map_err(|_| "无法保存汽水登录")?;
    slot.take();
    Ok(profile)
}

#[tauri::command]
pub async fn passport_cancel(win: WebviewWindow, state: State<'_, Passport>) -> Result<(), String> {
    state
        .epoch
        .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    state.reply.lock().unwrap().take();
    if let Some(host) = win.get_webview_window("passport") {
        let _ = host.destroy();
    }
    let mut slot = state.flow.lock().await;
    slot.take();
    Ok(())
}
