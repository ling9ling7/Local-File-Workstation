# QuickConvert 右键快速转换 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在 Windows 资源管理器右键选中文件后，经用户级注册表静态 Verb 拉起 FileWorkstation 独立快速转换小窗口，文件自动导入、按真实类型分组选格式与参数、输出默认同目录防覆盖生成，复用现有引擎与任务系统完成真实转换。

**Architecture:** Rust Platform 层新增参数解析、注册表集成与统一任务转换命令；单实例插件转发第二实例 argv 给已运行实例；小窗口经 WebviewWindowBuilder 以 label `quick-convert` 创建，文件批次经 AppState 拉取 + 事件推送双通道；前端新增 QuickConvertView 与设置页 Windows 集成 tab。

**Tech Stack:** Tauri 2、tauri-plugin-single-instance（官方，拉取失败则自写互斥+收件箱兜底）、winit Win32 注册表 FFI（无新依赖）、Vue 3 + Pinia、现有 Rust crates（file-detection / workflow / converters-* / task-manager）。

**Spec:** `docs/superpowers/specs/2026-12-14-quick-convert-design.md`

## Global Constraints

- Windows 单 EXE便携版不得破坏：不引入 COM DLL、MSIX 或额外辅助 EXE。
- 注册表只写 HKCU，且仅在用户于设置页明确确认后写入；禁用只删本应用的 Verb 子键。
- 右键菜单里只出现真实可转换类型；不支持类型不得挂入口（txt 不注册：引擎无 txt 为输入的分支）。
- 右键唤起不得自动转换、不得默认覆盖原文件；默认输出同目录 `原名_converted.扩展名`，重名自动编号。
- 转换必须复用现有识别/引擎/Task Manager 并落库到任务中心；不新建平行转换系统。
- 全离线：不联网下载引擎或组件；参数中文件路径不经空格拆分、不解释为命令。
- 前端类型与 Rust 命令载荷字段名严格一致（见各 Task Interfaces）。

## Review Focus

1. 资源管理器多选时静态 Verb 只传首个文件（系统限制）→ 用户预期是“选中的全部进来”；本期以窗口内“添加文件”补齐多选，并在交付报告中如实记录，命令行 `--source` 重复仍支持多文件。
2. 冷启动时传入文件全部不存在/不可读 → 用户会看到软件“什么都没发生”；必须仍开小窗口展示 errors，而不是静默退出或只开主窗。
3. 转换进行中关闭小窗口 → 进程退出会留下半成品输出和假 running 任务；必须拦截关闭并由用户确认。
4. EXE 被移动/改名后注册表指向旧路径 → 右键点击会拉不起或拉起失败；设置页必须能检测 pathValid 并一键修复。
5. 文档混合批次（如 .md 与 .docx 同选）选了一个对部分文件无效的目标格式（docx→html）→ 按源格式分组使无效选项不出现，Rust 端仍按分类兜底拒绝并报错。

---

### Task 1: 参数协议与输出命名纯函数

**Files:**
- Create: `src-tauri/src/quick_args.rs`
- Modify: `src-tauri/src/lib.rs`（加 `mod quick_args;`）

**Interfaces:**
- Produces:
  - `pub struct QuickBatch { files: Vec<String>, errors: Vec<String> }`（serde Serialize，字段名小写与前端一致）
  - `pub fn parse_quick_args(args: &[std::ffi::OsString]) -> (bool, QuickBatch)`：bool=是否带 `--quick-convert`；`--source` 后逐个收路径，存在性校验（不存在→errors 收原路径字符串，文件才进 files），去重保序。
  - `pub fn resolve_unique_output(input: &Path, target_ext: &str, out_dir: Option<&Path>, allow_overwrite: bool) -> PathBuf`：目录=out_dir 或 input 父目录；名=`{stem}_converted.{ext}`；已存在且 !allow_overwrite 时依次试 `_converted_1`、`_converted_2`…；archive 释放传 ext="extract" 时由 `resolve_unique_dir(input, out_dir) -> PathBuf` 处理（名=`{stem}`，冲突同理加序号），extract 分支不用此函数之外的逻辑。
  - `pub fn quote_arg(s: &str) -> String`：Windows 命令行引用规则——含空格/引号时加双引号并转义内部双引号与结尾反斜杠。

