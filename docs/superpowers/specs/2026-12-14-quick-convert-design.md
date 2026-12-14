# Phase 6 设计：Windows 资源管理器右键快速转换

日期：2026-12-14。背景任务书为用户 Phase 6 任务书（右键快速转换集成）。

## 意图与Why

用户在资源管理器选中文件后，不打开主界面、不手动导入，右键一次直达转换确认界面，选格式/参数/输出后走现有引擎真实转换，任务进现有任务中心。全程离线、单 EXE 便携不破坏。

## 目标

1. 用户级注册表静态 Verb 右键入口，设置页可开关/修复/移除，用户授权后才注册。
2. EXE 参数协议 `--quick-convert --source <path>...`，多文件、中文、空格、括号、UTF-8 均可。
3. 单实例：二次唤起不新开主窗口，文件转发给已运行实例并聚焦快速转换小窗口；冷启动直达小窗口。
4. 独立小窗口 QuickConvert 页面（用户已选形态 B）：文件列表按真实识别分组、每组动态目标格式与参数、输出位置策略、批量开始/停止、逐文件结果与打开输出目录。
5. 转换复用现有识别/引擎/任务管理；所有类别的转换都生成任务记录并落库。
6. 最近使用格式按分类记忆（设置库），只作预选，仍由用户确认。
7. 交付文档：参数协议、单实例 IPC、Win11 新旧菜单实测兼容性报告、新式菜单(IExplorerCommand)评估、自动化与手工测试报告。

## 非目标 / 反目标

- 不实现 Win11 新式一级菜单（只评估）；不引入 COM DLL/MSIX，不破坏单 EXE 分发。
- 不改系统默认文件关联，不接管任何格式默认打开方式。
- 不新建独立转换系统；不在 UI 层散落引擎调用。
- 右键启动不自动转换、不默认覆盖原文件；不支持类型不出现在右键菜单中。
- Android 不做对应入口（桌面专属；命令与注册表代码 Windows-only，其余平台安全降级）。

## 约束（既有事实，来自代码检查）

- 现状无单实例插件、无任何启动参数解析；主窗口 decorations=false 单窗口，1100×760。
- 引擎分发：图片/音视频走 EngineAdapter 且有任务记录（convert_image/convert_media）；数据/文档/PDF/压缩包旧命令是同步直调，无任务记录。
- workflow runner 的分类分发可复用，但其 PDF->TXT 分支仍是过期“未实现”错误，需接上已实现的 extract_pdf_text。
- 便携 EXE 路径可变：注册表只存“启用时”的当前 exe 路径，路径失效靠设置页状态检测 + 一键修复。
- WebView2 缺失检查、数据目录解析、FFmpeg 首启解压均在 setup 前/中，快速启动路径不得绕过这些初始化。
- crates.io 静态分发当前可达（200）；官方 tauri-plugin-single-instance 本地未缓存，构建时拉取。

## 方案比较（已与用户确认）

- A 主窗口内页面：最稳但用户明确选了独立小窗口，淘汰。
- **B 独立小窗口（选定）**：运行时创建 label=quick-convert 的窗口，原生装饰，650×560 起；主窗口在快速冷启动时隐藏，小窗口关闭且主窗口从未展示时退出进程（右键会话结束）；用户若是先开主程序再右键，小窗口关闭后主程序继续存在。
- C IExplorerCommand COM 新式菜单：需 DLL + 包身份/注册流程，与单 EXE 冲突。本期只评估写入报告。

单实例实现：首选官方 `tauri-plugin-single-instance`（主实例回调收 argv、聚焦窗口并发事件）；若构建拉取失败，兜底自写：Win32 命名互斥判主 + 数据目录 inbox 文件原子写入 + 主实例轮询线程发事件（无新依赖）。二选一在实现第一步验证后定，不并存。

## 组件设计

### 1. 参数协议（Rust 纯函数，可测）

`parse_quick_args(args: &[OsString]) -> QuickArgs { quick: bool, sources: Vec<String>, errors: Vec<String> }`
- 识别 `--quick-convert`；其后 `--source <path>` 可重复，路径按 OS 原样取（Windows 引号由系统解析，不做空格拆分）。
- 校验：路径存在且为文件、去重保序；不存在/异常逐条进 errors，不中断整批。
- 无 `--quick-convert` 时忽略多余参数，兼容普通双击启动。

### 2. 单实例与窗口编排（src-tauri lib.rs）

