use crate::ServerState;
use mineradio_core_types::{UpdateCheckInfo, UpdateConfig, parse_latest_yml, verify_sha512_base64};
use semver::Version;
use std::time::Duration;

const MAX_SIZE: u64 = 256 * 1024 * 1024;
pub const RELEASES: &str = "https://github.com/zhe8013-bot/Mineradio-for-me/releases";

fn newer_release(raw: &str, current: &str) -> Result<Option<UpdateCheckInfo>, String> {
    let item = parse_latest_yml(raw, &UpdateConfig::default()).map_err(|e| e.to_string())?;
    let next = Version::parse(&item.version).map_err(|_| "版本号无效")?;
    let now = Version::parse(current).map_err(|_| "本地版本号无效")?;
    if !next.cmp_precedence(&now).is_gt() {
        return Ok(None);
    }
    let url = &item.installer_url;
    if !url.as_str().starts_with(&format!("{RELEASES}/download/"))
        && !url
            .as_str()
            .starts_with(&format!("{RELEASES}/latest/download/"))
    {
        return Err("更新来源不可信".into());
    }
    if url.query().is_some()
        || url.fragment().is_some()
        || !url.path().ends_with(".exe")
        || item.size > MAX_SIZE
    {
        return Err("更新文件无效".into());
    }
    Ok(Some(item))
}

impl ServerState {
    pub async fn newer_release(&self) -> Result<Option<UpdateCheckInfo>, String> {
        if self.update_config.disabled {
            return Ok(None);
        }
        // Separate release channel so that an Electron installer can never
        // silently replace the Rust trial through the stable latest.yml feed.
        let mut response = self
            .http
            .client
            .get(format!("{RELEASES}/latest/download/latest-rust.yml"))
            .timeout(Duration::from_secs(8))
            .send()
            .await
            .map_err(|_| "更新源暂不可用")?;
        if response.status() == 404 {
            return Ok(None);
        }
        if !response.status().is_success() || response.url().scheme() != "https" {
            return Err("更新检查失败".into());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| "更新信息不完整")? {
            if bytes.len() + chunk.len() > 65536 {
                return Err("清单过大".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        newer_release(
            std::str::from_utf8(&bytes).map_err(|_| "清单编码无效")?,
            &self.version,
        )
    }
    pub async fn fetch_installer(
        &self,
        info: &UpdateCheckInfo,
        progress: impl Fn(f64),
    ) -> Result<Vec<u8>, String> {
        let mut response = self
            .http
            .client
            .get(info.installer_url.clone())
            .timeout(Duration::from_secs(180))
            .send()
            .await
            .map_err(|_| "更新下载失败")?;
        if !response.status().is_success() || response.url().scheme() != "https" {
            return Err("下载地址无效".into());
        }
        let mut bytes = Vec::new();
        let mut last = 0;
        while let Some(chunk) = response.chunk().await.map_err(|_| "下载中断")? {
            if (bytes.len() + chunk.len()) as u64 > MAX_SIZE {
                return Err("更新包过大".into());
            }
            bytes.extend_from_slice(&chunk);
            if info.size > 0 {
                let percent = (bytes.len() as u64 * 100 / info.size).min(99);
                if percent > last {
                    progress(percent as f64);
                    last = percent;
                }
            }
        }
        if !bytes.starts_with(b"MZ") || (info.size > 0 && bytes.len() as u64 != info.size) {
            return Err("安装包格式或大小错误".into());
        }
        verify_sha512_base64(&bytes, &info.sha512_base64).map_err(|e| e.to_string())?;
        Ok(bytes)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_foreign_or_older_installers() {
        let manifest = |version: &str, url: &str| {
            format!(
                "version: {version}\npath: {url}\nsha512: {}==\n",
                "A".repeat(86)
            )
        };
        assert!(
            newer_release(&manifest("3.1.0", "https://example.org/setup.exe"), "3.0.0").is_err()
        );
        assert!(
            newer_release(&manifest("2.2.4", "setup.exe"), "3.0.0-alpha.2")
                .unwrap()
                .is_none()
        );
        assert!(
            newer_release(&manifest("3.0.0", "setup.exe"), "3.0.0-alpha.2")
                .unwrap()
                .is_some()
        );
    }
}