- [ ] Step 1: 写失败测试（模块内 `#[cfg(test)]`）：重复 --source 去重、不存在路径进 errors、含中文与空格的已存在临时文件、非 quick 参数返回 quick=false、resolve 命名（无冲突→`a_converted.jpg`；预建该文件→`a_converted_1.jpg`；allow=true→原名）、quote_arg（普通串原样、空格串加引号、内嵌引号转义）。
- [ ] Step 2: Run `cargo test -p fileworkstation quick_args` → Expected: FAIL（函数未定义）。
- [ ] Step 3: 实现三函数；`--source` 缺值或后跟另一个 `--` 参数时该条记 errors，不 panic。
- [ ] Step 4: Run 同测试 → PASS。
- [ ] Step 5: Commit（一行 message：`feat(quick): 参数协议与输出命名纯函数+测试`）。

### Task 2: workflow 管线接上 PDF->TXT

**Files:**
- Modify: `crates/workflow/src/runner.rs`（Pdf 分支 txt 改调 `extract_pdf_text`，删过期错误文案）
- Modify: `crates/workflow/Cargo.toml`（加 `lopdf` 为 dev-dependency 仅供测试造样例）

**Interfaces:**
- Produces: `run_pipeline` 对 pdf→txt 返回成功与提取字节数 steps；pdf→pdf 压缩不在本任务（快速转换命令直调 compress，见 Task 3）。

- [ ] Step 1: 写失败测试：用 lopdf 造 1 页含 “Page 1” 的 pdf（参考 converters-pdf 测试的 make_pdf 写法），run_pipeline(input, out.txt, rule target txt) → 期望 ok 且 txt 含 Page 1。
- [ ] Step 2: Run `cargo test -p fw-workflow` → Expected: FAIL（UnsupportedFormat）。
- [ ] Step 3: 改 Pdf 分支：`ext=="txt"` → `fw_converters_pdf::extract_pdf_text(input, output)`。
- [ ] Step 4: Run 同测试 → PASS。
- [ ] Step 5: Commit：`fix(workflow): PDF->TXT 接已实现文本提取`。

### Task 3: 统一任务转换命令 quick_convert_run

**Files:**
- Modify: `src-tauri/src/lib.rs`（新命令 + handler 注册）
- Consumes: Task 1 的 `resolve_unique_output/resolve_unique_dir`；现有 detect、TaskManager、converters-*

**Interfaces:**
- Produces: `quick_convert_run(app, input: String, target_ext: String, params: Option<Value>, out_dir: Option<String>, allow_overwrite: bool) -> Result<TaskRecord, String>`
  - 分类映射（target_ext 为小写）：image→[jpg,png,webp,gif,bmp,tiff]；audio→[mp3,aac,ogg,opus,wav,flac]；video→[mp4,mkv,mov,webm,avi]；data→[json,xml,csv,tsv,yaml]；document→[html,md,txt]；pdf→[txt, pdf]（pdf=压缩）；archive→[extract]。不在映射内 → Err 明确文案“XXX不支持转换到 YYY”。
  - 输出路径：target_ext=extract 走 resolve_unique_dir；其余 resolve_unique_output。
  - 执行：create 任务（engine 按分类 image/ffmpeg/data/document/pdf/archive，operation="quick-convert"）→ run_task 内按分类调用现有引擎；image/media 的 params 注入 `format=target_ext` 与 `allow_overwrite`（存在文件时编号策略已保证不冲突，allow=true 才透传）。
  - pdf+txt→extract_pdf_text、pdf+pdf→compress_pdf、archive+extract→extract_any；data→convert_data_file_checked(allow)；document→convert_document。