- Builder 第一个插件装单实例插件（若采用）。回调：解析 argv → 写 AppState 待取批次（替换式）+ emit 事件 `quick-convert:files`（载荷 {files, errors}）+ 聚焦/创建小窗口并置前；无文件则只聚焦唤醒。
- 冷启动：run() 先解析自身 args；setup 中若带 --quick-convert：隐藏主窗口、创建小窗口（即使文件全无效也开窗展示错误，不静默退出）；标记 state.quick_session=true。小窗口关闭：若有任务正在转换（前端经 quick_set_busy 上报），先 prevent_close 并让页面弹确认，确认后才关；冷会话关闭即 exit(0)，主程序先开的会话仅关小窗。
- 前端取文件走命令 `take_quick_files() -> {files, errors}`（取走清空）；事件同载荷，小窗页面监听后替换当前列表并重新识别。
- 异常：已有实例无响应（插件转发失败）时不静默吞，插件回调失败按普通新实例启动处理（系统层面互斥保证不会双开主窗，极端竞态接受）。

### 3. 注册表集成（新模块 windows_integration.rs，cfg windows）

Win32 注册表最小 FFI（RegCreateKeyExW/RegSetValueExW/RegOpenKeyExW/RegDeleteTreeW/RegCloseKey，与现有 WebView2 检测同风格，无新依赖）。

- 键：`HKCU\Software\Classes\SystemFileAssociations\<ext>\shell\FileWorkstation.QuickConvert`
  - 默认值（Verb 标签）：`使用 FileWorkstation 快速转换...`
  - `command` 子键默认值：`"<current_exe>" --quick-convert --source "%1"`
  - 可加 `Icon` 值 = exe 路径（菜单图标，失败不影响功能）。
- 扩展名清单（Rust 常量，来自引擎实际能力）：图片 png/jpg/jpeg/gif/bmp/webp/tif/tiff；音频 mp3/wav/flac/aac/ogg/opus/m4a；视频 mp4/mkv/mov/webm/avi；文档 md/html/htm/docx/epub（txt 不注册：现有引擎无 txt 为输入的转换分支，按非目标“不支持类型不进右键菜单”）；pdf；压缩包 zip/tar/tgz/gz；数据 json/xml/csv/tsv/yaml/yml。字体/未知不注册。
- 命令集（Tauri commands，非 Windows 返回 available:false）：
  - `shell_integration_status() -> {available, registered, exePath, pathValid, extensions}`（pathValid = 注册路径存在且与 current_exe 规范化相等）
  - `shell_integration_enable()`：以 current_exe 写全部扩展名；幂等（存在即更新路径）。仅在前端用户确认后调用。
  - `shell_integration_disable()`：仅删除本应用 Verb 子键（按清单逐扩展名删，不动其它键值）。
- 路径失效处理：状态命令检测到 registered 且 !pathValid → 设置页显示警告条 +“修复”按钮（=enable 覆盖）。

### 4. 转换任务命令（复用引擎，统一任务记录）

新命令 `quick_convert_run(input, targetExt, params, outDir: Option<String>, allowOverwrite: bool) -> TaskRecord`，内部：
1. normalize_input；detect_file 得分类；按分类映射到目标能力（不支持 → 明确错误，含原因）。
2. 输出路径：默认输入同目录，名 `{stem}_converted.{targetExt}`；outDir 给定时用该目录。已存在且 !allowOverwrite → Rust 端自动编号 `_converted_1` 递增（绝不覆盖）。archive extract 目标是文件夹 `{stem}` 同理编号。
3. TaskManager.create（engine 名按分类：image/ffmpeg/data/document/pdf/archive，operation=quick-convert，category=分类名）+ run_task 包裹现有引擎调用：
   - image → ImageEngine.execute（params 注入 format/quality；allow_overwrite 透传）
   - audio/video → FfmpegEngine.execute（params 注入 bitrate/crf 等；输出扩展名即目标）
   - data → convert_data_file_checked（allowOverwrite）
   - document → convert_document（现签名无 checked 变体；存在由编号策略规避，库内守卫仍生效）
   - pdf：targetExt=txt → extract_pdf_text；targetExt=pdf → compress_pdf（语义“压缩”）
   - archive：targetExt=extract → extract_any 到目标文件夹（zip/tar/tgz/gz）
4. 完成回写 TaskRecord（现有 run_task 落库与恢复逻辑复用）；Android content:// 输出回拷对桌面无操作。
同步更新 workflow runner 的 PDF->TXT 分支接 extract_pdf_text（删过期错误）。

### 5. QuickConvert 前端页（src/views/QuickConvertView.vue，路由 /quick-convert）

