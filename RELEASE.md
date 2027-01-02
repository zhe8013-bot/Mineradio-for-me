# Mineradio [Rust Alpha.12 预发布版](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.12) 与 [升级助手 2.2.9](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.9)

- 针对开启桌面歌词后出现的大块白底，调整 Windows 窗口的透明背景合成方式并关闭系统阴影。
- 修复“动效”中两个分组展开后空白的问题。“音域地形”可调整 12 项参数，“音域回响 · WE”可调整 11 项参数。展开分组会保留当前预设，切换到对应预设即可查看效果。

首次安装请选择 Alpha.12 的 Setup.exe，或完整解压便携 ZIP 后运行 Mineradio.exe。已安装 Rust 版可在 Mineradio Rust Preview 中检查更新。Electron 2.2.3 和 2.2.4 用户可通过 2.2.9 升级助手并行安装，保留旧版和数据。

[Windows 构建、安装与迁移检查](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/53285844870) · [旧版升级检查](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/53286588987)。两个分组已在 Chromium 中验证。自动化检查未覆盖桌面歌词在不同显卡上的实际透明效果。

适用于 Windows 10/11 x64，需要 WebView2。安装包未签名，请核对 SHA-256。由 zhe8013-bot 基于 XxHuberrr 原作维护。

| Windows x64 | 字节 | SHA-256 |
| --- | ---: | --- |
| [Mineradio-3.0.0-alpha.12-Setup.exe](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v3.0.0-alpha.12/Mineradio-3.0.0-alpha.12-Setup.exe) | 6659719 | `c7151ad0f161a62bd99b8aa5884e0434f0c6291b0e5a24a736524deeb92ed386` |
| [Mineradio-3.0.0-alpha.12-Windows-x64.zip](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v3.0.0-alpha.12/Mineradio-3.0.0-alpha.12-Windows-x64.zip) | 8576774 | `4ea2795a4046ae03ebe5660bdfc7bdee9380c7603b4979beaa76dfee640e4d82` |
| [Mineradio-2.2.9-Setup.exe](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v2.2.9/Mineradio-2.2.9-Setup.exe) | 6741267 | `d7903cb0ce5abb689c8b63a7a20b8989f4538df5c2fbba6ee20606071e7a37b8` |

## 项目简介

🎵 Mineradio · Windows 沉浸式音乐播放器。Rust/Tauri Alpha.12 安装包 6.66 MB，改进桌面歌词透明显示，修复音域地形和音域回响 · WE 设置展开为空的问题。支持本地曲库、四大音乐平台、逐字歌词、3D 歌单架、Wallpaper Engine 动态壁纸与旧版数据迁移。基于 XxHuberrr 原作持续维护。

---

# Mineradio [Rust Alpha.11 预发布版](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.11) 与 [升级助手 2.2.8](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.8)

- 修复部分音效、背景和快捷键设置未生效的问题。更改全局快捷键后，原组合键会解除绑定。
- 更正最小化、关闭到托盘和恢复时的后台行为。启用后台内存压缩后，播放器会处理自身及关联 WebView2 进程的工作集。
- 更换缓存目录后，新歌词和壁纸场景立即使用新位置。网络和节拍缓存需重启后切换，旧缓存不会自动删除。
- 修复空搜索仍发起网络请求、未登录歌单报错和部分歌曲标识混用的问题。天气服务不可用时保留临时电台，获取在线歌曲仍需联网。

Electron 2.2.3 和 2.2.4 用户可通过升级助手 2.2.8 并行安装 Alpha.11，保留旧程序、快捷方式和数据。已安装 Rust 的用户请从 Mineradio Rust Preview 检查更新。GitHub Latest 的 `latest.yml` 指向助手，`latest-rust.yml` 指向 Alpha.11。

[Windows 构建与迁移检查](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/53132916856) · [旧版升级检查](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/53133488600)。预览版需要 WebView2，安装包未签名。

