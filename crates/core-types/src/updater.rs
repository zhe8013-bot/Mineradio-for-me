use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use thiserror::Error;
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateConfig {
    pub provider: String,
    pub owner: String,
    pub repo: String,
    #[serde(default)]
    pub preview: bool,
    #[serde(default = "default_true")]
    pub prefer_mirrors: bool,
    #[serde(default)]
    pub mirrors: Vec<String>,
    #[serde(default)]
    pub disabled: bool,
}

fn default_true() -> bool {
    true
}

impl Default for UpdateConfig {
    fn default() -> Self {
        Self {
            provider: "github".into(),
            owner: "zhe8013-bot".into(),
            repo: "Mineradio-for-me".into(),
            preview: false,
            prefer_mirrors: true,
            mirrors: vec![
                "https://gh.llkk.cc/".into(),
                "https://ghfast.top/".into(),
                "https://gh-proxy.com/".into(),
            ],
            disabled: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateStatus {
    Idle,
    Checking,
    Downloading,
    Ready,
    Installing,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatusSnapshot {
    pub supported: bool,
    pub status: UpdateStatus,
    pub percent: f64,
    pub version: String,
    pub error: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LatestYmlFile {
    pub url: String,
    pub sha512: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LatestYml {
    pub version: String,
    #[serde(default)]
    pub files: Vec<LatestYmlFile>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub sha512: Option<String>,
}

#[derive(Debug, Clone)]
pub struct UpdateCheckInfo {
    pub version: String,
    pub installer_url: Url,
    pub sha512_base64: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirrorCandidate {
    pub url: Url,
    pub is_mirror: bool,
}

#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("更新安装包必须来自本维护仓库")]
    UntrustedOrigin,
    #[error("官方发布缺少有效 SHA-512 校验信息")]
    InvalidSha512,
    #[error("latest.yml 解析失败: {0}")]
    ManifestParse(String),
    #[error("SHA-512 checksum mismatch")]
    ChecksumMismatch,
}

pub fn is_valid_sha512_base64(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 88
        && value.ends_with("==")
        && bytes[..86]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'+' || *b == b'/')
}

pub fn parse_latest_yml(yaml: &str, config: &UpdateConfig) -> Result<UpdateCheckInfo, UpdateError> {
    let parsed: LatestYml =
        serde_yaml::from_str(yaml).map_err(|e| UpdateError::ManifestParse(e.to_string()))?;
    let feed = Url::parse(&format!(
        "https://github.com/{}/{}/releases/latest/download/",
        config.owner, config.repo
    ))
    .map_err(|e| UpdateError::ManifestParse(e.to_string()))?;

    let file = parsed
        .files
        .into_iter()
        .find(|f| f.url.to_ascii_lowercase().ends_with(".exe"))
        .or_else(|| {
            Some(LatestYmlFile {
                url: parsed.path?,
                sha512: parsed.sha512?,
                size: 0,
            })
        })
        .ok_or_else(|| UpdateError::ManifestParse("missing .exe entry".into()))?;

    if !is_valid_sha512_base64(&file.sha512) {
        return Err(UpdateError::InvalidSha512);
    }

    let installer_url = feed
        .join(&file.url)
        .map_err(|e| UpdateError::ManifestParse(e.to_string()))?;

    Ok(UpdateCheckInfo {
        version: parsed.version.trim().to_string(),
        installer_url,
        sha512_base64: file.sha512,
        size: file.size,
    })
}

pub fn build_download_candidates(
    source: &Url,
    config: &UpdateConfig,
) -> Result<Vec<MirrorCandidate>, UpdateError> {
    let release_prefix = format!("/{}/{}/releases/", config.owner, config.repo);
    if source.scheme() != "https"
        || source.host_str() != Some("github.com")
        || !source.path().starts_with(&release_prefix)
    {
        return Err(UpdateError::UntrustedOrigin);
    }

    let mut mirrored = Vec::new();
    for raw in &config.mirrors {
        if let Ok(m) = Url::parse(raw)
            && m.scheme() == "https"
            && m.username().is_empty()
            && m.password().is_none()
            && m.query().is_none()
            && m.fragment().is_none()
        {
            let prefix = if raw.ends_with('/') {
                raw.clone()
            } else {
                format!("{raw}/")
            };
            if let Ok(candidate) = Url::parse(&format!("{prefix}{source}")) {
                mirrored.push(MirrorCandidate {
                    url: candidate,
                    is_mirror: true,
                });
            }
        }
    }

    let direct = MirrorCandidate {
        url: source.clone(),
        is_mirror: false,
    };

    if config.prefer_mirrors {
        mirrored.push(direct);
        Ok(mirrored)
    } else {
        let mut out = vec![direct];
        out.extend(mirrored);
        Ok(out)
    }
}

pub fn verify_sha512_base64(bytes: &[u8], expected_base64: &str) -> Result<(), UpdateError> {
    if !is_valid_sha512_base64(expected_base64) {
        return Err(UpdateError::InvalidSha512);
    }
    let digest = Sha512::digest(bytes);
    let actual = base64::engine::general_purpose::STANDARD.encode(digest);
    if actual == expected_base64 {
        Ok(())
    } else {
        Err(UpdateError::ChecksumMismatch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_origin_and_verifies_sha512() {
        let cfg = UpdateConfig::default();
        let data = vec![42u8; 4096];
        let sha512 = base64::engine::general_purpose::STANDARD.encode(Sha512::digest(&data));
        let yml = format!(
            "version: 3.0.0\nfiles:\n  - url: Mineradio-3.0.0-Setup.exe\n    sha512: {sha512}\n    size: 4096\n"
        );
        let info = parse_latest_yml(&yml, &cfg).unwrap();
        assert_eq!(info.version, "3.0.0");
        assert!(verify_sha512_base64(&data, &info.sha512_base64).is_ok());
        assert!(verify_sha512_base64(&[1, 2, 3], &info.sha512_base64).is_err());

        let cands = build_download_candidates(&info.installer_url, &cfg).unwrap();
        assert_eq!(cands.len(), 4);
        assert!(cands[0].is_mirror);
        assert!(!cands[3].is_mirror);

        let evil = Url::parse("https://evil.example/a.exe").unwrap();
        assert!(matches!(
            build_download_candidates(&evil, &cfg),
            Err(UpdateError::UntrustedOrigin)
        ));
    }
}
