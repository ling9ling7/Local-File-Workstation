# 已知问题（Phase 5 审计确认，修复前状态）

## P1 — 阻断 Release Candidate
1. **Android SAF 未接线**：`FileAccessPlugin.kt` 未注册到 MainActivity，前端走 dialog 适配；真机安装/启动/SAF 读写/后台恢复/多 ABI 全部未验证（本机无设备）。RC 前需：在有设备/模拟器的环境完成动态验收，或明确降级发布 Android 为「受限版」并在应用内标注。
2. **干净环境未验证**：Windows 单 EXE 未在无开发环境、无 WebView2 的干净机验证；U 盘（FAT32）运行未测。当前证据为本机隔离目录（已有 WebView2 与 VC++ 环境）。

## P2 — RC 前建议修复（不阻断内测）
1. 输出覆盖无保护：output==input 或目标已存在时无拒绝/确认，易误毁原文件。
2. Tauri CSP 为 null：应设最小策略（纵深防御）。
3. `cargo clippy` 有 1 个 error（fw-storage 假循环）+ 若干 warning，未达 CI 门禁标准。
4. 任务并发配置未真正调度（同步执行，前端顺序提交，大批量时界面等待）。
5. 字体名语言匹配：取首个同 ID 项，未优先用户语言标签。
6. `resources/licenses/` 为空：MIT/Apache 声明原文与 FFmpeg LGPL 全文/配置未落盘随包（清单元数据在 manifests）。
7. Android INTERNET 权限可移除（应用逻辑零联网，权限最小化）。
8. 磁盘空间不足无预检：写入失败走 io 错误落 failed，半成品输出需用户自行删除。

## P3 — 体验与文档
1. UI 标签不一致：图片分类把「裁剪」（已实现）与「元数据清理」（未实现）同条标注；「图片压缩（质量控制）」标开发中但 quality 已可用。
2. MediaToolView 未暴露采样率/声道/分辨率/CRF（引擎支持）。
3. 视频帧率调整不支持（Adapter 未映射）。
4. 转换完成后无「打开输出文件/定位」快捷入口；部分错误用 `alert()`。
5. 根 README 仍为脚手架模板；`crates/core` 为占位聚合 crate（与结构文档不完全一致）。
6. 无全局临时文件清理策略；PDF 文本提取/旋转/重排/压缩、DOC/XLS/PPT/ODT 完整转换、7Z/RAR、编码检测、字体转换均为未实现项（UI 已如实标注，不在「已知问题」之外另行承诺）。
7. ffmpeg stderr 点击率：长转码 stderr 行数大时逐行读是同步阻塞读（子进程 stderr 管道），极端日志量可能拖慢——实际转码日志量级小，列观察项。

## 环境限制（非缺陷，发布说明应声明）
- Windows 需 WebView2 Runtime（Win10 1803+/Win11 自带）；缺失时程序行为未验证（见 P1-2）。
- Android 仅 arm64-v8a；无 FFmpeg .so（音视频在 Android 为引擎缺失）。
- LGPL FFmpeg 无 libx264/libx265：H.264 质量弱于 x264（界面已标注）。

---

# Phase 5 修复后状态（2026-12-13 更新）

## 已修复（带测试）
- [x] P2-1 输出覆盖保护：同路径无条件拒绝 + 已存在需确认（allow_overwrite），fw-error 守卫测试通过，前端弹确认重试。
- [x] P2-2 CSP 最小策略已设；Android INTERNET 权限已移除（构建产物复核）。
- [x] P2-3 clippy 0 error（假循环改写 + 自动修复），剩余 warning 为风格项。
- [x] P2-4 并发落地：信号量限流（峰值 ≤ 上限实测）+ 图片/音视频命令改异步 spawn_blocking。
- [x] P2-5 字体名语言优先 zh-CN→zh-TW→en-US。
- [x] P2-6 licenses 原文落盘 resources/licenses/（含 FFmpeg LGPL 全文 + 构建配置 + SHA）。
- [x] P1-1（代码部分）SAF 桥接线：Kotlin FileAccessPlugin（copyToUri/uriToTemp 流式）+ Rust 插件注册，dex 实测含方法；**真机/模拟器交互仍未验证**（模拟器组件下载被本机网络通道卡住，未装成）——此项**未完全关闭**，见下。
- [x] P1-2（代码部分）WebView2 缺失时原生对话框提示并退出（不联网下载）；干净机实测仍无条件，声明保留。

