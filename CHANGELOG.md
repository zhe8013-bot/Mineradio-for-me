# Changelog

## [Rust Alpha.12 预发布版](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.12) 与 [升级助手 2.2.9](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.9)

- 针对开启桌面歌词后出现的大块白底，调整 Windows 窗口的透明背景合成方式并关闭系统阴影。
- 修复“动效”中两个分组展开后空白的问题。“音域地形”可调整 12 项参数，“音域回响 · WE”可调整 11 项参数。展开分组会保留当前预设，切换到对应预设即可查看效果。

首次安装请选择 Alpha.12 的 Setup.exe，或完整解压便携 ZIP 后运行 Mineradio.exe。已安装 Rust 版可在 Mineradio Rust Preview 中检查更新。Electron 2.2.3 和 2.2.4 用户可通过 2.2.9 升级助手并行安装，保留旧版和数据。

[Windows 构建、安装与迁移检查](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/53285844870) · [旧版升级检查](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/53286588987)。两个分组已在 Chromium 中验证。自动化检查未覆盖桌面歌词在不同显卡上的实际透明效果。

适用于 Windows 10/11 x64，需要 WebView2。安装包未签名，请核对 SHA-256。由 zhe8013-bot 基于 XxHuberrr 原作维护。

## [Rust Alpha.11 预发布版](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.11) 与 [升级助手 2.2.8](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.8)

- 修复部分音效、背景和快捷键设置未生效的问题。更改全局快捷键后，原组合键会解除绑定。
- 更正最小化、关闭到托盘和恢复时的后台行为。启用后台内存压缩后，播放器会处理自身及关联 WebView2 进程的工作集。
- 更换缓存目录后，新歌词和壁纸场景立即使用新位置。网络和节拍缓存需重启后切换，旧缓存不会自动删除。
- 修复空搜索仍发起网络请求、未登录歌单报错和部分歌曲标识混用的问题。天气服务不可用时保留临时电台，获取在线歌曲仍需联网。

Electron 2.2.3 和 2.2.4 用户可通过升级助手 2.2.8 并行安装 Alpha.11，保留旧程序、快捷方式和数据。已安装 Rust 的用户请从 Mineradio Rust Preview 检查更新。GitHub Latest 的 `latest.yml` 指向助手，`latest-rust.yml` 指向 Alpha.11。

[Windows 构建与迁移检查](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/53132916856) · [旧版升级检查](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/53133488600)。预览版需要 WebView2，安装包未签名。

## [Rust Alpha.10 预发布版](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.10) 与 [升级助手 2.2.7](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.7)

