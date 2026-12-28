- 2.2.5 是升级助手，可选安装 Rust Alpha.8 预发布版。
- 确认后并行安装，保留旧版、快捷方式和数据。账号与设置不自动迁移。
- 选择“否”可取消。安装后请从 Mineradio Rust Preview 启动。
- 继续使用旧版时仍可能看到此更新提示，可忽略。

## Windows x64

本次更新面向本仓库的 Electron 2.2.3 和 2.2.4 安装版。联网启动后，点击更新入口下载，再点“重启并安装”。旧播放器会退出，助手将询问是否安装预发布版。取消后可从原快捷方式重新打开旧播放器。该助手无需 Node.js，不在旧安装目录中写入文件。检测到已有 Rust 安装时会跳过，避免覆盖。

[下载升级助手](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v2.2.5/Mineradio-2.2.5-Setup.exe) · [校验值](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v2.2.5/SHA256SUMS.txt) · [原版 2.2.4 安装包](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.4)

播放器版本仍为 [3.0.0-alpha.8 预发布版](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.8)，需要 WebView2 Runtime。首次启动使用独立的 `%APPDATA%\Mineradio-Rust-Trial` 目录。后续更新走 Rust 通道。卸载预览版不影响原版。程序未签名，请核对校验值。

真实 Wallpaper Engine、多屏、扫码登录和系统内存清理仍有待实机验证。详见[功能对照](https://github.com/zhe8013-bot/Mineradio-for-me/blob/v3.0.0-alpha.8/docs/RUST_PARITY.md)。本仓库由 zhe8013-bot 基于 XxHuberrr 原作维护。
