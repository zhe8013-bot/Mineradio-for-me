pub mod common;
pub mod kugou;
pub mod netease;
pub mod qishui;
pub mod qq;

pub use common::{CookieStore, HttpRuntime, ProviderError, render_qr_svg_data_url};
pub use kugou::KugouProvider;
pub use netease::NeteaseProvider;
pub use qishui::{QishuiEntitlement, QishuiProvider, douyin_scan_url, evaluate_qishui_tier_rights};
pub use qq::{QqProvider, QqVipResolution, normalize_qq_vip_payload};