| Windows x64 | 字节 | SHA-256 |
| --- | ---: | --- |
| [Mineradio-3.0.0-alpha.11-Setup.exe](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v3.0.0-alpha.11/Mineradio-3.0.0-alpha.11-Setup.exe) | 6661026 | `bc4a97a85a1ad0f1da6fbc11e301b877144b96d52b9e8d2903ac2bb1c212a57f` |
| [Mineradio-3.0.0-alpha.11-Windows-x64.zip](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v3.0.0-alpha.11/Mineradio-3.0.0-alpha.11-Windows-x64.zip) | 8576931 | `1d8989b33356d30c0f69ac9edc2564c8673e86e84b771edeaa4642db1bc3c412` |
| [Mineradio-2.2.8-Setup.exe](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v2.2.8/Mineradio-2.2.8-Setup.exe) | 6742574 | `5ebeb7d6f7b769a395844855229ab0a8d83e1acfb2eb4b4dff808bdb7d957b8a` |

## 项目简介

🎵 Mineradio · Windows 沉浸式音乐播放器。Rust/Tauri Alpha.11 安装包 6.66 MB，修复音效、壁纸、全局快捷键、后台运行和缓存设置。支持本地曲库、四大音乐平台、逐字歌词、音乐可视化、3D 歌单架及旧版数据迁移。基于 XxHuberrr 原作持续维护。

---

> 以下为历史发布记录。各节的 Latest、仓库简介和下载信息均以当次发布为准。

# Mineradio [Rust Alpha.10 预发布版](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.10) 与 [升级助手 2.2.7](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.7)

修复透明背景下启动时出现 Windows 标题栏、两套窗口按钮和亮边的问题。主窗口在首次显示前就启用无边框处理，保留拖动缩放和窗口圆角。

升级助手 2.2.7 为本仓库的 Electron 2.2.3 和 2.2.4 用户提供可选的 Alpha.10 并行安装，保留原播放器、快捷方式和用户数据。 已安装 Rust 的用户请从 Mineradio Rust Preview 检查更新。GitHub Latest 的 `latest.yml` 指向 2.2.7，`latest-rust.yml` 指向 Alpha.10。

[Windows 自动化测试](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/52307517901) 已检查启动、切换焦点、最大化还原和两次全屏往返后的窗口边缘，并验证旧版数据迁移。测试使用纯色背景，未覆盖真实 Wallpaper Engine 场景。 [旧版升级测试](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/52308466375) 验证安装确认、取消、导入及旧版文件完整性。

| Windows x64 | 字节 | SHA-256 |
| --- | ---: | --- |
| [Mineradio-3.0.0-alpha.10-Setup.exe](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v3.0.0-alpha.10/Mineradio-3.0.0-alpha.10-Setup.exe) | 6598261 | `0ac4b9533d6ed2eb57c4e33c7dfed594d0fc0685592f4a6c65d3d5ee6e9b821c` |
| [Mineradio-3.0.0-alpha.10-Windows-x64.zip](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v3.0.0-alpha.10/Mineradio-3.0.0-alpha.10-Windows-x64.zip) | 8491680 | `33e23b104b46e8d4bff9d4fbaaf781b5cdf315a78cee77f51e9501b5dfa048a5` |
| [Mineradio-2.2.7-Setup.exe](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v2.2.7/Mineradio-2.2.7-Setup.exe) | 6679809 | `008d9adc1677e7dce2837c71ded40c57ea6cbe0790d521b462a92b883f98d84e` |

## 项目简介

Mineradio｜Windows 沉浸式音乐播放器。Rust/Tauri 预览版 Alpha.10 安装包仅 6.60 MB，比 Electron 2.2.4 小 94.4%。同机实测，首次启动后 6 轮启动耗时中位数缩短 22.4%。支持本地曲库、四大音乐平台、逐字歌词、节拍动效、3D 歌单架和 Wallpaper Engine 动态背景，可导入旧版歌单、进度与设置。基于 XxHuberrr 原作的个人维护版。

