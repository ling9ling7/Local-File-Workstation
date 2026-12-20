# Local File Workstation（本地文件处理工作站）

完全离线的跨平台文件处理软件，面向 **Windows** 和 **Android**。不联网、不上传、不注册账号。

Windows 版是**单个免安装 EXE**，双击即用；Android 版是单个 arm64 APK，SAF 文件选择。

## 功能

| 分类 | 能力 |
|---|---|
| 图片 | PNG/JPG/GIF/BMP/WebP/TIFF 互转、缩放、裁剪、旋转、镜像、JPG 质量、EXIF 查看与清理 |
| 音频 | MP3/WAV/FLAC/AAC/OGG/OPUS 互转、比特率、采样率、声道、音轨提取；网易云 NCM 解密（解密为原始格式 MP3/FLAC/M4A/WAV/OGG，或解密后再转码为 MP3/FLAC/WAV 等）；QQ/酷狗/酷我加密音乐解密（QQ QMC v1/v2 内嵌 EKey、酷狗 KGM/KGMA/VPR、酷我 KWM，仅解密为原始音频流，不转码） |
| 视频 | MP4/MKV/MOV/WebM/AVI 转换、分辨率、音轨提取、媒体信息 |
| PDF | 合并、提取页、拆分、旋转、重排序、文本提取、结构压缩 |
| 文档 | TXT/Markdown/HTML 互转、DOCX/EPUB 文本提取 |
| 压缩包 | ZIP/TAR/TGZ 创建与解压、清单查看 |
| 数据 | JSON/XML/CSV/TSV/YAML 解析与校验、编码检测 |
| 字体与工具 | 字体信息读取、MIME 签名识别、流式哈希（MD5/SHA1/SHA-256/BLAKE3）、工作流批处理 |

### Windows 右键菜单快速转换

在设置 →「资源管理器右键集成」点**重新注册**（会弹 Windows 管理员确认，点「是」）：

- 右键图片/音频/视频/文档/PDF/压缩包/数据文件 →「使用FileWorkstation转换格式」→ 子菜单直接点目标格式，**无窗口在当前目录生成** `原名_converted.目标格式`，重名自动编号（`_1`、`_2`…），不覆盖原文件；
- 子菜单最后一项「自定义…」打开快速转换窗口调参数；
- 直转默认质量拉满：图片 100、音频 320kbps、视频 CRF 10（近无损）。
- NCM 文件右键多一项「解密为原始格式（自动识别 MP3/FLAC 等）」，并提供 MP3/FLAC/WAV 转码目标；「原始格式」只解密、不转码，输出扩展名按内部真实格式自动确定。「转码」目标先解密再走 FFmpeg，NCM 直转默认 320kbps。**已注册过右键菜单的旧版本需在设置页重新注册一次**，`.ncm` 子菜单才会出现。
- QQ/酷狗/酷我加密音乐右键同样提供「解密为原始格式」：QQ musicex 无内嵌密钥与酷狗 KGG 文件明确报错、不假转。已注册过右键菜单的旧版本**需在设置页重新注册一次**，新扩展名（`.qmc*`/`.kgm`/`.kgma`/`.vpr`/`.kwm` 等）子菜单才会出现。

注册表只保存启动信息（命令指向当前 EXE 路径），随时可在设置里移除。移动或改名 EXE 后，回到设置页点重新注册更新路径。

## 发布物

| 平台 | 文件 | 说明 |
|---|---|---|
| Windows | `release/FileWorkstation.exe` | 单 EXE 便携版（约 88 MB，含内嵌 FFmpeg）。普通用户权限运行，也可放 U 盘。 |
| Android | `release/android/FileWorkstation-arm64.apk` | arm64 签名 APK |

便携模式：在 EXE 同目录建 `FileWorkstation_Data/` 保存设置与历史；无此目录时用系统应用数据目录。

## 引擎与许可证

全部离线集成，不在运行时下载任何组件。引擎版本登记见 `engines/manifests/`，完整审计见 [`ENGINE_LICENSE_AUDIT.md`](ENGINE_LICENSE_AUDIT.md)。