- [ ] Step 1: 写失败测试：对 resolve 级行为抽纯函数 `quick_dispatch_kind(category, target_ext) -> Option<DispatchKind>`（枚举放 quick_args.rs 或本文件），断言图片 jpg/字体 txt/未知 ext 的映射结果。
- [ ] Step 2: Run `cargo test -p fileworkstation quick` → FAIL。
- [ ] Step 3: 实现映射函数与命令（镜像 convert_image 的 create/run_task/copy_back 写法；桌面 output 路径直给）。
- [ ] Step 4: Run 同测试 PASS；`cargo clippy -p fileworkstation` 无 error。
- [ ] Step 5: Commit：`feat(quick): 统一任务转换命令 quick_convert_run`。

### Task 4: 注册表集成模块与状态命令

**Files:**
- Create: `src-tauri/src/windows_integration.rs`
- Modify: `src-tauri/src/lib.rs`（mod 声明 + 三命令 + handler）

**Interfaces:**
- Produces:
  - `pub const SHELL_EXTENSIONS: &[&str]` = [png,jpg,jpeg,gif,bmp,webp,tif,tiff, mp3,wav,flac,aac,ogg,opus,m4a, mp4,mkv,mov,webm,avi, md,html,htm,docx,epub, pdf, zip,tar,tgz,gz, json,xml,csv,tsv,yaml,yml]（无 txt）
  - `pub fn verb_key_path(ext: &str) -> String` = `Software\Classes\SystemFileAssociations\.{ext}\shell\FileWorkstation.QuickConvert`
  - `pub fn verb_command(exe: &Path) -> String` = `{quote_arg(exe)} --quick-convert --source "%1"`
  - `pub struct ShellStatus { available: bool, registered: bool, exe_path: Option<String>, path_valid: bool, extensions: Vec<String> }`
  - 命令：`shell_integration_status() -> ShellStatus`、`shell_integration_enable() -> Result<ShellStatus,String>`、`shell_integration_disable() -> Result<(),String>`；非 Windows 平台 available=false 且 enable 返回错误文案。启用以 current_exe 为准；状态从注册表实读（首个扩展名键存在即 registered，exe_path 为其 command 解析出的路径，path_valid=该路径文件存在且 canonicalize 与 current_exe 相同）。

- [ ] Step 1: 写失败测试：verb_key_path 精确字符串、verb_command 对含空格中文 exe 路径的引用、SHELL_EXTENSIONS 不含 txt 含 pdf/zip。
- [ ] Step 2: Run `cargo test -p fileworkstation windows_integration` → FAIL。
- [ ] Step 3: 实现 FFI 注册表读写（RegCreateKeyExW/RegSetValueExW/RegOpenKeyExW/RegDeleteTreeW/RegCloseKey，HKCU=0x80000001，沿用 lib.rs 既有最小绑定风格）；enable 逐扩展名写 Verb 标签值与 command 子键，disable 逐个删 Verb 子键（不存在跳过）。
- [ ] Step 4: 同测试 PASS；`cargo clippy -p fileworkstation` 无 error。
- [ ] Step 5: Commit：`feat(quick): 用户级注册表右键集成模块`。

### Task 5: 单实例与小窗口编排

**Files:**
- Modify: `src-tauri/Cargo.toml`（加 tauri-plugin-single-instance = "2"）
- Modify: `src-tauri/src/lib.rs`（AppState 字段、setup 冷启动逻辑、窗口创建/关闭、take_quick_files/quick_set_busy 命令、事件）
- Modify: `src-tauri/tauri.conf.json`（如插件需要 identifier 校验则无改动；确认 CSP 允许新窗口路由）

**Interfaces:**
- Consumes: Task 1 `parse_quick_args`；Task 4 仅命令层独立，不依赖。
- Produces:
  - AppState 新增：`quick_pending: Mutex<QuickBatch>`、`quick_busy: Mutex<bool>`、`quick_session: bool`（冷启动带 --quick-convert）。
  - 命令 `take_quick_files() -> QuickBatch`；`quick_set_busy(busy: bool)`。
  - 事件名 `quick-convert:files`，载荷 QuickBatch（serde 字段 files/errors）。
  - 小窗口：label `quick-convert`，url `index.html#/quick-convert`，标题“快速转换”，710×600，min 560×440，原生装饰。
  - 行为：已存在小窗再唤起 → emit 事件并 set_focus；冷启动 quick → 主窗 hide、小窗创建；小窗 CloseRequested：busy=true 时 prevent_close 并 emit `quick-convert:confirm-close`，前端确认后调命令 `quick_force_close()`（置 busy=false 后 app.get_webview_window("quick-convert").close()）；非 busy 且 quick_session → 关闭后 exit(0)。

