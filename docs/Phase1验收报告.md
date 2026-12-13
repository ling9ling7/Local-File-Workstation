# Phase 1 验收报告（本地文件处理工作站）

## 1. 环境（实测）

| 组件 | 版本/位置 |
|---|---|
| Rust | 1.100.1 stable-x86_64-pc-windows-msvc（`C:\Users\85909\.cargo`） |
| MSVC 链接器 | VS 2026 Community 18.13，MSVC 14.52.37025，`D:\Visual Studio Installer` |
| Windows SDK | 10.0.28000 / 10.0.26100（`D:\Windows Kits\10`） |
| Node | v24.20.0，前端 Vue 3.5 + Vite 8 + Pinia + Vue Router |
| Android SDK | `D:\android-sdk`（platforms 35/37，build-tools 37，NDK 29.0.14206865），JDK 21 |
| Rust Android targets | aarch64-linux-android、armv7-linux-androideabi、x86_64-linux-android、i686-linux-android |

## 2. 已完成（均构建/测试验证）

- Tauri 2 + Vue3/TS/Vite/Pinia/Router 空壳可构建；`npm run build` ✅、`cargo check` ✅
- Rust Workspace 九成员：core/error/storage/file-detection/engine-manager/task-manager/workflow/converters-image/src-tauri ✅
- 文件识别：签名优先 + 扩展名兜底 + MIME/分类/依据/可信度，4 个单测 ✅
- SQLite：bundled（rusqlite 0.39），`PRAGMA user_version` 迁移，任务书 6 表全建，3 个单测 ✅
- 任务管理：created/queued/running/completed/failed/cancelled，取消/重试/并发配置，4 个单测 ✅
- 引擎接口 `EngineAdapter`（init 经 probe / 能力查询 / 输入校验 / 参数校验 / 执行进度 / 取消 / 版本 / 输出校验）+ `CapabilityRegistry` ✅
- **首个真实引擎 `image` 0.25.10**：PNG/JPG/GIF/BMP/WebP/TIFF 转换、缩放、质量、信息查看，4 个真实文件测试 ✅（非 Mock）
- Workflow：定义/步骤模型 + 默认五段管线（识别→元数据→转换→验证→报告），1 个单测 ✅
- UI：工作台九分类 + 搜索、分类页（未实现工具标状态）、图片工具页（真实选择/识别/转换）、任务中心、设置页 ✅ 前端构建通过
- 平台数据目录：便携模式（EXE 同目录 `FileWorkstation_Data/`）/独立模式（AppData）自动切换 ✅
- Windows 单 EXE：`release/FileWorkstation.exe`（12MB）构建并双模式启动冒烟 ✅
- Android 工程：`tauri android init` 生成，Kotlin SAF 插件骨架 ✅（APK 构建见本报告末）

## 3. 引擎与许可证

见 `docs/引擎清单.md` 与 `engines/manifests/`：
- image / rusqlite：MIT 系静态链接，可随单 EXE/APK 分发（附声明）。
- FFmpeg 仅登记未集成：后续必须 LGPL-only 构建（`--disable-gpl --disable-nonfree`）+ SHA-256 登记后才能随包。
- LibreOffice 体积过大，不可能合理进单 EXE；RAR 默认不集成（许可证）。

## 4. 单 EXE 方案验证

- Tauri 前端资源嵌入：构建后 Tauri 将 `dist` 嵌入单 exe，无外部资源文件依赖 ✅
- image/SQLite 为静态链接，无需单独安装引擎 ✅
- 不写注册表、不用管理员、不用系统 PATH 里的 FFmpeg ✅
- 便携/独立双数据模式均实测启动 ✅
- 本地构建同时也产出了 MSI/NSIS（Tauri 默认 bundles），但**任务书交付形态是单 exe**，`release/` 只放 `FileWorkstation.exe`，用户双击即用。
- 残余依赖说明：WebView2 Runtime 为 Windows 系统组件（本机已有 158/159）。干净机器验收时若系统组件缺失属系统前置问题，报告中明确，不以联网下载引擎方式解决；后续可评估 FixedVersion 嵌入（体积大，作为可选方案）。

## 5. 数据库结构

`crates/storage/src/lib.rs` MIGRATIONS：
conversion_tasks、conversion_history、app_settings、engine_registry、workflow_definitions、workflow_steps（+索引）。迁移用 `user_version`，当前 v1。

## 6. 测试汇总

- `cargo test --workspace`：17 passed / 0 failed
- `npm run build`（vue-tsc + vite）：通过
- Windows release：`npx tauri build` 成功，EXE 12MB
- Android：构建成功 ✅ `release/android/FileWorkstation-arm64.apk`（13MB，含 `lib/arm64-v8a/libfileworkstation_lib.so` 11.7MB）。构建链打通历经 5 次：① 中文路径经 NDK clang→lld 被 GBK 转码损坏 → `CARGO_TARGET_DIR=D:\fw-target`；② Gradle 9.9.2 发行包下载被 FlClash TUN 挂死 → curl 续传喂完整 zip；③ Maven TLS 被 TUN 随机掐断 → 阿里云镜像；④ AGP 非 ASCII 路径拦截 → `android.overridePathCheck=true`。APK 为 unsigned（本地验证用），正式分发需签名。
- Windows UI 截图验收：PrintWindow 抓取 `FileWorkstation.exe` 窗口（1115×797），OCR 识别到侧边栏/工作台/九分类卡片与状态标记，界面真实渲染 ✅

## 7. 已知问题 / 未完成（Phase 2）