| 引擎 | 许可证 | 用途 |
|---|---|---|
| FFmpeg（BtbN LGPL 构建 n8.1） | LGPL | 音视频编解码。**无 libx264/libx265**（GPL 组件不入 LGPL 构建），H.264 走 libopenh264、AAC 走内置编码器，画质/速度弱于 x264，界面有标注 |
| image crate 0.25 | MIT / Apache-2.0 | 图片编解码 |
| ncm2mp3-core 0.3.2 | Apache-2.0 | NCM 纯解密（剥离加密层、输出原始音频流） |
| music-geshizhuanhuan (MIT 移植) | MIT | QQ/酷狗/酷我加密音乐纯解密（Rust 源码移植，静态链接） |
| lopdf 0.48 | MIT | PDF 结构处理 |
| zip/tar、serde_json、quick-xml、csv、serde_yaml 等 | MIT 等宽松许可 | 压缩包与数据格式 |

注意：仓库公开可不等于可自由分发——FFmpeg 必须用 LGPL 变体（`--disable-gpl --disable-nonfree`），不得替换为 GPL 构建。

## 已知限制

详见 [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md)，要点：

- HEIC/AVIF/SVG/ICO 图片不支持（需额外引擎，界面不挂入口）；RAR 不支持解压。
- 音频页 UI 只暴露比特率（采样率/声道引擎支持、界面未展开）。
- PDF 压缩只做结构层压缩，不重编码内嵌图片；扫描版 PDF 无文本层，文本提取会明确报错、不产生空文件。
- PNG 转 JPG 会丢透明通道（JPG 本身无 alpha）。
- NCM 只解密、不重写标签、不嵌入封面（V1）；内部格式嗅探未知（损坏或不支持的 NCM 变体）时明确报错并拒绝写出，不产生半成品文件。仅供个人合法购买音乐的解密存档。
- QQ/酷狗/酷我解密同为 V1：只解密、不重写标签、不嵌入封面（与 NCM 一致）。QQ 新版 musicex 无内嵌密钥时不支持联网取钥、明确报错拒绝写出；酷狗 KGG（v5）需客户端密钥库、本版不支持；酷我仅支持老版 KWM。

## 快速开始（使用者）

1. Windows：双击 `FileWorkstation.exe`。需要右键菜单时在设置里注册一次。
2. Android：安装 APK，从系统选择器里选文件，转换结果默认存到相册（外部 Pictures）。
3. 断网可用，全部处理在本地完成。

## 开发与构建

技术栈：Tauri 2 + Vue 3 + TypeScript + Rust workspace（crates：core / engine-manager / task-manager / storage / converters-* / workflow）。

```powershell
# 一键发布（可选 -SkipWindows / -SkipAndroid / -SkipTests）
.\scripts\release.ps1
```

脚本从环境变量取工具路径，本机默认值兜底。换机打包前设置：

| 变量 | 用途 |
|---|---|
| `CARGO_TARGET_DIR` | Rust 构建输出目录（默认 `D:/fw-target`） |
| `ANDROID_HOME` / `ANDROID_SDK_ROOT` | Android SDK |
| `ANDROID_NDK_HOME` | NDK（默认取 `ANDROID_HOME/ndk/29.0.14206865`） |
| `JAVA_HOME` | JDK 21 |

Android 构建前脚本会自动应用 `android-patches/` 下的手工补丁（状态栏安全区 + SAF 文件桥）到 Tauri 生成目录；签名用 `signing/` 下的材料，该目录已被 git 忽略，不得入发布包。

FFmpeg 引擎包在构建期由 `scripts/make-ffmpeg-bundle.ps1` 生成并嵌入 EXE（`src-tauri/resources/`，不入 git）。

## 相关文档

- [`FEATURE_TEST_MATRIX.md`](FEATURE_TEST_MATRIX.md) — 逐项功能的实现状态与实测证据
- [`ENGINE_LICENSE_AUDIT.md`](ENGINE_LICENSE_AUDIT.md) — 第三方引擎版本、来源与许可证
- [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md) — 已知问题与限制
- [`SECURITY_AUDIT.md`](SECURITY_AUDIT.md) / [`PERFORMANCE_REPORT.md`](PERFORMANCE_REPORT.md) — 审计与性能记录

## 许可证

本项目自有代码以 [MIT](LICENSE) 开源。随附的第三方引擎（FFmpeg 等）遵循各自许可证，见上方引擎表。
