# Player Land 播放岛预览

[音乐流光实录](preview/flow.mp4)使用本地合成的节奏音轨。可对照[音乐页](preview/flow-stage.png)、[收起的音乐岛](preview/flow-mini.png)和[展开的音乐岛](preview/flow-card.png)。

双击 [KTP-Island.exe](KTP-Island/KTP-Island.exe) 试用。详见[使用说明](KTP-Island/README.md)、[首页](preview/home.png)、[媒体列表](preview/library.png)、[文件夹菜单](preview/folders.png)、[实际播放录屏](preview/island.mp4)、[播放顺序切换](preview/play-order.mp4)、[进度胶囊](preview/paused.png)、[窄窗口](preview/small-capsule.png)、[展开状态](preview/expanded.png)、[视频信息](preview/file-info.png)、[返回最近播放](preview/returned.png)和[外观设置](preview/appearance.png)。

## 构建

在本项目已经配置好 Rust GNU、Rune 和 mpv 的 Windows x64 工作区里，从此目录运行 `./build.ps1 -Test -Package`。脚本使用上一级的 `.build` 编译缓存与工具链、`crates/ktp-core` 播放内核及 `assets` 图标，界面字体直接跟随系统默认界面字体；产物位于此目录下的 `KTP-Island` 和 `KTP-Island-Windows-x64.zip`。预览版使用独立 Cargo 工作区、可执行文件名和设置文件。

## 实现

- `src/ui/music.rs` 负责[音乐播放页](preview/native-music-page.png)、[窄窗口](preview/native-music-narrow.png)和[无歌词布局](preview/native-music-album.png)。[18 秒实录](preview/music.mp4)使用静音音轨，展示逐行跟随、播放岛显隐和歌词过渡。歌词按播放时钟定位，正文和同时间戳的译文一起测量与滚动。
- `src/ui/music_island.rs` 绘制[音乐胶囊](preview/native-audio-island-short.png)和[展开后的音乐岛](preview/native-audio-island-hover.png)。[悬停音量条](preview/native-audio-island-volume.png)和视频播放栏共用填充动画与收起计时，调音量时仍然可以查看歌曲进度。
- `src/island.rs` 处理鼠标靠近、隐藏态防微抖唤醒、静默轻反馈（不惊动顶栏）、延迟收起、菜单和拖动期间的保持、滚轮调音量与进度条上拉精调状态。
- `src/ui/home.rs` 和 `src/library.rs` 管理最近播放、关联目录和音视频列表。`src/covers.rs` 按路径和播放时间缓存可见行的缩略图，最多保留 64 项。看过的视频通过 `ktp_core::read_video_frame` 在后台从上次播放位置取帧。未播放的视频和音频优先读取内嵌封面，缺少封面的视频从 12% 处取帧。
- `src/ui/transport.rs` 和 `src/ui/motion_icons.rs` 负责播放栏与胶囊。播放和暂停图形可以连续切换，音量声波、跳转箭头和倍速指针随实际操作变化。胶囊保留文件名后缀，进度从顶部中央沿轮廓顺时针绘制。展开时，控制栏上方的同一颗胶囊内有两个点击区域。片名返回「最近播放」，右侧的 ⌃ 展开媒体信息。返回时复用最后一帧 GPU 画面淡出，列表在缩略图解码期间继续显示该帧。
- 首页的[列表搜索](preview/home-search.png)按文件名和扩展名筛选当前来源，点击结果或按回车后仍使用完整的播放队列。
- `src/ui/appearance.rs` 与 `src/settings.rs` 实现选项界面、系统偏好与配置读写。播放时，播放器在画面内显示[设置弹窗](preview/settings-playback.png)。窗口缩窄后改用[横向分类栏](preview/settings-window-small.png)。
- `src/video/sampler.rs` 从 libmpv 绘制后的 D3D11 纹理取样，每 120 毫秒最多一次。按 16 × 9 分区分别复制 4 × 4 像素，再非阻塞地读回共 9 KiB。关闭跟随模式后停止采样。
- `src/palette.rs` 用 OKLab 提取视频和封面的主色。播放岛共用背景模糊、着色和边缘高光。取色来源是显示用 BGRA8 纹理，未实现独立的 HDR 输出管线。
- `../crates/ktp-core/src/meter.rs` 在均衡器后取样，`src/ui/light.rs` 平滑频段变化，`src/ui/flow.wgsl` 绘制音乐页和音乐岛的流光。关闭界面动效会移除分析滤镜。
- 首页与关于页共用 `../assets/player-land.svg`。修改后在本目录执行 `cargo run --release --example icon` 可重新生成 Windows 应用和安装程序使用的多尺寸图标。

原生界面与播放测试由 `playback-test` 特性启用，运行时使用 `--test-playback` 和 `KTP_TEST_CLIP` 本地片源。测试会写入 `QA`。追加 `KTP_TEST_FOLDER` 可用包含封面或视频的测试目录检查列表、下拉菜单和窄屏。额外设置 `KTP_ISLAND_DEMO=1` 可用 FFmpeg 录制应用自身帧到 `preview/island.mp4`，请使用长度至少 19 秒的测试片。便携版不包含测试功能或演示视频。