## 仍未关闭（需外部条件）
- P1-1 真机验证：需真机或成功安装的模拟器跑通「选文件→转换→保存回 URI」全链路后才可关闭。
- P1-2 干净机验证：需一台无开发环境、无预装转码软件的 Windows 机（及无 WebView2 场景验证降级提示）后才可关闭。

## P3 残留（本轮未动，UI 体验类）
- 转换完成后「打开输出/定位」入口、视频帧率参数、文档完整转换等（同上文 P3 清单）。

## P1-1 真机验证更新（2026-12-13，NX769J / Android 16 已连 ADB）

- ✅ 安装签名 APK 成功、冷启成功（数据目录修复后 pid 正常驻留，此前 SIGABRT 已定位为 APK 内路径不可写并修复）
- ✅ SAF 选图全链路真机走通：Photopicker 选图 → content:// 经 Kotlin 桥拷临时文件 → 识别出 `fw_in_*` → 转换 → 保存对话框选 Download → 回拷落盘 `*_converted.jpg`（JPEG 64×48 产物已 pull 回验证）→ 任务 completed 落库、首页最近任务可见
- ✅ 中途发现并修复的真 bug：dialog 插件 Android 返回 `{files:[content://]}` 对象、前端 `String()` 转换错误 → 已在 `pick.ts` 统一归一；回拷文件名曾是临时名 → defaultOutput 改用原文件名
- ⚠️ 仍未逐项验（需人工点按的细分项）：大文件（>500MB）临时拷贝耗时、后台切前台任务状态、杀进程重启恢复、低端机型。核心链路已通，余项为回归抽查，不再阻断 RC 声明的「Android 可安装可用」结论，但发布说明保留「已在单台 Android 16 设备验证」口径。

---

# 2026-12-14 收口：砍 RAR + 补 EXIF/编码检测/PDF 能力

## 本轮已补齐（真实实现，带测试）
- **RAR**：界面入口彻底移除；`list_archive`/`extract_any` 对 `.rar`/`.7z` 明确拒绝（测试 `rar_and_7z_rejected_explicitly`）。
- **EXIF 查看与清理**：JPEG APP1 只读解析（厂商/型号/软件/拍摄时间/方向/EXIF 尺寸）；转 JPG/PNG 经像素重编码、输出不带 APP1（测试 `exif_view_and_clean_on_convert`）。
- **编码检测**：UTF-8 / UTF-8 BOM / UTF-16LE・BE（BOM 或无 BOM 启发式）/ UTF-32 BOM / 空文件（测试 `encoding_detection_cases`）。非 UTF-8 只报「疑似 GBK/Windows-936 等」，不臆测具体编码；>8 MiB 文件只检前 8 MiB 样本并注明已截断。
- **PDF**：页面旋转（全部/单页，0/90/180/270）、页面重排（完整排列校验，拍平页面树）、文本提取（全页 `.txt`，无文本明确报错不产空文件）、压缩（结构层：流压缩+剪无引用对象+对象流，写后回读校验页数）（测试 `rotate_reorder_text_compress`）。

## 不再提供（界面不挂入口，边界在此声明）
- DOC/XLS/PPT/ODT 完整转换：需 LibreOffice 级引擎，与单 EXE 便携定位冲突。
- HEIC/AVIF 编解码：需额外引擎，未随包集成。
- 字体转换（WOFF/WOFF2 双向）：无成熟可靠链路；WOFF/WOFF2 仍只识别格式。
- 7Z 解压、PDF 图片提取：未实现，入口拒绝或不挂入口。
- PDF 压缩不重编码内嵌图片像素（lopdf 能力边界），扫描版 PDF 文本提取需先 OCR。

