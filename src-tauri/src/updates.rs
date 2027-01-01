use crate::desktop_core::DesktopCore;
use mineradio_core_types::{UpdateStatus, UpdateStatusSnapshot, verify_sha512_base64};
use mineradio_server::ServerState;
use serde_json::{Value, json};
use std::sync::Arc;
use tauri::{Manager, State, WebviewWindow};

fn publish(
    win: &WebviewWindow,
    core: &DesktopCore,
    status: UpdateStatus,
    version: &str,
    percent: f64,
    error: &str,
) -> Value {
    let snapshot = UpdateStatusSnapshot {
        supported: cfg!(windows),
        status,
        version: version.into(),
        percent,
        error: error.into(),
    };
    *core.update_state.lock().unwrap() = snapshot.clone();
    let mut value = json!(snapshot);
    value["ok"] = json!(status != UpdateStatus::Error);
    let _ = win.eval(format!(
        "window.dispatchEvent(new CustomEvent('mineradio:update-state',{{detail:{value}}}))"
    ));
    value
}
#[tauri::command]
pub fn open_update_page(url: String) -> Result<Value, String> {
    let target = url::Url::parse(url.trim()).map_err(|_| "无效的更新链接")?;
    if url.len() > 2048
        || target.scheme() != "https"
        || target.host().is_none()
        || !target.username().is_empty()
        || target.password().is_some()
    {
        return Err("无效的更新链接".into());
    }
    #[cfg(windows)]
    {
        let explorer =
            std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or("找不到系统目录")?)
                .join("explorer.exe");
        std::process::Command::new(explorer)
            .arg(target.as_str())
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(json!({"ok":true}))
    }
    #[cfg(not(windows))]
    Err("仅支持 Windows".into())
}

#[tauri::command]
pub async fn trial_update(
    win: WebviewWindow,
    core: State<'_, Arc<DesktopCore>>,
    api: State<'_, Arc<ServerState>>,
    install: bool,
) -> Result<Value, String> {
    let _guard = core
        .update_lock
        .try_lock()
        .map_err(|_| "更新操作正在进行")?;
    let previous = core.update_state.lock().unwrap().clone();
    if install && previous.status != UpdateStatus::Ready {
        return Err("请先下载更新".into());
    }
    publish(&win, &core, UpdateStatus::Checking, "", 0., "");
    let result: Result<Value, String> = async {
        let info = api.newer_release().await?.ok_or("当前没有 Rust 版更新")?;
        let dir = api.paths.user_data_dir.join("updates");
        let path = dir.join(format!("Mineradio-{}.exe", info.version));
        if install {
            if previous.version != info.version {
                return Err("更新版本已变化，请重新下载".into());
            }
            #[cfg(windows)]
            if rfd::MessageDialog::new()
                .set_title("Mineradio 更新")
                .set_description(format!("退出并运行已校验的 {} 版安装程序？", info.version))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                != rfd::MessageDialogResult::Yes
            {
                return Ok(publish(
                    &win,
                    &core,
                    UpdateStatus::Ready,
                    &info.version,
                    100.,
                    "",
                ));
            }
            let bytes = tokio::fs::read(&path).await.map_err(|_| "请重新下载")?;
            verify_sha512_base64(&bytes, &info.sha512_base64).map_err(|e| e.to_string())?;
            std::process::Command::new(&path)
                .spawn()
                .map_err(|_| "无法启动安装程序")?;
            win.app_handle().exit(0);
            return Ok(json!({"ok":true}));
        }
        let bytes = api
            .fetch_installer(&info, |pct| {
                publish(
                    &win,
                    &core,
                    UpdateStatus::Downloading,
                    &info.version,
                    pct,
                    "",
                );
            })
            .await?;
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|_| "无法创建更新目录")?;
        let tmp = path.with_extension("part");
        tokio::fs::write(&tmp, bytes)
            .await
            .map_err(|_| "无法保存更新")?;
        tokio::fs::rename(tmp, path)
            .await
            .map_err(|_| "无法写入安装包")?;
        Ok(publish(
            &win,
            &core,
            UpdateStatus::Ready,
            &info.version,
            100.,
            "",
        ))
    }
    .await;
    if let Err(err) = &result {
        publish(&win, &core, UpdateStatus::Error, "", 0., err);
    }
    result
}
