# Mineradio · 个人二创维护版

基于 [XxHuberrr 的 Mineradio 原项目](https://github.com/XxHuberrr/Mineradio-paused) 进行个人修改与维护。**原作作者和主要开发者为 XxHuberrr**，原作设计、版权、社区贡献与致谢均予以保留；本仓库由 [zhe8013-bot](https://github.com/zhe8013-bot) 维护个人二创版本。

原作者已宣布原项目长期停更。本仓库以原作 `2.2.0` 为基础，按个人使用需要进行修复，不承诺固定更新周期。原作者提交历史已保留，GitHub 贡献者统计由真实提交记录生成。

![Mineradio 暗场启动页](./docs/assets/readme/cinema-beat-smoke.png)

Mineradio 是一款 Windows 桌面沉浸式音乐播放器，保留原作的搜索播放、歌词舞台、粒子视觉、3D 歌单架与完整桌面模式。

## 当前版本

### [Rust Alpha.9 预发布版](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.9) 与 [升级助手 2.2.6](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.6)

本仓库的 Electron 2.2.3、2.2.4 安装版可在联网启动后下载 2.2.6，选择“重启并安装”，确认并行安装 Rust Alpha.9。已安装 Rust 的用户请直接用 Rust 更新入口。后续从 **Mineradio Rust Preview** 启动，旧版仍可能提示升级。

首次使用当前 Windows 用户的默认目录启动时，检测到旧版 Mineradio 后会询问是否导入。先从托盘退出旧版，选择“是”即可在本机自动复制。选择“否”将不再询问，选择“取消”下次再问。原版和原文件都会保留。

- 网易云、QQ 音乐、酷狗和汽水的应用登录会话可在本机沿用，过期或失效时需要重新登录。不会读取浏览器的登录数据库，也不会上传旧版数据文件。
- 合并内置歌单、本地曲库和听歌记录，恢复上次播放的曲目、队列和进度。云端歌单需要平台会话有效。
- 导入 Wallpaper Engine 手动目录、选中项目、收藏、隐藏列表及自定义背景和首页视频。原音乐文件和壁纸项目仍需留在原路径。
- 保留视觉存档、歌词、音量、音质、快捷键、输出设备、启动和关闭等偏好。已有新版数据优先，已有媒体库不会被覆盖，两个版本此后分别保存修改。

不迁移 Spotify、旧 OAuth 令牌或只存在于网页登录窗口的会话。自定义用户数据目录不触发自动导入。测试使用模拟账号和本地样本，无法保证第三方平台继续接受原会话。真实 Wallpaper Engine、跨屏、音频设备及管理员内存清理仍需实机验证。

### 2.2.4 · Electron 正式版

**2.2.4 · 汽水扫码放大与真实自动更新**，基于原作 2.2.0 的个人二创维护版。

- 汽水音乐登录二维码在专用登录面板中放大为 `280×280`；已用 Android 17 手机和汽水音乐 21.7.0 真机验证扫码、确认和网页会话建立。
- 汽水音乐与抖音二维码仍可一键切换，两枚二维码共用同一登录会话。
- 从 2.2.3 起，Windows 安装版支持在应用内下载完整更新、显示进度，并在 SHA-512 校验通过后点击“重启并安装”。
- 下载失败会尝试其他已配置线路，仍失败可重试或手动下载；下载期间可继续使用播放器，普通退出不会自动安装。
- 2.2.1 / 2.2.2 需先手动安装一次完整包；2.2.3 及更高版本可在应用内更新。

2.2.2 的壁纸启动与适配优化继续保留。内置引擎是兼容实现，不能保证所有项目与官方效果完全一致；测试方法与限制见 [2.2.2 改进与验收说明](./docs/WALLPAPER_IMPROVEMENTS_2.2.2.md)。

完整变更见 [更新记录](./CHANGELOG.md)。

## 下载与安装

**Windows 10/11 x64** 旧版用户可下载 [2.2.6 升级助手](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v2.2.6/Mineradio-2.2.6-Setup.exe)。直接安装 Rust 预览版可选 [Alpha.9 安装包](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v3.0.0-alpha.9/Mineradio-3.0.0-alpha.9-Setup.exe) 或 [便携 ZIP](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v3.0.0-alpha.9/Mineradio-3.0.0-alpha.9-Windows-x64.zip)。需要 WebView2 Runtime，无需 Node.js。请先备份两个版本的用户数据，详见[导入说明](./docs/RUST_WINDOWS_TRIAL.md)。

**Electron 正式版**

从本仓库的 [Mineradio 2.2.4 发布页](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.4) 下载并运行 `Mineradio-2.2.4-Setup.exe`，适用于 Windows x64。发布页同时提供版本说明、源码、`latest.yml` 和 `SHA256SUMS.txt` 校验文件。

本版本为基于原作的个人二创维护版。原作者网盘与历史安装包不作为本维护版的下载入口。`latest.yml` 是兼容更新检测的版本说明文件，不是安装包。

已安装旧版本的用户可运行完整安装包进行更新。原作者旧版的更新来源不会自动切换到本仓库，首次使用本维护版需手动下载安装包。

> 原项目提示：`v1.0.10` 及更早旧安装包不再建议继续安装或传播。

## 下载或安装提示风险

本安装包未进行代码签名，浏览器或 Windows SmartScreen 可能提示风险。请确认文件来自本仓库发布页，并可使用发布页的 SHA-256 校验文件核对完整性。如果安全软件明确报出木马或高危威胁，请停止安装并在本仓库反馈。

## 核心特性

- 首页包含每日推荐、平台推荐、继续听、听歌画像和我的歌单入口
- 完整桌面模式保留播放器、主页、歌单和桌面交互
- 支持本地 MP4 与 Wallpaper Engine 视觉内容
- 播放后切换到 Emily / 默认播放态视觉，歌词舞台与粒子舞台同步工作
- 基于节奏的电影镜头视觉系统
- 面向长播客和 DJ 曲目的专属视觉模式
- 歌词舞台、自定义歌词、歌词位置与视觉控制
- 自定义专辑封面上传与裁剪
- 右键唤起 3D 歌单架，支持歌单队列浏览
- 网易云音乐账号、搜索、歌单、播客等体验接入
- QQ 音乐搜索、登录态与音源补充接入
- GitHub Releases 更新检测与下载入口
- 首次启动内置「默认测试」视觉用户存档，软件内默认视觉参数与该存档一致

## 开发运行

```bash
npm install
npm start
npm run build:win
```

桌面版入口由 Electron 主进程加载本地服务，Windows NSIS 安装包输出至 `dist/`。发布约定见 [发布说明](./RELEASE.md)。

## 更新机制

本维护版从 `zhe8013-bot/Mineradio-for-me` 的 GitHub Releases 检测新版本。远端版本高于本地版本时，右上角显示更新入口，可点击查看发布说明。

2.2.3 起，Windows 正式安装版点击“下载更新”会在应用内下载完整安装包并校验官方发布的 SHA-512；完成后点击“重启并安装”，保存当前状态、退出播放器、安装并重新启动。不会在用户未点击下载时自动下载，也不会在普通退出时自动安装。版本与校验信息仅从官方 HTTPS 发布地址获取，安装包可通过现有加速线路下载并回退直连；无法连接官方或下载失败时可重试或手动下载，不应用资源补丁。

已实测从 2.2.3 在应用内完成 2.2.4 的检测、下载、SHA-512 校验、安装和重启。2.2.1 / 2.2.2 首次升级到 2.2.4 仍需手动安装；从 2.2.3 起，后续正式版本可在应用内下载和安装。源码开发模式和浏览器访问保留手动下载入口。

本地验证可通过 `MINERADIO_UPDATE_MANIFEST` 指向本地 manifest JSON 或 HTTP 地址模拟线上 Release。

## 支持原作者

如果 Mineradio 陪你多听了一首歌，也欢迎请原作者 XxHuberrr 一杯咖啡。以下支持页与收款渠道均属于原作者。

[查看原作者支持页](./docs/SUPPORT.md)

![Mineradio 原作者支持渠道](./docs/assets/support/mineradio-author-support-poster.png)

## 第三方音乐平台说明

Mineradio 不是网易云音乐、QQ 音乐或腾讯音乐娱乐集团的官方客户端，也不隶属于任何音乐平台。

项目中的第三方平台接入仅用于个人学习、本地客户端体验和用户自有账号的播放辅助。请遵守对应平台的用户协议、版权规则和会员权益规则。项目不会提供绕过付费、绕过会员、破解音质或重新分发音乐内容的能力。

## 用户数据与隐私

登录 Cookie、搜索历史、自定义封面、自定义歌词、节奏分析缓存等数据只应保存在本机用户数据目录或浏览器本地存储中，不应提交到仓库。

更多说明见 [PRIVACY.md](./PRIVACY.md)。

## 致谢

Mineradio 由 [XxHuberrr](https://github.com/XxHuberrr) 主要设计与打造；zhe8013-bot 负责本仓库的个人二创修改与维护。emily 作为早期视觉底层想法与 `emily` 视觉预设改进方向的共创者和灵感来源之一，特此感谢。

同时感谢小天才e宝、应春日、锋将军、軌跡、林中、骊、风痕、花椰菜🥦在早期体验、测试反馈和发布准备中的帮助。

## 版权与授权

Copyright (C) 2026 XxHuberrr.

本项目采用 GPL-3.0 授权。详见 [LICENSE](./LICENSE)。

MR Logo、Mineradio 名称、界面视觉设计与原创视觉表达归作者所有；第三方依赖和第三方服务分别遵循其各自授权与服务条款。