- 进入：take_quick_files → detectFiles 分组（image/audio/video/document/pdf/archive/data/font/other）；逐行：文件名、识别格式、大小、移除按钮；不支持分类整组灰色并写明原因（如“字体只读信息，不提供转换”）。窗口内有“添加文件”按钮补选（静态 Verb 多选只传首文件，见下方定案）。
- 文档组按源格式再分组：md/html/htm 组目标 html/md/txt，docx/epub 组仅 txt；txt 文件归入不支持并写明原因。最近使用按“分类+源格式组”记忆，避免预选到无效目标。
- 每组：目标格式 fmt-btn 组（按 4 的能力表；archive 组只有“解压”动作按钮；pdf 组两个按钮“提取文本/TXT”“压缩 PDF”）；参数区随组变化（图片质量滑杆仅 JPG、音频比特率、视频 CRF，均高级行默认展开但不占视觉重心——保持简单默认即可）；预选该分类最近使用格式（getSetting `quick:last:<category>`，开始成功后 setSetting 更新）。
- 输出区（全局一行）：单选[原文件所在目录（默认）| 统一输出文件夹] + allowOverwrite 复选框（默认关）。统一文件夹点开始时选一次目录，所有文件共用。
- 开始：逐文件顺序 await quick_convert_run（受现有任务信号量限流）；行状态：待转换→转换中→✓ 输出路径（“打开所在文件夹”按钮，plugin-opener openPath）/✗ 错误原文；“停止剩余”按钮置标志停发新任务（已在跑的由任务系统取消语义不支持中途杀，界面如实：停止只影响未开始的）。完成后汇总。
- 监听 `quick-convert:files` 事件（{files, errors}）：替换文件列表重新分组（新右键批次）；载荷 errors 与入口 infobar 共用，逐条列明不存在/不可读的文件。

### 6. 设置页 Windows 集成（SettingsView 新 tab `windows`，仅桌面显示）

- 状态行：未注册/已注册（当前指向 exe 路径 + 路径是否有效）+ 已关联扩展名清单（折叠或chips）。
- 按钮：启用（先弹确认说明写入 HKCU 哪些键、不需要管理员、可随时移除 → 确认后调 enable）、禁用/移除注册（调 disable）、修复注册（失效时出现，=enable）。Android 上该 tab 显示“仅 Windows 桌面版提供”。
- 便携提示文案一句：移动/重命名 EXE 后这里会提示修复。

### 7. 路由与窗口

- 路由新增 `/quick-convert` → QuickConvertView（主窗口里也能打开，无害）。
- 小窗口经 WebviewWindowBuilder 创建：label quick-convert，url index.html#/quick-convert，title 快速转换，710×600，min 560×440，原生装饰，可缩放。WebView2/数据目录初始化与主窗共用（同一进程 setup）。

## 测试计划

- Rust 单元：parse_quick_args（多文件、重复、不存在、中文/空格路径串、非 quick 参数）；unique_output_path 编号；扩展名清单含/不含抽查；runner PDF->TXT 新分支（复用 pdf crate 测试样例构造小 PDF 写 txt 断言）。
- 集成手工（本机 Win11）：设置页启用 → reg query 核对键值 → 资源管理器右键单文件（中文+空格+括号名）冷启动：小窗出现且列表正确 → 转 JPG 成功、原图完好、任务中心有记录；主程序已开时再右键另一文件：不新开主窗、小窗聚焦换批次；多选 2/10 文件记录实际行为（静态 Verb %1 限制若成立，写进兼容性报告并说明多文件可经命令行协议/窗口内添加）；禁用后右键菜单消失且不影响其它菜单；移动 EXE 改名后设置页显示路径失效→修复；断网重复右键启动。
- 构建：cargo test --workspace、clippy 0 error、npm build、Windows release、Android release（命令 cfg 降级不破构建）。

## 交付文档

- `docs/PHASE6_QUICK_CONVERT.md`：参数协议、单实例/IPC 说明、注册表清单、Win11 新旧菜单实测结果、IExplorerCommand 评估（DLL/包身份/注册与卸载/单EXE冲突/后续路径）、多文件测试结果、改动文件清单、测试结果、已知限制。

## 留给实现者的决定（已定默认，不再问）

- 新批次到达时替换列表而非追加（每次右键=新任务上下文，符合任务书“合并或创建新上下文”中的后者）。
- 停止按钮只停未开始任务；运行中单个任务的取消走任务中心既有能力。
- 允许覆盖复选框仅对 image/media/data 生效，其余类别靠自动编号防覆盖。
- .gz 纳入注册（tar.gz 链路），解压失败时错误原文显示。
- 小窗关闭即结束快速会话（冷启动场景）；主程序先开的场景关小窗保留主程序。
- 多选实测若确认静态 Verb 只传首文件：右键入口按“单文件批次”如实交付，多文件经窗口内添加文件/命令行 repeated --source 完成；真多选需 IContextMenu COM 扩展，列入兼容性报告后续项，不在转换中途合并多次唤起。
- txt 不进右键注册表；窗口内手动加入的 txt 显示不支持原因。
- 转换中关小窗：先拦下并在页面内确认，确认后才关（防半成品输出与假 running 任务）；冷会话确认关窗即退出进程。
- 参数错误全无效的冷启动：仍开小窗展示错误列表，不静默消失。