[查看 Rust 重构前后的体积、启动和内存对比](./docs/WINDOWS_COMPARISON.md)

---

# Mineradio 2.2.6 升级助手与 Rust Alpha.9 预发布版

[助手发布页](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.6) · [预览版发布页](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.9) · [原版升级测试](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/52305266457) · [Rust 迁移测试](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/52304521858)

GitHub Latest 指向 2.2.6。Electron 的 `latest.yml` 对应助手，`latest-rust.yml` 对应 Alpha.9。Electron 播放器本身仍为 2.2.4。请保留两份独立更新清单。

首次使用当前 Windows 用户的默认目录启动时，检测到旧版 Mineradio 后会询问是否导入。先从托盘退出旧版，选择“是”即可在本机自动复制。选择“否”将不再询问，选择“取消”下次再问。原版和原文件都会保留。

- 网易云、QQ 音乐、酷狗和汽水的应用登录会话可在本机沿用，过期或失效时需要重新登录。不会读取浏览器的登录数据库，也不会上传旧版数据文件。
- 合并内置歌单、本地曲库和听歌记录，恢复上次播放的曲目、队列和进度。云端歌单需要平台会话有效。
- 导入 Wallpaper Engine 手动目录、选中项目、收藏、隐藏列表及自定义背景和首页视频。原音乐文件和壁纸项目仍需留在原路径。
- 保留视觉存档、歌词、音量、音质、快捷键、输出设备、启动和关闭等偏好。已有新版数据优先，已有媒体库不会被覆盖，两个版本此后分别保存修改。

| Windows x64 | 字节 | SHA-256 |
| --- | ---: | --- |
| [Mineradio-3.0.0-alpha.9-Setup.exe](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v3.0.0-alpha.9/Mineradio-3.0.0-alpha.9-Setup.exe) | 6597020 | `e39981b45df8975e398506100427018df4afce6e8e2450a9da93cc89c0b09daf` |
| [Mineradio-3.0.0-alpha.9-Windows-x64.zip](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v3.0.0-alpha.9/Mineradio-3.0.0-alpha.9-Windows-x64.zip) | 8490538 | `af442cd793d27983ffabda0886af43828abe7f4204a14676077e8e3994260a36` |
| [Mineradio-2.2.6-Setup.exe](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v2.2.6/Mineradio-2.2.6-Setup.exe) | 6678558 | `b710cd074c6ed36a9c30c80bb38d514d540e002f23051269c189f4d748353b3e` |

不迁移 Spotify、旧 OAuth 令牌或只存在于网页登录窗口的会话。自定义用户数据目录不触发自动导入。测试使用模拟账号和本地样本，无法保证第三方平台继续接受原会话。真实 Wallpaper Engine、跨屏、音频设备及管理员内存清理仍需实机验证。

建议的仓库简介如下。

> 基于 XxHuberrr 原作的 Mineradio 个人维护版。Windows 升级助手 2.2.6 可选装 Rust Alpha.9 预发布版，支持本机导入原版登录会话、歌单、播放记录、壁纸与设置，保留旧版数据。

---

# Mineradio 2.2.5 · Rust Alpha.8 可选升级助手

[发布页](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.5) · [Windows 验证](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/52301204730) · [升级助手](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v2.2.5/Mineradio-2.2.5-Setup.exe)

本仓库的 Electron 2.2.3 和 2.2.4 安装版可在联网启动时发现 2.2.5。点击更新入口下载，选择“重启并安装”后，旧版会退出。助手会询问是否安装 Rust Alpha.8 预发布版。选择“否”可取消，再用原快捷方式打开旧版。

确认后，助手会并行安装并启动预览版，保留原播放器、快捷方式和数据。账号、歌单与设置不会自动复制。后续请使用 **Mineradio Rust Preview** 快捷方式。旧版仍可能提示 2.2.5，已有 Rust 安装时助手会跳过安装。

