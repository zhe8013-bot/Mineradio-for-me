- 2.2.8 升级助手可选装 Rust Alpha.11 预发布版，修复音效、背景、全局快捷键和后台运行设置，并改进缓存目录切换。
- 首次启动点“是”，即可在本机复制登录会话、歌单、播放记录、壁纸和偏好。
- 原版和原数据保留，新版已有设置优先。失效会话仍需重新登录。
- 后续请使用 Mineradio Rust Preview 快捷方式。旧版可能继续提示升级。

## Windows 10/11 x64

本仓库的 2.2.3 和 2.2.4 安装版联网启动后可下载本助手。点“重启并安装”退出旧版，确认安装 Rust 预览版，然后按提示导入。取消安装不改变旧版。已有 Rust 版请直接从其更新入口升级，助手遇到现有安装会跳过。新安装完成后可从原快捷方式返回旧版。

[下载升级助手](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v2.2.8/Mineradio-2.2.8-Setup.exe) · [SHA-256](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v2.2.8/SHA256SUMS.txt) · [Alpha.11 发布说明](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.11) · [原播放器 2.2.4](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.4)

[Windows 窗口测试](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/53132916856) 覆盖最小化、托盘恢复、快捷键注册和解绑、后台内存释放、歌词与网络缓存写入。未实测真实 Wallpaper Engine 场景。

## 导入范围

仅处理当前 Windows 用户下的 Mineradio 应用数据。确认前请退出旧版。选择“否”可跳过且不再询问，选择“取消”可留到下次启动。不会上传账号文件。已有新版账号和设置优先，两个版本独立保存数据，退出登录和卸载需分别处理。

支持网易云、QQ 音乐、酷狗和汽水在应用内保存的有效会话。仅存在于网页登录窗口中的会话、Spotify 和旧 OAuth 令牌不迁移。云端歌单由平台登录后重新获取。本地音乐和 Wallpaper Engine 项目保留在原路径，请勿删除。已有新版自定义媒体库不覆盖。设备和外部平台相关功能以实际可用情况为准。

预览版需要 WebView2，程序未签名，请核对校验值。由 zhe8013-bot 基于 XxHuberrr 原作维护。
