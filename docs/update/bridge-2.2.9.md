- 2.2.9 升级助手可并行安装 Rust Alpha.12 预发布版。本次更新处理桌面歌词白底问题，恢复“音域地形”和“音域回响 · WE”的设置项。
- 已安装 Rust 版的用户请从 Mineradio Rust Preview 检查更新。助手检测到现有 Rust 安装时会跳过安装。

## Windows 10/11 x64

Electron 2.2.3 和 2.2.4 用户可在旧版中下载助手，选择“重启并安装”，再确认安装 Rust 版。取消会保留旧版。安装后请用 Mineradio Rust Preview 快捷方式启动，原快捷方式仍可打开旧版。

[下载升级助手](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v2.2.9/Mineradio-2.2.9-Setup.exe) · [SHA-256](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v2.2.9/SHA256SUMS.txt) · [Alpha.12 发布说明](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.12) · [原播放器 2.2.4](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.4)

## 首次导入

请先退出旧版。首次启动 Rust 版时选择“是”，可在本机复制当前 Windows 用户的歌单、播放记录、壁纸、偏好以及网易云、QQ 音乐、酷狗和汽水的有效应用会话。选择“取消”会在下次启动时再询问，选择“否”则跳过导入。旧版数据会保留，Rust 版已有设置优先。两版的登录状态和数据分别管理。

失效会话需要重新登录。仅存于网页登录窗口的会话、Spotify 和旧 OAuth 令牌不会导入。云端歌单需登录后重新获取。本地音乐和 Wallpaper Engine 项目继续使用原路径。

预览版需要 WebView2。安装包未签名，请核对校验值。由 zhe8013-bot 基于 XxHuberrr 原作维护。