- 修复透明背景下启动时出现 Windows 标题栏、两套窗口按钮和亮边的问题。主窗口在首次显示前就启用无边框处理，保留拖动缩放和窗口圆角。
- 升级助手 2.2.7 为本仓库的 Electron 2.2.3 和 2.2.4 用户提供可选的 Alpha.10 并行安装，保留原播放器、快捷方式和用户数据。
- [Windows 自动化测试](https://github.com/zhe8013-bot/Mineradio-for-me/actions/runs/52307517901) 已检查启动、切换焦点、最大化还原和两次全屏往返后的窗口边缘，并验证旧版数据迁移。测试使用纯色背景，未覆盖真实 Wallpaper Engine 场景。

## [2.2.6 升级助手](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.6) 和 [Rust Alpha.9 预发布版](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.9)

首次使用当前 Windows 用户的默认目录启动时，检测到旧版 Mineradio 后会询问是否导入。先从托盘退出旧版，选择“是”即可在本机自动复制。选择“否”将不再询问，选择“取消”下次再问。原版和原文件都会保留。

- 网易云、QQ 音乐、酷狗和汽水的应用登录会话可在本机沿用，过期或失效时需要重新登录。不会读取浏览器的登录数据库，也不会上传旧版数据文件。
- 合并内置歌单、本地曲库和听歌记录，恢复上次播放的曲目、队列和进度。云端歌单需要平台会话有效。
- 导入 Wallpaper Engine 手动目录、选中项目、收藏、隐藏列表及自定义背景和首页视频。原音乐文件和壁纸项目仍需留在原路径。
- 保留视觉存档、歌词、音量、音质、快捷键、输出设备、启动和关闭等偏好。已有新版数据优先，已有媒体库不会被覆盖，两个版本此后分别保存修改。

不迁移 Spotify、旧 OAuth 令牌或只存在于网页登录窗口的会话。自定义用户数据目录不触发自动导入。测试使用模拟账号和本地样本，无法保证第三方平台继续接受原会话。真实 Wallpaper Engine、跨屏、音频设备及管理员内存清理仍需实机验证。

## [v2.2.5](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v2.2.5) — Windows 可选升级助手

- 本仓库的 Electron 2.2.3 和 2.2.4 安装版可在联网启动时发现 2.2.5。点击更新入口下载，选择“重启并安装”后，旧版会退出。助手会询问是否安装 Rust Alpha.8 预发布版。选择“否”可取消，再用原快捷方式打开旧版。
- 确认后，助手会并行安装并启动预览版，保留原播放器、快捷方式和数据。账号、歌单与设置不会自动复制。后续请使用 **Mineradio Rust Preview** 快捷方式。旧版仍可能提示 2.2.5，已有 Rust 安装时助手会跳过安装。
- Electron 和 Rust 分别读取 `latest.yml` 与 `latest-rust.yml`。Alpha.8 仍为预发布版，2.2.4 仍可独立下载。

## [v3.0.0-alpha.8](https://github.com/zhe8013-bot/Mineradio-for-me/releases/tag/v3.0.0-alpha.8) — Rust/Tauri Windows 预发布版

- 退出全屏后恢复工作区布局，保留窗口缩放，修正系统边框占用内容区的问题。托盘左键可恢复播放器。
- 自动识别 Wallpaper Engine 并接入本次启动的场景，反复检查场景源窗口是否移回桌面。静音副本使用所选缓存目录。
- 恢复视觉存档导入导出、拖入本地歌曲后的持久化和重复提示。修正四个平台未登录状态、空歌单、收藏与听歌记录判断。
- 提供当前用户安装包和便携 ZIP。应用使用 Rust、Tauri 和 WebView2，无需 Node.js、npm 或 Electron。

自动化检查使用测试窗口，尚未覆盖真实 Wallpaper Engine、混合 DPI 多屏、第三方扫码登录、会员播放和提权清理系统内存。旧版明文登录 Cookie 导出未迁移，Spotify 服务接口已移除。完整差异见[功能对照记录](https://github.com/zhe8013-bot/Mineradio-for-me/blob/v3.0.0-alpha.8/docs/RUST_PARITY.md)。

## v2.2.4 — 汽水扫码放大与真实自动更新

- 汽水音乐登录二维码从 `156×156` 放大为 `280×280`，只调整汽水登录面板，网易云、QQ、酷狗、Spotify 布局保持原样。
- Android 真机复测确认：同一张官方码缩至 `156×156` 时未识别，放大到 `280×280` 后约 6 秒上报 `scanned`；确认手机登录后状态为 `confirmed`，Mineradio 已取得有效汽水网页会话。
- 保留汽水音乐与抖音二维码切换，两码继续共用同一登录 token、过期时间和轮询。
- 已从安装的 2.2.3 通过 GitHub Release 实测应用内检查、下载、SHA-512 校验、安装与重启，成功升级到 2.2.4；2.2.1 / 2.2.2 仍需手动安装一次。

## v2.2.3 — 应用内更新与汽水扫码修复

- Windows 安装版可直接在应用内下载完整 NSIS 安装包，显示下载进度，SHA-512 校验通过后点击“重启并安装”。
- 沿用现有 HTTPS 加速线路并回退直连，支持失败重试与手动下载；重复点击不会重复下载或安装，损坏的文件不会进入安装流程。
- 安装前保存播放状态与视觉布局，完成现有壁纸和桌面模式清理后退出安装，安装完成重新启动。普通退出不会触发安装。
- 汽水音乐登录默认显示官方接口返回的汽水音乐 App 二维码，修复汽水音乐 App 无法识别、但抖音 App 可识别的问题。
- 登录面板可一键在汽水音乐和抖音二维码之间切换，两码共用同一 token、过期时间与登录轮询。
- 2.2.1 / 2.2.2 首次升级仍需手动安装；安装本版本后，后续版本才可应用内更新。原开场动画与无关功能保持原样。

## v2.2.2 — 壁纸启动与适配优化

- 支持的 Scene 壁纸优先使用播放器内置兼容渲染器，缩短启动恢复等待；不兼容或缺失必需素材时单次回退到 Wallpaper Engine。
- 并行准备壁纸库、引擎、静音副本及校准后的辅助窗口；复用壁纸库加载，减少重复扫描与媒体清理。
- 改善首帧可见性计时、隐藏启动、快速切换、最小化恢复和取消时的资源清理。
- 保留原开场动画、进入流程及用户数据，不新增画质、帧率或玻璃效果设置。
- 单机同场景各五次有效测试：引擎运行时壁纸就绪中位数 15.54 → 5.27 秒，未运行时 19.04 → 5.40 秒。资源并非全面下降，部分内存和显存占用增加。
- 通过 34 项针对性回归、15 个本地场景加载、同一绘制路径的 30 分钟持续渲染及安装后冷启动验证。详细条件、原有歌词测试失败与未测范围见 [改进与验收说明](./docs/WALLPAPER_IMPROVEMENTS_2.2.2.md)。

## v2.2.1 — 个人二创维护版

- 基于 XxHuberrr 的 Mineradio 2.2.0，原作设计与主要开发贡献归原作者所有；本仓库由 zhe8013-bot 作个人维护。
- 修复使用 Wallpaper Engine 背景时，长时间全屏播放后歌词和视觉效果消失的问题。
- 窗口可见时保持原生壁纸上方的界面绘制，最小化后继续节能，恢复窗口时保留壁纸会话。
- 本维护版的更新来源改为 `zhe8013-bot/Mineradio-for-me`，通过 GitHub Release 提供完整 Windows 安装包。
- 保留原作者提交历史、版权、致谢和 GPL-3.0 授权。以下为原项目历史版本记录。

## v2.2.0

- 本次下载入口已更换，请使用公告中的新网盘链接，并更新旧收藏。
- 修复音乐接口的登录、账号识别与播放稳定性问题。
- 改善歌单加载、搜索分页，以及网络异常后的恢复。
- 新增粒子预设与更多手势操作，改善日常播放体验。

## v2.1.0

- 修复三大音乐接口的登录、账号识别与播放稳定性问题。
- 优化 Wallpaper Engine 壁纸与全屏模式的兼容性。
- 改进登录、账号状态和本地曲库体验。
- 提升长时间运行与连续播放稳定性。

## v2.0.3

- 修复多行歌词与 3D 歌单架的显示层级。
- 优化更新入口与安装包获取流程。

## v2.0.2

- 修复 QQ 会员状态识别与登录同步。
- 修复无可用音源时反复切换导致的卡顿与闪退。
- 提升连续播放、异常恢复与账号状态提示的稳定性。

## v2.0.1

- 修正部分账号状态识别。
- 改进汽水音乐本地登录态检测。
- 修正首次主题色与 3D 歌单架显示层级。
- 提升播放与启动稳定性。

## v2.0.0

- 全面优化视觉层次与动态表现，整体观感更统一。
- 桌面模式与全屏交互更自然，桌面使用体验更完整。
- 重整主页与搜索体验，推荐、历史和长列表浏览更顺手。
- 修复连续播放与切歌稳定性问题，并优化启动和后台性能。

## v1.1.1

- P0 installer safety fix: installation now defaults to the first available non-C drive from `D:\Mineradio` through `Z:\Mineradio`; it falls back to `C:\Mineradio` only when no D-Z drive exists.
- The installer now forces the target path into a dedicated `Mineradio` folder, blocks non-empty non-Mineradio-owned targets, and blocks C drive installs when a D-Z drive is available.
- Existing registered installs in a dedicated `...\Mineradio` folder are adopted in place so users can run the new setup over their current installation and receive the safe uninstaller.
- Existing dedicated `...\Mineradio` folders that already contain Mineradio files can be overwritten even if they were created before the new safety marker existed.
- The new uninstaller no longer removes the whole installation root or app subfolders recursively; it deletes only known top-level Mineradio/Electron files and leaves unrelated files in place.
- Legacy uninstallers without the new safety marker are skipped during install; the setup deletes only the old `Uninstall Mineradio.exe` file and registry entry so it cannot indirectly trigger an older unsafe uninstall routine.
- Installer/uninstaller safety fixes require the full setup package; quick patch JSON files must not be used as the only delivery path for this issue.

## v1.1.0

- 纯净安装发布版：从当前 `resources/app` 可信源码重新构建 1.1.0 安装包，旧打包产物、旧备份包和旧安装包不再作为发布来源。
- 重要安全说明：`v1.0.10` 及更早旧安装包不再建议继续安装或传播，请先隔离旧安装包；本次不提供从 `v1.0.10` 到 `v1.1.0` 的软件内本地更新，请到 GitHub Release 手动下载 `v1.1.0` 进行纯净安装。
- 默认视觉参数更新：将 `默认测试.json` 作为首次启动默认用户存档和软件内视觉参数默认值；新用户首次启动即使用同一份快照，用户存档中自动预置「默认测试」。
- 默认视觉快照包括：`emily` 视觉预设、封面粒子分辨率 `1.55`、电影镜头强度 `0.5`、歌词发光 `0.28`、高亮色 `#fac900`、发光色 `#008aff`、UI/Home/视觉图标白色、3D 歌单架静态常驻、播客歌单默认关闭、侧向角度 `-15`。
- 3D 歌单架新增内容开关：可关闭播客歌单，可选择是否把「我的歌单」与「收藏歌单」合并成一条连续滚动列表。
- 3D 歌单架交互修复：动态/静态详情页绑定分流，静态详情页跟随封面粒子世界轴，动态详情页跟随镜头；常驻歌单架未命中时不再长期挡歌词，命中卡片时才浮起到前景。
- 3D 歌单详情页修复：详情页打开后保持更完整的页面显示和中心高亮行；修复固定/常驻状态下详情页被歌词或卡片遮挡、动态镜头触发区异常、滚轮高亮不同步等问题。
- 歌词透明度修复：详情页选歌/切歌时新词不再突然跳亮；详情页打开时歌词保持可读，但降低发光层并保持在详情页下层，避免遮挡中心高亮行。
- 高级设置新增性能项：后台策略支持自动优化、保持运行、停止释放；画质档位支持低/中/高/超高；直播后台保持开启后不再进入低占用暂停。
- 用户存档修复：应用用户视觉存档后会提交播放态视觉预设，跳转歌曲、切歌不再回退到上一个视觉预设。
- 全屏/控制台修复：视觉预设热键按钮不再被全屏 DIY 悬浮入口遮挡；视觉控制台隐藏按钮会跟随一起隐藏，不再残留一个孤立标记。
- 更新 Electron / electron-builder 依赖，修复已知高风险构建依赖告警。
- 修复软件内更新失败后的循环体验：快速补丁失败后不再自动反复拉完整安装包，完整安装包下载完成后也不再自动打开，需用户手动确认。
- 更新下载会复用本地已校验通过的安装包，避免重复下载同一文件。

## v1.0.10

- 重做桌面歌词视觉与交互：保持软件内歌词质感，优化白底可读性、长歌词滚动、锁定穿透、电影震动与最小化状态一致性。
- 修复安魂预设歌词位置无法调整的问题，当前嘴部歌词原位置作为原点，景深改为按视角前后移动。
- 歌词布局新增上下角度与左右角度调节，并会随本地布局和用户存档保存。
- 歌词镜头绑定开启时避让右侧 3D 歌单架，安魂预设也同步处理，避免遮挡歌单架操作。
- 新增方向键上下调节音量，每次 5%，输入框和滑条聚焦时不会误触。
- 调整更新包规则：补丁包命名使用 `旧版本→新版本` 表达，且以后只为低于新版的最近 4 个版本生成快速补丁。

## v1.0.9

- 修复安装包深色界面中部分文字仍为黑色导致看不清的问题，安装器改为浅色高对比界面。
- 安装包支持用户自由选择安装目录；默认仍优先 `D:\Mineradio`，选择盘根目录时会自动补全 `Mineradio` 文件夹。
- 修复软件可重复打开的问题，重复启动时会聚焦当前已运行的窗口。
- 修复软件每次启动都会自动创建/刷新桌面快捷方式的问题。

## v1.0.8

- 修复 QQ 音乐登录后头像/昵称与播放授权状态不同步的问题，歌单能读但歌曲无法播放时会优先识别真实播放票据缺失。
- Home 左侧大卡片改为施工提示，并支持在 Home 页手动展开播放器控制台。
- 视觉预设顺序调整为 emily、安魂、星河、唱片、星球、滚筒、虚空；安魂十字架选中态保持同款蓝色。
- 视觉控制台新增 4 个槽位的“用户存档”，可保存粒子、颜色、滑条和歌词外观习惯，并支持卡片内直接命名。
- 修复重启后歌词预设/自定义颜色没有立即恢复到舞台歌词的问题。
- 播放与暂停增加音频淡入淡出，降低手动启停时的突兀感。

## v1.0.7

- 反正没什么人看，布想写日志了

## v1.0.6

- 反正没什么人看，布想写日志了

## v1.0.5

- 优化 GitHub 更新下载：默认优先尝试国内加速线路，失败后自动切换下一条线路，最后兜底 GitHub 直连。
- 更新弹窗新增下载速度、已下载大小、预计剩余时间、当前线路和线路尝试次数显示。
- 更新失败时保留具体失败原因和已尝试线路数量，方便用户判断是超时、DNS、HTTP、校验失败还是资源未同步。
- 下载完整安装包和快速补丁都会校验 release digest，避免镜像缓存异常导致坏包被应用。
- 修复旧版本快速补丁匹配过宽的问题，确保 `1.0.0`、`1.0.1`、`1.0.2`、`1.0.3` 只会匹配各自对应的补丁包。

## v1.0.4

- 优化最小化/隐藏窗口时的后台占用：只有真正最小化、不可见或文档隐藏时进入深度低占用；可见但失焦、副屏显示时保持正常帧率和电影镜头。
- 修复桌面全屏模式下 3D 视觉画布尺寸不同步导致的裁切/偏上问题；全屏、退出全屏和窗口 resize 后会连续刷新主渲染视口。
- 优化播放器控制台自动隐藏时的残影：隐藏状态不再保留玻璃背景、滤镜和阴影，同时保留显示时的原有玻璃质感。
- 视觉控制台新增“控制台玻璃色差”滑条，并给视觉控制台悬浮按钮增加贴边自动隐藏按钮。
- 左侧“我的歌单”详情页改为分批加载更多歌曲，放大“加载更多”按钮，详情头部支持滚动置顶和回到顶部。
- 沉浸模式恢复左侧歌单栏、3D 歌单架和默认封面渐变背景的可用性。

## v1.0.3

- 重构视觉预设控制台的信息结构，新增 `预设 / 外观 / 歌词 / 动态 / 高级` 五个分区，减少功能堆叠带来的操作压力。
- 优化色轮和封面取色面板的自适应定位，弹层会贴近触发按钮并限制在当前窗口内，降低不同分辨率下错位或越界的概率。
- 修复背景颜色状态混淆问题：纯黑色现在代表真正的黑色背景，封面渐变改为独立模式，控制台会明确显示“封面渐变”。
- 保留并优化根据专辑封面生成背景渐变的功能，避免点击默认时才触发、左侧色块却显示黑色的误导。

## v1.0.2

- Add collect-to-playlist and play-next actions to artist detail songs.
- Publish quick patches for `1.0.1 -> 1.0.2` and `1.0.0 -> 1.0.2`, plus a full installer for cross-version upgrades.

## v1.0.1

- Smooth Emily visual loading and track-change transitions.
- Remove the forced loading-state jump, shorten the Emily cover color mix, and fade cover depth in gradually.
- Publish a `1.0.0 -> 1.0.1` quick patch so installed users can receive an update prompt.

## v1.0.0

- 调整播放器控制台显隐规则：播放、切歌、天气电台开播不再主动弹出底部控制台；只有底部手柄/热区唤出时显示，鼠标移出热区后快速收起。
- 修复播放器控制台进度条不随播放推进的问题：进度条和时间显示现在会优先使用真实音频时长，并在浏览器暂未返回 duration 时使用歌曲 metadata 兜底。
- 修复网易云 / QQ 扫码成功但登录态不落地的问题：网易云不再因资料接口短暂无 profile 立刻清空 cookie，QQ 登录支持新式 `psrf_*` / `wx*` token。
- 修复播放/暂停按钮手动恢复播放失效：手动点击路径现在会在用户点击同步栈内先调用 `audio.play()`，再恢复音频分析器，避免错过浏览器用户激活窗口。
- 修复播放准备阶段的栈溢出会拖死控制台的问题：歌词预置、封面加载、喜欢状态、Home 状态、listen session 和 beatmap / DJ 视觉预热均改为隔离执行，任何非音频链路异常不再阻断真实切歌。
- `playQueueAt` 增加播放阶段日志；若后续仍出现异常，控制台会标明 `source-url`、`visual-prep`、`audio-start` 等阶段，界面不再直接弹出 `Maximum call stack size exceeded`。
- 单曲循环的 `ended` 回调改为异步再入，避免浏览器在音频结束事件中同步重进 `playQueueAt` 引发递归风险。
- 修复天气电台 / 歌单播放链路的控制台递归风险：不再运行时重写播放、上一首、下一首按钮的 `onclick`，避免 `Maximum call stack size exceeded`。
- 切歌开始时立即刷新队列高亮和迷你队列计数；即使浏览器拦截自动播放，标题、时长、队列当前项也保持同步。
- Home 天气电台主按钮和天气卡片统一到同一启动入口，并增加启动 busy 锁，避免重复点击并发开播。
- 修复右键唤起 3D 歌单架时误唤出播放器控制台：歌单架打开期间会硬隐藏底部控制台，并阻止热区/播放态 reveal。

- 隔离 3D 歌单架刷新/关闭异常：歌单 API 成功后不再因为 shelf 重建或 3D 详情列表绘制失败而误报“歌单加载失败”。
- 天气电台、歌单、播客、每日推荐和 3D 详情播放入口统一使用安全队列刷新；队列写入后播放器控制台会恢复可点击，不再被 UI 渲染异常拖死。
- 恢复歌单 / 天气电台自动开播为非 manual 路径，并将 `playQueueAt` 前置 UI 阶段纳入兜底，避免队列标题已变但实际音频和上下一首按钮停在旧状态。
- 天气电台音乐来源收窄为网易云搜索，并取消入队前批量播放 URL 探测，避免点击入口时请求堆积造成卡死。
- 天气电台前端复用正在进行的天气加载请求，避免 Home 后台预加载和手动启动同时打到后端。
- 自动播放被系统拦截时，播放器控制台保持可点击并提示手动继续；真正加载失败的队列项会自动跳到下一首。
- 手动下一首 / 上一首现在一定切换实际音频；单曲循环只在自然播完时重复当前曲。
- 切歌开始时立即暂停旧音频，避免出现歌词和 UI 已切走但旧歌还在播的错位。
- 修复天气电台城市经纬度缺失时落到 `(0,0)` 的问题，并在 Open-Meteo 超时/失败时返回临时电台队列。
- 歌单曲目加载增加 `playlist_track_all -> playlist_detail` 降级，减少歌单加载失败。
- 播放队列写入后强制恢复底部控制台可交互状态，避免天气电台或歌单开播后控制台残留不可点击。
- 启动页退出后补 Home 恢复安全网，避免首页隐藏在空场背景后。

- 发布 Mineradio 首个正式版本，GitHub 主页和安装包版本统一为 `1.0.0`。
- 首页正式版包含天气电台、每日推荐、私人电台、继续听、听歌画像和我的歌单入口。
- 天气电台接入 Open-Meteo，并优先混入每日推荐和私人推荐曲库，过滤 AI / 白噪音 / 雨声助眠等低质结果。
- 修复窗口模式下主页 6 张主卡片在紧凑尺寸中过早堆叠、挤出首屏的问题。
- 保持启动后 Wallpaper 银河背景干净显示，播放后切换到 Emily / 默认播放态视觉。

## v0.9.13

- 开场动画升级为 WebGL 光流线场，融合 `ShipSwiftAnimatedLoop` 的 RGB 分通道、Warp 流动和高亮线场质感。
- 移除刻意的环形/花瓣式爆点，改为更自然的斜向流线相位变化，让启动过程更帅气但不突兀。
- 开场动画播放完成后不再自动进入主页，会停留在“点击进入”状态；点击任意位置或按 Enter/空格后进入 Home。
- 保留 2D canvas fallback，WebGL 不可用时仍能显示启动页。
- 生成 `0.9.12 -> 0.9.13` 快速补丁，用于已安装用户轻量更新。

## v0.9.9

- 统一当前版本号为 `0.9.9`
- 接入 GitHub Releases 更新检测配置
- 增加更新弹窗与更新下载任务接口
- 增加 QQ 音乐与网易云音乐双平台体验方向
- 优化电影镜头节奏分析与 DJ 视觉模式
- 增加自定义封面、自定义歌词、歌词布局和视觉控制相关能力

## 说明

这是首次公开发布前的整理版本。更早版本属于本地迭代记录，暂不展开。
