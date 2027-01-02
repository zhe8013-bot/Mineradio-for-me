# Mineradio · Windows 沉浸式音乐播放器

**Rust Alpha.11 已发布，Windows x64 安装包 6.66 MB。** 修复音效、壁纸、快捷键和后台运行设置，改进缓存目录切换及天气电台离线提示。[下载 Alpha.11](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.11) · [更新说明](./RELEASE.md)

Mineradio 把本地曲库和网易云音乐、QQ 音乐、酷狗音乐、汽水音乐放在同一个播放器里。工作时，可以把主窗口收进托盘，只留下桌面歌词。想专心听一张专辑时，切到全屏，用封面、视频或 Wallpaper Engine 壁纸做背景，看歌词逐字高亮、粒子随节拍起伏。

[重构亮点](#rust-重构带来了什么) · [选择版本与下载](#选择版本与下载) · [从旧版迁移](#从旧版迁移) · [更新记录](./CHANGELOG.md) · [隐私说明](./PRIVACY.md)

![Mineradio 暗场启动页](./docs/assets/readme/cinema-beat-smoke.png)

**原作与维护**　[XxHuberrr](https://github.com/XxHuberrr) 是 Mineradio 的原作者和主要开发者。[原项目](https://github.com/XxHuberrr/Mineradio-paused) 宣布长期停更后，[zhe8013-bot](https://github.com/zhe8013-bot) 基于原作 `2.2.0` 继续个人维护，保留原作设计、提交历史、版权与社区致谢。更新按个人使用需要安排。

## Rust 重构带来了什么

**每次下载完整安装包，少传约 111 MB。** Rust 版用 Tauri 管理桌面窗口，音频处理和本地服务也由 Rust 接手。界面复用系统的 WebView2，安装包无需再捆绑 Electron 和 Node.js。原有开场动画、歌词舞台和 3D 歌单架都保留了。

以下实测来自 Alpha.10，未对 Alpha.11 重新计时。

| 同一台 Windows 测试机 | Electron 2.2.4 | Rust Alpha.10 | 变化 |
| --- | ---: | ---: | ---: |
| 安装包 | 117.66 MB | 6.60 MB | 小 94.4% |
| 安装目录文件总量 | 414.82 MB | 20.44 MB | 小 95.1% |
| 后续启动耗时中位数 | 964 毫秒 | 748 毫秒 | 缩短 22.4% |
| 启动后进程树专用提交内存中位数 | 337.5 MiB | 296.8 MiB | 减少 12.1% |

两版各预热一次后交替启动 6 轮，计时到主窗口可见且本地服务响应。Rust 有 5 轮更快，另一次用了 2.65 秒，拉高了平均耗时。首次启动也更慢（6.16 秒，对比 2.13 秒）。安装目录不含系统共享的 WebView2，内存统计包括子进程。[查看测试条件、平均值和限制](./docs/WINDOWS_COMPARISON.md)

- **大壁纸库少做重复工作。** 同一目录只扫描一次，最多用四个线程并行读取项目。再次导入时复用本次运行中未变化的项目。在 [500 个模拟项目的测试](./crates/win-native/src/wallpaper_library.rs) 中，第二次扫描复用了全部 500 条记录。修改一个并删除一个后，仍能复用 498 条。
- **动态背景少几步操作。** 自动查找 Steam 库和 Wallpaper Engine，校验引擎签名的同时准备场景。连接成功后，播放画面和底部控制栏共用同一个场景，无需手选捕获窗口。Alpha.10 还修复了透明背景下的双标题栏和亮边。
- **换版本也能接着听。** 新旧版可以并行安装。首次启动确认导入后，Rust 版会在本机合并歌单和听歌记录，恢复播放队列、进度、壁纸与偏好。原版和原数据保留，已有的 Rust 设置优先。

## 用 Mineradio 听歌

**第一次使用**，先在顶部搜索一首歌，或把本地音乐拖进窗口。播放后，点右上角的 **DIY** 展开更多音源、音质和歌词选项。再点右侧的 **视觉控制台** 调整背景和动效，随时可以切回简约模式。

### 选歌与续播

- **从首页接着听。** “继续听”可以回到上次的曲目和进度。也可以查看最近播放、今日听歌时长、常听歌手和下一首，或从每日推荐中挑一首新歌。
- **整理自己的曲库。** 把本地音乐拖入播放器，读取配套歌词，给歌曲添加或裁剪封面。搜索时可切换音乐来源。不同平台提供的歌单、推荐、播客和可用音质有所区别。
- **在播放画面里换歌。** 右键唤出 3D 歌单架，翻看封面卡片、打开歌单详情或浏览播放队列。歌单架可以常驻，也可以在不用时隐藏。

### 歌词与音乐可视化

- **歌词舞台。** 调整字体、位置、颜色和跟唱高亮。遇到歌词不同步，可以按歌曲校准时间偏移，也可以导入自己的歌词。逐字高亮效果取决于歌词时间信息。
- **节拍与镜头。** 本地节奏分析为粒子、光效和镜头运动提供节拍信息。可以从内置视觉预设开始，在视觉控制台调节效果，再保存成自己的存档。长播客和 DJ 曲目也有专门的视觉模式。
- **桌面歌词。** 播放器退到后台后，歌词可以单独显示在桌面上。调整好位置后锁定歌词窗口，减少对其他应用操作的干扰。

### 背景与桌面

可以直接用专辑封面、图片或本地 MP4 做背景，也可以导入 Wallpaper Engine 项目，收藏常用壁纸，调整画面位置、缩放和透明度。只用本地图片或视频时，无需安装 Wallpaper Engine。

部分 Scene 项目需要本机安装的 Wallpaper Engine 才能完整呈现。Rust 预览版会尝试识别 Steam 库和引擎位置，也支持手动选取。内置渲染器对部分项目只能显示预览。**完整桌面模式仍属试验功能**，可在桌面上保留播放控件、主页和歌单。多屏、不同缩放比例及桌面图标交互的表现可能因环境而异。

## 选择版本与下载

适用于 **Windows 10 / 11 x64**。GitHub 标为 **Latest** 的 2.2.8 是给旧版用户准备的升级助手。首次安装请直接选择下面两款播放器之一。

| 你的使用场景 | 下载 | 使用说明 |
| --- | --- | --- |
| 首次使用，希望安装正式版 | [Electron 2.2.4 安装包](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v2.2.4/Mineradio-2.2.4-Setup.exe) | 使用原有桌面架构，含汽水扫码登录面板和应用内更新 |
| 想体验 Rust 桌面版 | [Alpha.11 安装包](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v3.0.0-alpha.11/Mineradio-3.0.0-alpha.11-Setup.exe) · [便携 ZIP](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v3.0.0-alpha.11/Mineradio-3.0.0-alpha.11-Windows-x64.zip) | 预发布版，需要 Microsoft Edge WebView2 Runtime，无需 Node.js。便携包请完整解压后运行 `Mineradio.exe` |
| 已安装本仓库的 Electron 2.2.3 或 2.2.4 | [2.2.8 升级助手](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v2.2.8/Mineradio-2.2.8-Setup.exe) | 也可在旧版内更新。确认后并行安装 Rust 版，保留旧程序、快捷方式和数据 |

**已安装 Rust 版**可从 **Mineradio Rust Preview** 直接检查更新。更换缓存目录后，网络和节拍缓存需重启后切换。[Windows 自动化测试](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/53132916856) 覆盖最小化、托盘恢复、快捷键、后台内存释放和缓存落盘。详见[功能对照](./docs/RUST_PARITY.md)和[预览版使用说明](./docs/RUST_WINDOWS_TRIAL.md)。

**安全提示**　安装包未签名，Windows SmartScreen 可能提示风险。请从本仓库的 [GitHub Releases](https://github.com/zhe8013-bot/Mineradio-for-me/releases) 下载，按对应版本的 `SHA256SUMS.txt` 核对文件。若安全软件明确报告高危威胁，请停止安装并反馈。原项目 `v1.0.10` 及更早的安装包不建议继续使用或传播。

## 从旧版迁移

1. 从托盘退出旧版，建议先备份 `%APPDATA%\Mineradio`。如果已经用过 Rust 预览版，也请备份 `%APPDATA%\Mineradio-Rust-Trial`。便携版和安装版默认共用这份 Rust 配置。
2. 启动 **Mineradio Rust Preview**。首次在同一 Windows 用户的默认目录检测到旧版数据时，选择 **“是”** 在本机自动导入。选择“取消”会在下次启动时再问，选择“否”将不再询问。自定义 `MINERADIO_USER_DATA_DIR` 时不会自动导入。
3. 从首页检查“继续听”、音乐库和背景。旧版文件会保留，已有 Rust 设置和自定义媒体库优先。之后两版分别保存修改，退出账号也需分别操作。

| 可以带过来的内容 | 需要注意 |
| --- | --- |
| 四个平台在应用中保存的有效登录会话 | 失效会话需重新登录。云端歌单由平台重新获取。Spotify、旧 OAuth 令牌和仅保存在网页登录窗口中的会话不迁移 |
| 内置歌单、本地曲库、播放队列、进度与听歌记录 | 本地音乐仍从原路径读取，请保留源文件 |
| 自定义背景、首页视频、Wallpaper Engine 目录、选择、收藏与隐藏列表 | 原壁纸项目仍需保留在原路径 |
| 视觉存档、歌词、音量、音质、快捷键、输出设备与启动偏好 | 输出设备和显示效果取决于本机环境 |

### 应用内更新

联网启动后，可在右上角查看新版本说明。点击“下载更新”后，应用下载完整安装包并校验 SHA-512。完成后点击“重启并安装”。普通退出不会触发安装。Electron 和 Rust 分别读取 `latest.yml` 和 `latest-rust.yml`，这两个文件只供程序检查版本。

原作者发行的版本不会自动切换到本仓库。本维护版的 2.2.1 和 2.2.2 用户也需先手动下载安装包。发布文件、校验值和升级测试见[发布说明](./RELEASE.md)。

## 平台与隐私

Mineradio 由个人独立维护，与各音乐平台无官方隶属关系。平台接入用于个人学习和使用自有账号播放。播放权限、试听长度、音质和会员权益由平台决定。请遵守各平台的用户协议与版权规则。项目不提供绕过付费或会员限制、破解音质或重新分发音乐的功能。

登录会话、播放记录、自定义封面和歌词等保存在本机。旧版导入在本机完成。登录、搜索和播放在线内容会访问对应平台，检查更新会访问 GitHub。反馈问题时请勿上传账号文件、Cookie、登录二维码或完整用户目录。详见[隐私与用户数据说明](./PRIVACY.md)。

## 技术架构与开发

两个桌面版本共用 [public](./public) 下的网页界面和 WebGL 视觉效果。Rust 预览版使用 [Tauri](./src-tauri) 管理窗口和桌面交互，通过 WebView2 显示界面。[Rust 工作区](./crates) 分别处理本地服务、音频与节奏分析、平台接入和 Windows 原生功能。Electron 版由 [desktop/main.js](./desktop/main.js) 启动 [server.js](./server.js) 提供的本地服务。

### 本地验证

在 Git 工作区根目录使用 Node.js 22 最新补丁版或更新的 LTS 版本。干净安装后显式准备 Electron，避免测试首次加载时才下载。

```sh
npm ci --ignore-scripts --no-audit --no-fund
node node_modules/electron/install.js
npm test
```

`npm test` 运行全部 `tests/*.test.js`，包括共享脚本的加载、打包清单和语法检查。Linux 和 Windows 均可运行 `npm run quick-check`，检查窗口、壁纸和开场等约束。Windows 桌面冒烟使用 `npm run quick-check -- --electron`。

排查单项时，用 `npm run quick-check -- --list` 列出名称，再运行例如 `npm run quick-check -- --only checkLargePlaylistVirtualizationGuard`。默认入口仍执行整组，汇总失败后返回非零状态。

Rust 使用 stable 工具链。最后两步在 Linux 上用 Python 3 和上面安装的 Node 依赖对照两个本地服务。

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked
cargo test --workspace --locked
cargo build --locked -p mineradio-server
python3 scripts/check-rust-parity.py
```

[源码验证](./.github/workflows/verify.yml) 在推送到 main 或手动触发时运行。Windows 桌面构建、安装和迁移由[独立工作流](./.github/workflows/rust-windows-trial.yml)验证。

### 离线检查发布材料

`node scripts/check-private-paths.js` 核对忽略规则与 Git 索引，追加 `--unpacked 目录` 可单独检查解包路径。检查只看名称，私人内容仍需人工识别。

运行 `cargo run --locked -p mineradio-core-types --example check-release -- published` 核对当前版本和仓内发布信息。按阶段替换最后的参数，检查只读本地文件。

| 参数 | 核对范围 |
| --- | --- |
| `stage 暂存目录` | Rust 组包副本的三个前端版本标记 |
| `rust 产物目录` 或 `assistant 产物目录` | 独立构建的安装包、清单、校验表和适用的 ZIP，允许公开说明仍指向上一次发布 |
| `published Rust产物目录 助手产物目录` | 两组附件与当前 RELEASE 表格和两份公开清单的大小、链接和摘要 |

两个产物目录分别保留原始 `SHA256SUMS.txt`。离线验证不读写 GitHub，公开页面及实际下载仍需发布后复核。

### Windows 开发与打包

Rust 桌面版还需要 Windows C++ 构建工具和 WebView2。

```powershell
cargo run --locked -p mineradio-desktop --features tauri-desktop
```

Electron 版使用上面安装的依赖。Windows 安装包默认输出到 `dist/`。

```powershell
npm start
npm run build:win
```

开发时可用 `MINERADIO_UPDATE_MANIFEST` 为 Electron 指定本地 JSON 清单或 HTTP(S) 地址，读取逻辑见 [server.js](./server.js) 中的 `readUpdateConfig` 和 `readUpdateManifest`。

## 支持原作者

如果 Mineradio 陪你多听了一首歌，也欢迎请原作者 XxHuberrr 一杯咖啡。以下支持页与收款渠道均属于原作者。

[查看原作者支持页](./docs/SUPPORT.md)

![Mineradio 原作者支持渠道](./docs/assets/support/mineradio-author-support-poster.png)

## 致谢

Mineradio 由 [XxHuberrr](https://github.com/XxHuberrr) 主要设计与打造；zhe8013-bot 负责本仓库的个人二创修改与维护。emily 作为早期视觉底层想法与 `emily` 视觉预设改进方向的共创者和灵感来源之一，特此感谢。

同时感谢小天才e宝、应春日、锋将军、軌跡、林中、骊、风痕、花椰菜🥦在早期体验、测试反馈和发布准备中的帮助。

## 版权与授权

Copyright (C) 2026 XxHuberrr.

本项目采用 GPL-3.0 授权。详见 [LICENSE](./LICENSE)。

MR Logo、Mineradio 名称、界面视觉设计与原创视觉表达归作者所有；第三方依赖和第三方服务分别遵循其各自授权与服务条款。