## 工程残留
- Android 稳定性修正（MainActivity 状态栏安全区、FileAccessPlugin）位于被忽略的 `src-tauri/gen` 生成目录：已备份到 `android-patches/` 并提供 `scripts/apply-android-patches.ps1`，`tauri android init` 后必须重跑该脚本。
- 既有 PDF 合并/提取/拆分命令在 Android 上未做 content:// 输出归一化（本轮新增的旋转/重排/文本/压缩已做）；Android 端用这三项时可能失败，桌面端不受影响。
- 入口收口（同日）：分类页曾把同一工具页的多个区段拆成多行入口（点“裁剪”进图片转换页），已合并为“一类一页面一行入口”，侧栏/首页直达工具页，旧 `/category/:id` 链接自动重定向；图片页裁剪区默认展开。
- 交互打磨（同日）：首页快速导入把选中文件带进工作流预填；图片页设置与开始按钮收进同一面板（选完图自动滚到设置）、删 MIME/依据/可信度工程列、批量默认“统一输出文件夹”一次选目录自动命名；数据/文档页默认目标格式按类型给对（json/txt），页面切换不再串成上一个页面的选择。

---

# NCM 解密已知限制（V1）

- **内部格式嗅探未知时拒绝写出**：解密后按音频头嗅探内部格式（MP3/FLAC/M4A/WAV/OGG），不以元数据声明为准；嗅探为未知（文件损坏或不支持的 NCM 变体）时任务明确报错「NCM 内部音频无法识别…已拒绝写出」，不产生输出文件。探测接口在嗅探未确认时只回退到元数据声明的格式名供界面展示，不据此放行解密。
- **不重写标签、不嵌入封面（V1）**：解密仅剥离加密层、输出原始音频比特流；NCM 元数据（标题/歌手/专辑等）与封面字节只用于探测展示，不写入输出文件。封面如需嵌入，解密后自行用其他工具处理；转码目标（MP3/FLAC/WAV）经 FFmpeg 时同样不补写 NCM 元数据。
- **仅供个人合法购买音乐解密存档**，请勿传播版权音乐（上游 LICENSE/README 声明确口径）。

---

# 加密音乐解密已知限制（QQ / 酷狗 / 酷我，V1）

- **QQ musicex 无密钥明确报错**：QQ QMC v2 内嵌 EKey（STag/QTag/PcV1Legacy）与 v1 静态密钥可离线解密；`musicex` 尾包无内嵌 EKey 时任务明确报错「MusicEx 版本不支持…」，不联网取钥、不产生半成品文件。探测时元数据为空，仅回退扩展名供界面展示。
- **酷狗 KGG（v5）不支持**：KGM/KGMA/VPR 可离线解密；KGG 需酷狗客户端密钥库 `KGMusicV3.db`，本版明确报错「KGG(v5) 需要酷狗客户端密钥库 KGMusicV3.db，本版本暂不支持」，不假转。
- **酷我仅老版 KWM**：1024 字节头 + 32 字节循环异或密钥，密钥经相邻相同块/尾块半交换恢复、多候选时以音频头嗅探交叉验证；新版酷我格式未覆盖，嗅探未知时拒绝写出。
- **酷狗公钥表 73MB 运行时解压占用**：`assets/kugou_key.xz`（xz 压缩的上游公开数据）在酷狗解密时用 `lzma-rs` 运行时解压为约 73MB 字节表并常驻内存，低内存设备上首次酷狗解密可能短时占用较高；压缩包本体约 95KB，不影响 EXE/APK 体积。
- **不重写标签、不嵌入封面（V1，与 NCM 一致）**：仅剥离加密层、输出原始音频比特流，平台元数据只用于探测展示。
- **仅供个人合法购买音乐解密存档**，请勿传播版权音乐。