- [ ] Step 1: 验证依赖可拉取：`cargo fetch`（或首次构建）确认 tauri-plugin-single-instance 能下载；若 index 不可达，删除该依赖并改走兜底：Win32 CreateMutexW("Local\\FileWorkstation.Singleton") 判主，副实例把批次写到数据目录 `quick-inbox.json`（临时文件+重命名原子写）后退出，主实例 setup 起轮询线程（500ms）发现文件后 emit 事件并删除文件。两种路径只保留一种写进最终代码。
- [ ] Step 2: 写失败测试：给 Task 1 的 parse_quick_args 增一例——argv 首元素为 exe 路径（二次唤起的真实 argv 形状）时仍能正确识别 --quick-convert 与 --source 多文件；窗口编排本身为 Tauri 集成行为，以 Step 5 手动验证代替自动化。
- [ ] Step 3: 实现：插件必须为第一个插件注册；回调解析 argv → 存批次 → emit/建窗/聚焦；setup 冷启动隐藏主窗建小窗；CloseRequested 按 Interfaces 逻辑。
- [ ] Step 4: `cargo build` 通过；`npm run build` 通过（前端页面在 Task 6，但路由未就绪时小窗先显示空页可接受，Task 6 补齐）。
- [ ] Step 5: 手动冒烟：先 `cargo build` 的 debug exe 冷启动 `--quick-convert --source "<中文路径 文件.png>"` → 小窗出现（页面空白可接受）、主窗隐藏；再对运行实例重复执行带另一文件 → 不新开主窗、事件到达（小窗标题/日志可见新建）。记录结果供 Task 7。
- [ ] Step 6: Commit：`feat(quick): 单实例转发与快速转换小窗口编排`。

### Task 6: QuickConvert 页面与设置页 Windows 集成

**Files:**
- Create: `src/views/QuickConvertView.vue`
- Modify: `src/router/index.ts`（/quick-convert 路由）
- Modify: `src/services/api.ts`（QuickBatch/QuickRow 类型 + quickConvertRun/takeQuickFiles/shellStatus 等 wrappers）
- Modify: `src/views/SettingsView.vue`（新 tab windows：状态/启用/禁用/修复/扩展名展示，启用前 window.confirm 说明）

**Interfaces:**
- Consumes: Task 3 `quick_convert_run`、Task 4 状态命令、Task 5 `take_quick_files` 与事件 `quick-convert:files`/`quick-convert:confirm-close`、命令 `quick_set_busy`/`quick_force_close`。
- Produces: 页面行为——挂载 take_quick_files → detectFiles → 按分类分组（document 再按源 ext 分组：md/html/htm 组目标 [html,md,txt]，docx/epub 组 [txt]，txt 与 font/other 为不支持组并写明原因）；每组 fmt-btn 组 + 组相关参数（图片质量滑杆仅 jpg、音频比特率滑杆、视频 CRF 滑杆，数值输入同步）；预选读 getSetting `quick:last:<groupKey>`（groupKey=分类，document 用 `document:docx` 等子键），成功转换后 setSetting 回写；全局输出单选（同目录默认/统一文件夹）+ 允许覆盖复选框（默认关）；“添加文件”按钮（open 多选后并入列表去重）；逐文件行状态（待转换/转换中/完成含输出路径与“打开所在文件夹”/失败原文）+ 移除按钮（未开始可移）；开始顺序 await，行间可“停止剩余”；运行中 quick_set_busy(true/false)；监听 confirm-close 弹确认后 quick_force_close。
- 打开文件夹：`@tauri-apps/plugin-opener` 的 openPath（output 所在目录）。