1. FFmpeg 未集成，音视频工具显示「引擎待接入」。
2. Android SAF 完整选择器回调 + 真机读写未验证（骨架已落）。
3. 数据/文档/PDF/压缩/字体工具为状态占位，未伪装可用。
4. 图片高级功能（压缩质量曲线、EXIF 清理、裁剪）为规划。
5. 干净 Windows 机器验收未做（缺第二台机器条件），本机已验证不依赖系统 FFmpeg/PATH。

## 8. 构建命令

```powershell
npm install; npm run build
cargo test --workspace
npx tauri build          # 产物 target/release/fileworkstation.exe → 拷为 release/FileWorkstation.exe
npx tauri android build --target aarch64   # 需 ANDROID_HOME=D:\android-sdk
```

---

# Phase 2 增补（2026-12-13）

## 新增真实能力（均有测试）
- 哈希：MD5/SHA-1/SHA-256/SHA-512/BLAKE3 流式，标准向量测试 ✅（fw-hash-tool）
- 图片：旋转 0/90/180/270、水平镜像、裁剪（越界报错）、缩放、质量 ✅（fw-converters-image 5 测试）
- 音视频：FFmpeg BtbN LGPL 构建（SHA-256 `d7252c38…` 与官方 checksums 一致），WAV→MP3 / testsrc→MP4(libopenh264) 真实转码 + ffprobe 校验 ✅；LGPL 无 libx264，UI 如实标注，传 libx264 参数直接拒绝 ✅
- PDF：lopdf 信息/合并/按页提取/逐页拆分 ✅（合并须新建 Pages/Catalog 编号避 xref 撞号，已修复）

## 测试
- `cargo test --workspace`：**24 passed / 0 failed**

## 随包说明（FFmpeg）
- 二进制在 `engines/windows/extracted/`（78MB zip 已校验，不入 git），运行时由 Adapter 按 `FW_FFMPEG_DIR` 或相对路径定位，**不联网下载、不依赖系统 PATH 的 ffmpeg**。
- 单 EXE 全量内嵌 180MB 的瘦身（裁剪编解码器）列 Phase 4；本机版直接双击 `release/FileWorkstation.exe`（与 engines 同仓）即可用音视频。

---

# Phase 3 增补（2026-12-13）

## 新增真实能力（均有测试）
- 数据：JSON/XML/CSV/TSV/YAML 互转 + 校验格式化（yaml_serde/quick-xml/csv）✅
- 压缩：ZIP/TAR/TAR.GZ 创建/查看/解压；路径穿越、链接逃逸、容量三重防护 ✅（恶意 `../` 条目实测被拒）
- 字体：TTF/OTF/TTC 真解析（家族名/字形数）；WOFF/WOFF2 仅格式识别 ✅
- 文档：MD↔HTML↔TXT、DOCX/EPUB 文本提取 ✅（DOC/XLS/PPT 明确不支持，需 LibreOffice）
- 工作流：识别→SHA256→转换(按分类分发六引擎)→校验→报告；批量同规则，单失败不阻断 ✅

## 测试与产物
- `cargo test --workspace`：**35 passed / 0 failed**
- `release/FileWorkstation.exe` 16MB（SHA `8d03a57b…`），启动冒烟通过
- `release/android/FileWorkstation-arm64.apk` 18MB（SHA `357ebf40…`）

## 引擎登记
新增 `engines/manifests/phase3.toml`（yaml_serde/quick-xml/csv/zip/tar/ttf-parser/pulldown-cmark/htmd，均为 MIT 系纯 Rust 静态链接）。

---

# Phase 4 增补（2026-12-13）

## FFmpeg 随单 EXE（任务书 4.2 落地）
- 瘦身集：ffmpeg+ffprobe+7 dll = 161MB，zip 压后 67MB（SHA-256 见 resources 清单，整包与 BtbN checksums 核对一致），剔除 ffplay 等闲置。
- 机制：zip 经 build.rs include 嵌入 EXE；首启校验 SHA-256 后解压到数据目录 `ffmpeg-bin/`，复用不重解压；损坏明确报错提示重取完整包，**不联网下载**。
- 单 EXE 体积约 83MB（16MB 应用 + 67MB 资源）。

## APK 签名
- 本地 keystore `signing/release.keystore`（alias fileworkstation，RSA 2048，10 年，**不入 git**，密码文件同理；请自行备份）。
- `scripts/sign-android.ps1` 用 apksigner 签名，verify 显示 v2+v3 通过。

## 任务恢复与错误报告
- 启动时 running/queued → created（不自动重跑），任务中心可重试；错误报告一键导出 JSON。

## 性能复核
- 哈希/识别/解压/打包全部分块流式（64KB/512B/限额读/io::copy）；数据转换 64MB 上限拦截。

## 测试
- `cargo test --workspace`：**37 passed / 0 failed**

## Phase 4 最终产物（2026-12-13）
- `release/FileWorkstation.exe`：83MB（含嵌入 FFmpeg 瘦身包 67MB），SHA `a53f55bd…`，隔离目录首启自动解压并真转码通过（mp3 1s）。
- `release/android/FileWorkstation-arm64.apk`：18MB（arm64 .so 16.6MB，**已签名** v2+v3），SHA `fcc5a6e2…`。build.rs 按目标平台门控：Android 不再嵌入无用的 Win FFmpeg 包。
- 备份提醒：`signing/release.keystore` + 密码文件不入 git，请自行备份；丢失后无法用同一密钥更新安装。