2.2.5 是助手版本。Electron 播放器保留 2.2.4，Rust 播放器保留 3.0.0-alpha.8。本次发布作为 GitHub Latest，保留两份独立更新清单。助手内置原始 Alpha.8 安装包，Windows 测试同时核对了取消和确认路径。

| 文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Mineradio-2.2.5-Setup.exe` | 6567891 | `654459778b4b6f043e1c1a197d01e805198ebd676614c090295c97b48cb846ee` |

建议的仓库简介如下。

> 基于 XxHuberrr 原作的 Mineradio 个人维护版。Windows 升级助手 2.2.5 支持从 Electron 2.2.3 或 2.2.4 选装 Rust Alpha.8 预发布版。保留原播放器与数据，两个版本独立运行。

---

# Mineradio 3.0.0-alpha.8 · Rust Windows x64 预发布版

[预发布页面](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.8) · [Windows 构建与验证](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/52298479418) · [版本差异](./docs/RUST_PARITY.md)

- 退出全屏后恢复工作区布局，保留窗口缩放，修正系统边框占用内容区的问题。托盘左键可恢复播放器。
- 自动识别 Wallpaper Engine 并接入本次启动的场景，反复检查场景源窗口是否移回桌面。静音副本使用所选缓存目录。
- 恢复视觉存档导入导出、拖入本地歌曲后的持久化和重复提示。修正四个平台未登录状态、空歌单、收藏与听歌记录判断。
- 提供当前用户安装包和便携 ZIP。应用使用 Rust、Tauri 和 WebView2，无需 Node.js、npm 或 Electron。

| Windows x64 | 字节 | SHA-256 |
| --- | ---: | --- |
| [Mineradio-3.0.0-alpha.8-Setup.exe](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v3.0.0-alpha.8/Mineradio-3.0.0-alpha.8-Setup.exe) | 6486377 | `e09b1f87d93d5d5ad9f5f670f9d80b03cc72c2bf02c93b4930cb1cd58813e587` |
| [Mineradio-3.0.0-alpha.8-Windows-x64.zip](https://github.com/zhe8013-bot/Mineradio-for-me/releases/download/v3.0.0-alpha.8/Mineradio-3.0.0-alpha.8-Windows-x64.zip) | 8340284 | `057fb11426772ff7d0c6cc8324e9d7d3cf62c14c16798392a538f40c6f1ae7cd` |

建议的仓库简介如下。

> 基于 XxHuberrr 原作的 Mineradio 个人维护版。Windows 正式版 2.2.4 支持汽水扫码与应用内更新。Rust/Tauri 预发布版 3.0.0-alpha.8 改进全屏还原、圆角、Wallpaper Engine 场景接入及本地曲库，无需 Node.js。

Rust 更新清单 `latest-rust.yml` 指向此预发布版的完整安装包。为兼容已发出的测试版，当前正式 Release 同时附带这份独立清单，供 `releases/latest/download/latest-rust.yml` 读取。发布下一正式版时需保留该文件。Electron 继续使用 `latest.yml`。两个通道均需保留自身的校验值。

自动化检查使用测试窗口，尚未覆盖真实 Wallpaper Engine、混合 DPI 多屏、第三方扫码登录、会员播放和提权清理系统内存。旧版明文登录 Cookie 导出未迁移，Spotify 服务接口已移除。完整差异见[功能对照记录](https://github.com/zhe8013-bot/Mineradio-for-me/blob/v3.0.0-alpha.8/docs/RUST_PARITY.md)。

---

# Mineradio 2.2.4 汽水扫码放大与自动更新验证

## 发布状态

- 维护版本 / Release tag：`2.2.4` / `v2.2.4`
- Release 标题：`Mineradio 2.2.4 · 汽水扫码放大与自动更新验证`
- Release 页面：https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.4
- 发布仓库：`zhe8013-bot/Mineradio-for-me`
- 平台：Windows x64
- 安装包：`Mineradio-2.2.4-Setup.exe`
- 安装包大小：`117658574` 字节
- 安装包 SHA-256：`55223b4c4dfebdf1c5640e3f280bdf854060dac0c1848e15c819c8934d905e4e`
- About 简介：`基于 XxHuberrr 原作的 Mineradio 个人维护版。2.2.4 放大汽水登录二维码并改进扫码识别，继续支持 2.2.3 起的应用内更新；保留沉浸式播放、歌词与桌面视觉体验。`

本版本基于 XxHuberrr 的 Mineradio 2.2.0。原作设计与主要开发贡献归原作者所有，zhe8013-bot 负责个人二创修改与维护。保留原作者提交历史、版权、社区致谢与 GPL-3.0-only 授权。

## 本次修改 / Release 正文

- 汽水音乐登录二维码从 `156×156` 放大为 `280×280`，修复 Android 汽水音乐扫官方码无反应；只调整汽水登录面板，其他平台布局不变。
- Android 17 手机与汽水音乐 21.7.0 真机验证：放大后同一张官方码约 6 秒上报 `scanned`，手机确认后返回 `confirmed` 并建立网页会话。
- 汽水音乐与抖音二维码切换、同一 token 轮询、二次验证和账号同步逻辑保持不变。
- 从已安装的 2.2.3 通过 GitHub Release 实测应用内下载、安装和重启；2.2.1 / 2.2.2 首次升级仍需手动安装。

**旧版首次升级：** 2.2.1 / 2.2.2 内置的是浏览器下载流程，需手动运行一次完整安装包；从 2.2.3 起，后续正式版本可在应用内下载和安装。原作者版本首次切换到本维护版也需手动安装。

## 发布资产

Release 必须包含完整安装包、对应 `.blockmap`、构建生成的 `latest.yml` 与 `SHA256SUMS.txt`。`latest.yml` 含实际文件名、大小和 SHA-512；`docs/update/latest.yml` 与 Release 附件保持一致。用户首次安装选择 `.exe`。

- `Mineradio-2.2.4-Setup.exe`：117658574 字节，SHA-256 `55223b4c4dfebdf1c5640e3f280bdf854060dac0c1848e15c819c8934d905e4e`。
- `Mineradio-2.2.4-Setup.exe.blockmap`：124564 字节，SHA-256 `96f4b4a197d1f5e46731456841fe48e327769b066ed611bce6f778fb345f9487`。
- `latest.yml`：347 字节，SHA-256 `a5c8aefd05f8487c14cb2fb83bb60062610a13d18823988b24a99549b3e752f9`。

发布前已核对包内 `package.json`、更新源、electron-updater 6.8.9 生产依赖、EXE 文件/产品版本、二维码放大资源与更新元数据一致，并确认包内不含账号 Cookie、Token、私人壁纸、缓存与原始测试数据。

扫码排查与真机记录见 [2.2.4 汽水扫码尺寸修复](./docs/QR_LOGIN_2.2.4.md)。

## 自动更新验证

已使用本机安装的 2.2.3 正式版完成一次真实自动更新：

- 应用内检测到 2.2.4，并从 GitHub Release 下载完整 `Mineradio-2.2.4-Setup.exe`，进度到达 `ready / 100%`。
- `electron-updater` 按 `latest.yml` 完成 SHA-512 校验；测试脚本在隐藏窗口中通过真实的应用内更新接口调用安装，完成 NSIS 覆盖安装并自动重启（未经过可见的“重启并安装”按钮点击）。
- 安装后 `resources\app\package.json`、`Mineradio.exe` 文件版本和 `/api/app/version` 均返回 `2.2.4`。
- 因此 `2.2.3 → 2.2.4` 的检查、下载、校验、安装和重启全链路已实测通过。

## 线上核验

发布后回读 GitHub About、README、Release 正文、`latest.yml`、安装包 SHA-256 与已安装版本，确认当前版本信息一致。