- [ ] Step 1: 写失败检查：`npm run build` 在页面不存在时路由引用报错（先加路由与组件空壳，构建应失败于 take_quick_files 未实现的类型错误由 vue-tsc 捕获）。
- [ ] Step 2: 实现 api wrappers 与类型（字段：QuickBatch{files,errors}；ShellStatus{available,registered,exe_path,path_valid,extensions}；quickConvertRun(input,targetExt,params,outDir,allowOverwrite)）。
- [ ] Step 3: 实现 QuickConvertView 全量 interactions（分组、参数、输出、开始/停止、结果、添加文件、事件监听、busy 上报、关窗确认）。
- [ ] Step 4: SettingsView 加 windows tab：onMounted 拉 status；未注册显示“启用右键快速转换”；已注册显示 exe 路径与扩展名、路径无效时警告+“修复注册”按钮（复用 enable）；“移除注册”调 disable；非 Windows（status.available=false）显示仅桌面说明。
- [ ] Step 5: `npm run build` PASS。
- [ ] Step 6: Commit：`feat(quick): 快速转换小窗页面与设置页 Windows 集成`。

### Task 7: 真机式集成验证与交付文档

**Files:**
- Create: `docs/PHASE6_QUICK_CONVERT.md`
- 无代码改动（发现缺陷回对应 Task 修）

**Interfaces:**
- Produces: 交付文档含：参数协议、单实例/IPC 说明（实际采用的路径）、注册表键清单、多选实测结论、Win11 新旧菜单实测、IExplorerCommand 评估（原生 COM DLL 要求、Sparse Package/包身份、Tauri/Rust 衔接、多选传递、图标/子菜单、安装注册更新卸载、与单 EXE 便携的冲突点与后续若做“嵌入 DLL+首次解压注册”的可行路径）、测试结果表、修改文件清单、已知限制。

- [ ] Step 1: 全量自动验证：`cargo test --workspace`、`cargo clippy --workspace --all-targets`、`npm run build` 全绿。
- [ ] Step 2: 构建 Windows release 与 Android release（Android 仅验 cfg 降级可构建，产物不入交付口径）；Windows exe 冒烟：冷启动右键路径参数（中文+空格+括号文件名真实文件）、运行中二次唤起、主窗隐藏/小窗聚焦、关窗退出语义。
- [ ] Step 3: 注册表实测：设置页确认启用 → `reg query HKCU\Software\Classes\SystemFileAssociations\.png\shell\FileWorkstation.QuickConvert /s` 核对 command → 资源管理器右键单文件与多选 2/10 文件，记录菜单出现位置（新式一级/显示更多选项）与实际传入文件数 → 禁用后菜单消失且他应用菜单不受影响 → 移动改名 EXE 后设置页 path_valid 提示与修复。
- [ ] Step 4: 写 `docs/PHASE6_QUICK_CONVERT.md`（含上述全部与测试证据：命令输出摘录、产物 SHA-256）。
- [ ] Step 5: Commit：`docs(quick): Phase 6 交付与兼容性报告`。

---

## Self-Review

- Spec 覆盖：§3 注册表→Task 4/6/7；§3.4 新式菜单评估→Task 7 报告；§4 设置管理→Task 6 设置 tab + Task 4 命令；§5 参数协议/单实例→Task 1/5；§6 UI→Task 6；§7 多文件→Task 6 分组/添加文件 + Task 7 多选实测如实记录；§8 预设/最近→Task 6 getSetting/setSetting；§9 便携离线→Task 4 路径以 current_exe 为准 + Task 7 移动改名验证；§10 错误清单→Task 1 errors 通道、Task 3 分类拒绝文案、Task 6 行级错误原文；§11 测试→Task 7 全面手工+自动。
- 类型一致性：`QuickBatch{files,errors}`、`quick_convert_run`、`shell_integration_*`、`quick-convert:files`、`quick:last:<groupKey>` 在各 Task 间一致。
- 比例：计划只给签名与测试断言，实现体留给执行者；唯一例外是 Win32 FFI 与窗口编排的步骤级约束（顺序与 API 名），属于决定项。
