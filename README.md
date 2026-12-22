<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/banner-night.svg">
  <img src="docs/banner-day.svg" width="100%" alt="Player Land · 一座播放岛，装下电影与音乐。">
</picture>

<div align="center">

**Player Land** 是一款用 Rust 编写的 Windows 开源影音播放器。

看电影时，进度沿播放岛的边缘走。听歌时，最小化窗口，把同步歌词留在桌面上。

[![Release](https://img.shields.io/github/v/release/zhangyuzhangyu233/Player-Land?style=flat-square&color=21b49b)](https://github.com/zhangyuzhangyu233/Player-Land/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%20x64-0078D4?style=flat-square)](https://github.com/zhangyuzhangyu233/Player-Land/releases)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust%20%2B%20Rune%20%2B%20libmpv-orange?style=flat-square)](https://github.com/zhangyuzhangyu233/Player-Land)
[![License: Apache-Not-Claude 2.0](https://img.shields.io/badge/license-Apache--Not--Claude%202.0-blue?style=flat-square)](LICENSE)

[下载安装包](https://github.com/zhangyuzhangyu233/Player-Land/releases/latest) · [截图预览](#界面预览) · [为什么选 Player Land](#为什么选择-player-land) · [从源码构建](#从源码构建)

</div>

---

## 界面预览

<p align="center">
  <img src="docs/screenshots/playing-island.jpg" width="92%" alt="播放态灵动岛与顺时针进度环" /><br/>
  <sub>收起态「灵动播放岛」：播放状态图标、文件名与时间一体化胶囊，四周顺时针描绘实时进度，几乎不遮挡画面</sub>
</p>

| 展开态控制坞（随画面自适应取色） | 极简水滴分体画中画 |
| :---: | :---: |
| <img src="docs/screenshots/expanded-dock.jpg" alt="展开态控制坞与液体音量条" /> | <img src="docs/screenshots/pip-split.jpg" alt="分体水滴画中画" /> |

| 黑胶唱片 + 动态同步歌词音乐页 | 10 段实时均衡器（支持三级作用域） |
| :---: | :---: |
| <img src="docs/screenshots/music-page.jpg" alt="音乐播放页与动态歌词" /> | <img src="docs/screenshots/equalizer-panel.jpg" alt="10 段实时均衡器" /> |

<p align="center">
  <img src="docs/screenshots/audio-island.png" width="58%" alt="桌面悬浮灵动音乐岛" /><br/>
  <sub>音乐最小化后自动路由为桌面悬浮「灵动音乐岛」：动态旋转黑胶唱片、滚动歌词与悬停展开控制</sub>
</p>

| 浅色欢迎页 | 深色欢迎页 | 设置与关于 |
| :---: | :---: | :---: |
| <img src="docs/screenshots/welcome-light.jpg" alt="浅色欢迎页" /> | <img src="docs/screenshots/welcome-dark.jpg" alt="深色欢迎页" /> | <img src="docs/screenshots/settings-about.jpg" alt="设置与关于页面" /> |

---

## 为什么选择 Player Land？

市面上的老牌播放器（如 PotPlayer）功能堆叠多年但交互陈旧、右键菜单层级极深、默认皮肤厚重；系统自带的 Windows 媒体播放器则启动偏慢、格式与高码率 4K 兼容和操控体验都较为克制。**Player Land** 从零围绕两个核心目标打造：

### 1. 同源视频（尤其是 4K）更快的加载与起播速度

- **纯原生零壳层开销**：界面完全由 **Rust + Rune GPU UI** 原生绘制，不含任何 Electron / WebView2 / CEF 运行时，双击即开、内存克制。
- **D3D11 → D3D12 零拷贝共享纹理**：解码内核基于 **libmpv + D3D11VA 硬件解码**，视频帧通过共享纹理直接交给 Rune 的 Direct3D 12 管线合成，减少不必要的 CPU 回读与冗余转场开销。
- **实测体验对比**：在同一台 Windows 设备上打开同样的本地视频（尤其是 **4K HEVC / H.264 高码率片源**）时，**Player Land 的加载与首帧出画速度明显快于 PotPlayer，更远快于 Windows 媒体播放器**（具体耗时随磁盘速度、片源编码与显卡驱动而异）。
- **静默节能**：视频或音频暂停时 UI 自动进入 **0 空闲重绘** 状态，不白白占用 GPU。

### 2. 更现代、更克制的交互体验

- **标志性「灵动播放岛」**：
  - **收起态**是居中的磨砂玻璃胶囊，左侧状态图标、中间精简片名、右侧时间，**进度沿胶囊轮廓从 12 点钟顺时针推进**。
  - **展开态**平滑弹簧形变为完整控制坞，所有按键、悬停底板与动态图标（播放/暂停连续变形、音量声波、快进快退脉冲、播放顺序图标）连贯响应。
  - **轻反馈原地呈现**：调音量（带 iOS 式拉满/拉到底回弹拉伸）、快进快退、切换倍速/顺序/片源、暂停/播放全部直接融合在同一颗岛上，杜绝画面里堆砌多个重复弹窗。
- **画面自适应取色**：自动从当前画面或专辑封面提取主色（OKLab 空间），平滑驱动播放岛高亮色与音乐页环境流光。
- **双轨最小化悬浮体验**：最小化时**视频自动路由为分体水滴画中画**（不挡画面、保留边缘细进度线），**音频自动路由为桌面悬浮灵动音乐岛**（圆形黑胶旋转 + 逐行滚动歌词 + 边缘自适应展开）。
- **精细操控细节**：拖动进度条向上拉动即可进入 `0.5× / 0.25× / 0.1×` 精调模式；音乐页支持直接**顺/逆时针拖动唱片**调节时间轴。

### 直观对比

| 维度 | Player Land | PotPlayer | Windows 媒体播放器 |
| --- | --- | --- | --- |
| UI 架构 | 原生 Rust + Rune（GPU 渲染） | 传统 Win32 界面 + 皮肤引擎 | WinUI / 系统组件栈 |
| 4K 同源视频加载 | **极快**（直连 libmpv + 共享纹理） | 较快，受插件与初始化配置影响 | 偏慢，依赖系统解码扩展 |
| 交互与视觉 | 灵动播放岛、零重复元素、现代磨砂玻璃 | 功能极全但菜单深、默认观感陈旧 | 简洁但功能与操控偏基础 |
| 画中画 / 悬浮 | 分体水滴画中画 + 悬浮灵动音乐岛 | 需手动置顶与调整无边框窗口 | 基础迷你窗口 |
| 音乐与歌词 | 黑胶唱片、动态歌词（LRCLIB）、拖拽唱片 | 需额外配置或插件 | 无同步歌词与黑胶交互 |
| 均衡器 | 10 段实时 EQ（全局 / 播放列表 / 单文件）+ 预设池导入 | 内置均衡器（配置分散） | 基础均衡器 |
| 广告 / 弹窗 | **无** | 需注意安装与更新渠道 | 无 |

---

## 核心功能

- **多格式影音内核**：基于 `libmpv`，内置常用解封装、字幕渲染与硬件解码（D3D11VA），无需额外安装解码包或商店扩展；自动拦截误拖入的压缩包等非媒体文件。
- **灵动播放岛 & 自适应控制坞**：收起态进度环、展开态工具组、音量液态填充与边界回弹、进度条上拉精调、静默快捷键唤醒（不惊动顶栏）。
- **播放列表与媒体库**：支持类似「项目」结构的自定义播放列表（可添加文件夹、文件或链接），最近播放自动取帧缓存封面，列表实时搜索。
- **音乐专属模式**：Apple Music 灵感滚动歌词（支持本地 LRC 与 LRCLIB 自动匹配缓存）、黑胶旋转与拖动调进度、随封面取色的克制环境光效。
- **10 段实时均衡器**：支持**全局 / 按播放列表 / 按单文件**三级作用域，自带防破音前级；内置预设池支持保存自定义预设、本地文件导入与兼容 AutoEQ / EqualizerAPO 格式。
- **高频操控齐全**：上一个 / 下一个、顺序 / 列表循环 / 单集循环 / 随机、A-B 区间循环、逐帧前后步进、画面 90° 旋转、画中画 / 灵动音乐岛一键切换。
- **完整设置页与搜索**：支持子项级即时搜索、浅色 / 深色 / 跟随系统、字号缩放、材质与动效开关、应用内检查更新与下载重启。

---

## 安装与使用

前往 [**GitHub Releases**](https://github.com/zhangyuzhangyu233/Player-Land/releases/latest) 下载：

- **安装包（推荐）**：`PlayerLand-0.1.0-Windows-x64-Setup.exe` — 原生 Win32 安装向导，支持自定义路径、桌面与开始菜单快捷方式及标准卸载。
- **便携版**：`PlayerLand-0.1.0-Windows-x64-Portable.zip` — 解压即用，保留 `KTP-Island.exe` 与 `libmpv-2.dll` 在同一目录即可。

> 启动后可将视频、音频或文件夹直接拖入窗口播放，或按 `Ctrl+O` 打开文件、`F2` 打开设置、`F1` 查看完整快捷键列表。

### 常用快捷键

| 操作 | 快捷键 |
| --- | --- |
| 播放 / 暂停 | `空格` |
| 快退 / 快进 | `←` / `→`（可在设置中调整步长） |
| 逐帧后退 / 前进 | `,` / `.` |
| 上一个 / 下一个 | `PageUp` / `PageDown` 或 `Shift+←/→` |
| 切换播放顺序 | `L` |
| A-B 区间循环 | `A` |
| 画面旋转 90° | `R` |
| 调节音量 / 静音 | 滚轮 / `↑` `↓` / `M` |
| 减速 / 加速 / 恢复 1.0× | `[` / `]` / `\` |
| 画中画 / 灵动音乐岛 | `P` |
| 字幕与音轨 / 均衡器 / 播放信息 | `S` / `E` / `I` |
| 全屏 / 显示或隐藏控制栏 | `F` 或双击画面 / 单击画面 |
| 打开文件 / 返回首页 / 设置 / 帮助 | `Ctrl+O` / `Ctrl+W` / `F2` / `F1` |

---

## 项目结构

```text
├── IslandPreview/          # Player Land 主桌面应用（Rust + Rune GPU UI）
│   ├── src/
│   │   ├── ui/             # 播放岛、音乐页、音乐岛、画中画、均衡器、设置页、首页与更新岛
│   │   ├── video/          # D3D11 / D3D12 共享纹理视频渲染与画面取色采样
│   │   ├── eq_store.rs     # 10 段均衡器预设池与作用域存储
│   │   ├── lyrics.rs       # 本地 LRC 解析与 LRCLIB 在线歌词缓存
│   │   ├── updater.rs      # 应用内更新检查、校验下载与自动重启
│   │   └── library.rs      # 播放列表、最近播放与严格媒体文件识别
│   └── installer/          # 原生零依赖 Rust Win32 安装向导
├── crates/ktp-core/        # 独立播放内核（libmpv 封装、FFmpeg 均衡器与频谱分析）
├── assets/                 # Player Land 图标（SVG / ICO）与 Windows 资源文件
├── tools/                  # 构建脚本、依赖清单与第三方许可声明
└── docs/screenshots/       # README 展示截图
```

---

## 从源码构建

环境要求：**Windows x64**、PowerShell 7、支持 zstd/7z 的 `tar.exe`（无需手动安装 Visual Studio、FFmpeg 或系统解码包）。

1. 首次准备工具链与依赖（下载并校验 SHA-256 至 `.build/`）：
   ```powershell
   ./tools/build.ps1
   ```
2. 构建并测试 **Player Land** 桌面端：
   ```powershell
   ./IslandPreview/build.ps1 -Test -Package
   ```
3. 封装单文件 Windows 安装包与便携版 ZIP：
   ```powershell
   ./IslandPreview/build-installer.ps1 -SkipBuild
   ```

> **提示**：更新 `assets/player-land.svg` 后，可在 `IslandPreview` 目录下执行 `cargo run --release --example icon` 重新生成多尺寸 `assets/ktp.ico`。

---

## 开源许可与致谢

- Player Land 自身源代码采用 [**Apache-Not-Claude License 2.0**](LICENSE)（基于 Apache License 2.0，附加 **第 10 条 No-Claude 条款**：禁止使用 Anthropic 的 Claude 模型及 Claude Code 等相关工具编写、修改、贡献或训练本项目的代码与衍生作品；Copyright © 2026 **Kennie**）。
- Windows 发布包中随附的 `libmpv-2.dll` 等第三方组件遵循其上游协议（包括 **GPL** / **LGPL** 等），完整许可文本随发布包置于 `Notices/` 目录与本仓库 [tools/notices/](tools/notices/)。
- 感谢以下优秀开源项目与团队：
  - **特别鸣谢 [Anomaly](https://github.com/anomalyco)（[OpenCode](https://github.com/anomalyco/opencode)）团队**：衷心感谢他们开源并持续打磨 [Rune](https://github.com/anomalyco/rune) 原生跨平台 GPU 界面框架，没有他们的出色工作，就没有 Player Land 流畅灵动的交互与渲染体验。
  - [mpv / libmpv](https://github.com/mpv-player/mpv) 与 [mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake) — 音视频解封装、硬件解码与字幕内核
  - [FFmpeg](https://ffmpeg.org/) (`libavfilter`) — 10 段双二阶均衡器与防破音前级音频管线
  - [LRCLIB](https://lrclib.net/) — 开放同步歌词数据源
  - [AutoEQ](https://github.com/jaakkopasanen/AutoEq) / EqualizerAPO — 兼容预设导入格式

---

<div align="center">
  Made with care by <a href="https://github.com/zhangyuzhangyu233"><b>Kennie</b></a>
</div>
