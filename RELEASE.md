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
