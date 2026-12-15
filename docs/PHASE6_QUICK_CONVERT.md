# Phase 6 交付报告：Windows 资源管理器右键快速转换（QuickConvert）

日期：2026-12-14。基线 `48c4f5c`；实现提交 `9d4181c` … `c8507b6`（共 7 个：`9d4181c`、`9dc8577`、`72c771d`、`92a61d4`、`91aeb2a`、`c9ef0a4`、`c8507b6`），统计终点为实现末端 `c8507b6`（`git diff --shortstat 48c4f5c..c8507b6`，见 §8）；交付提交 `7b6f897` 单独小计（+152/-0，2 文件）；其后的 fix round 1 提交单独计，不含在本报告上述两个小计内。

设计依据：`docs/superpowers/specs/2026-12-14-quick-convert-design.md`。

> **偏离说明（显式）**：Task 7 简报 Files 部分原定「无代码改动」（`- 无代码改动（发现缺陷回对应 Task 修）`），交付时新增了一条 `#[ignore]` 注册表往返集成测试（`shell_roundtrip_enable_disable`，slice 于 `windows_integration.rs`，仅显式 `--ignored` 才碰 HKCU）。此为验证性追加而非功能改动，超出简报字面范围，特此明示。

## 1. 参数协议

启动参数：`--quick-convert --source <path> [--source <path> ...]`

- 由纯函数 `parse_quick_args`（`src-tauri/src/quick_args.rs`）解析：识别 `--quick-convert` 后收集全部 `--source` 的值，路径按 OS 原样取（Windows 引号由系统解析，不做空格拆分），中文/空格/括号/UTF-8 均可。
- 逐条校验：路径存在且为文件、去重保序；不存在/异常的路径进 `errors`（逐条列明），不中断整批。**全部无效时仍开小窗展示错误——已冒烟验证**：以两个不存在的 `--source` 冷启动（fixture 见 §6 Part A），主窗隐藏、小窗出现，UIAutomation 读到窗口内列出的无效路径原文，关窗后进程退出。
- 无 `--quick-convert` 时忽略多余参数，普通双击启动行为不变（代码路径；§6 Part B 主程序冷启动亦为此路径实测）。

## 2. 单实例 / IPC（实际采用路径）

采用官方 `tauri-plugin-single-instance`（`src-tauri/src/lib.rs` 中 Builder 首个插件），设计中备选的“自写互斥 + inbox 文件轮询”未采用、未并存：

- 冷启动：`run()` 先解析自身 argv；setup 时若带 `--quick-convert`，隐藏主窗口、创建 `quick-convert` 小窗口（标签「快速转换」），批次写入 `AppState` 待取队列，标记 `quick_session = true`。**已冒烟验证**（§6 两轮冷启动）。
- 前端取数：小窗页面挂载时调命令 `take_quick_files()` 取走并清空待取批次（载荷 `{files, errors}`，类型 `QuickBatch`）。**已冒烟验证**（UIAutomation 读到文件行，§6）。
- 二次唤起：单实例插件回调在已运行实例中解析新 argv，写入待取批次、emit 事件 `quick-convert:files`（同载荷）并聚焦/创建小窗口。新批次**替换**当前文件列表（不追加）。**已冒烟验证**：二次启动者自行退出、进程计数不变、批次行替换、`GetForegroundWindow` 为小窗（§6）。
- 关窗语义分项标注：
  - 冷会话关小窗 → 退出进程：**已冒烟验证**两轮（§6）。
  - 主程序先开的会话关小窗 → 仅关小窗、主程序继续：**已冒烟验证**（§6 Part B：关窗后进程存活、主窗仍可见）。
  - 转换忙状态下关小窗拦截（`quick_set_busy` 上报 → Rust `prevent_close` → 页面确认）：**代码路径，未冒烟验证**——本轮冒烟未驱动页面开始一次真实转换使小窗进入忙状态，该拦截路径以 Task 5 代码审查结论为准。
- 同步命令：`quick_convert_run`（统一任务记录的转换执行）、`shell_integration_status/enable/disable`（注册表集成）、`take_quick_files`、`quick_set_busy`。

## 3. 注册表键清单（用户级 HKCU，静态 Verb）

对清单内每个扩展名写入（`src-tauri/src/windows_integration.rs`，Win32 FFI 无新依赖）：

```
HKCU\Software\Classes\SystemFileAssociations\.<ext>\shell\FileWorkstation.QuickConvert
    (默认)        = 使用 FileWorkstation 快速转换...
    Icon          = <exe 路径>
    command\(默认) = "<exe 路径>" --quick-convert --source "%1"
```

- 扩展名清单（36 个，以 exe 启用时的 `current_exe` 写死路径，幂等覆盖）：
  图片 `png jpg jpeg gif bmp webp tif tiff`；音频 `mp3 wav flac aac ogg opus m4a`；视频 `mp4 mkv mov webm avi`；文档 `md html htm docx epub`；`pdf`；压缩包 `zip tar tgz gz`；数据 `json xml csv tsv yaml yml`。`txt` 不注册（无以 txt 为输入的转换分支）；字体/未知不注册。
- `disable` 仅 `RegDeleteTree` 本应用的 `FileWorkstation.QuickConvert` 子键（逐扩展名），不动其它应用/系统的任何键值（代码范围）。
- 状态判定（代码路径，须精确理解其证据边界）：`registered` 与 `path_valid` 只由首个扩展名 `.png` 的 verb 键与其 `command` 推导（键在即已注册；解析出的 exe 路径存在且 canonicalize 后等于当前 exe 即路径有效）；返回的 `extensions` 列表是对 36 个扩展名逐个 `RegOpenKey` 探存在性的结果。§5.1/§6 的 `reg query` 全量遍历是独立的外部证据，与此内部推导互为印证，但状态命令本身不遍历核对其它 35 个键的 `command` 内容。
- 移动/改名 exe 后设置页显示路径失效并提供「修复」（即重新 enable 覆盖）：**代码路径，未冒烟验证**（§5.1）。
- 非 Windows 平台：命令安全降级（`available=false`、enable/disable 返回错误），不写任何注册表（Android 构建通过为据，§6）。

## 4. 多选实测结论

- **静态 Verb 的 `%1` 已知限制：资源管理器多选右键只传入第一个文件。** 这是静态 verb 命令模板的固有行为（没有多选占位符），本期如实接受并在窗口内以「添加文件」按钮补足；不在转换中途合并多次唤起（每次右键 = 新批次、替换列表）。窗口内「添加文件」补选为 **代码路径，未冒烟验证**（Task 6 代码审查；本轮冒烟未驱动该按钮）。
- 已实测的多文件相关路径（2026-12-14，细节见 §6）：
  - 命令行 `--source` 重复多文件：解析（多文件/去重/不存在分类）由 `parse_quick_args` 单元测试覆盖并全量通过；**双 `--source`（均无效）冷启动开窗**已冒烟（§6 Part A）。
  - GUI 冷启动单文件 + 运行中二次唤起另一文件：单进程内批次替换，小窗文件行随之更新（UIAutomation 读到新文件名行），**已冒烟验证**（§6 首轮及 Part B）。
- **真实资源管理器多选右键 未验证**：无头环境无法可靠驱动 Explorer 上下文菜单，未声称通过；补选路径为窗口内「添加文件」与命令行重复 `--source`。真正的多选直传需要 `IContextMenu` COM 扩展，列为后续项（见 §5.2 同类评估）。

## 5. Win11 新旧菜单实测与 IExplorerCommand 评估

### 5.1 注册表层实测范围（精确口径）与未验证项

已用外部手段（`reg query` 全量遍历 + 往返测试）实证的，仅限以下三点：

1. **enable 后 36 个 verb 键全部存在**，且每个键的标签与 `command` 值符合 §3 模板（遍历输出摘录见 §6；exe 路径为往返测试二进制自身路径，因 enable 以 `current_exe` 写入）。
2. **disable 后 36 个 verb 键全部消失**（遍历 36/36 ABSENT，§6）。本机运行前置状态先核对为 0/36 存在（无既有注册），往返测试新设的前置保护（已注册且指向其它 exe 时中止）见 §6 注。
3. **他应用 verb 未被改动（以该样本键为限）**：运行前后快照 HKLM 内置 verb `SystemFileAssociations\.png\shell\setdesktopwallpaper` 全子树逐行一致（`diff` 为空，原文 §6）。边界须讲明：本机 HKCU 的 `SystemFileAssociations` 下没有其它应用的 verb 可供快照，该样本位于 HKLM；本应用代码只写 HKCU 自有子键（代码范围），此快照证明的是「本次往返运行未改动该样本键」，不等价于对任意他应用键的普遍证明。

未验证项（无头环境所限，均不作通过声称）：

- Win11 菜单中实际出现位置（新式一级菜单 / 「显示更多选项」旧菜单）——无法交互式打开 Explorer 右键菜单。静态 verb 注册在 `SystemFileAssociations\<ext>\shell` 下，按 Windows 机制该位置属于旧式上下文菜单（Win11 上经「显示更多选项」到达）；新式一级菜单不展示未打包的 shell verb，此为平台机制推论而非本次实测结论。
- 设置页 GUI 点击流（确认弹窗 → 启用 → 状态行刷新）：未执行。状态/启停逻辑由往返测试命令面覆盖，设置页代码经 Task 6 审查。
- 移动/改名 exe 后设置页 `path_valid` 提示与修复的端到端点击路径：未执行（判定逻辑见 §3 代码路径说明）。

### 5.2 IExplorerCommand 评估（仅评估，未实现）

目标：进入 Win11 新式一级菜单、一次拿到全部多选文件、支持图标与子菜单。关键要求与冲突点：

- **原生 COM DLL（进程内）**：新式菜单扩展必须是实现 `IExplorerCommand` + `IClassFactory` 的 in-process COM 服务器（导出 `DllGetClassObject` 等），由资源管理器进程 `explorer.exe` 直接加载。Rust 可经 `windows` crate 手工实现 COM 接口，但需自己维护 vtable/引用计数与 `DllRegisterServer` 导出；Tauri 应用本身（WebView2 前端 + Rust 主 exe）不能直接充当该 DLL，DLL 内只能回调参数或经命名管道把文件列表转交主 exe。
- **多选传递**：`IExplorerCommand::Invoke` 收到的是全部选中项（`IObjectArray`），可一次传全——这是静态 verb 解决不了、COM 方案的核心收益；子菜单经 `GetSubCommands`（`IEnumExplorerCommand`），图标经 `GetIcon`。
- **注册与包身份**：未打包的逐用户 COM 注册（`HKCU\Software\Classes\CLSID\{...}` + `SystemFileAssociations` 关联）只能出现在旧式菜单。Win11 新式一级菜单要求应用包身份：正式做法是 MSIX，或“稀疏包（Sparse Package）”——一个仅含 `windows.fileExplorerContextMenus` 扩展声明的 MSIX 包、指向 exe 所在目录的外部位置，安装后 Explorer 才把该 verb 提升到新式菜单；稀疏包部署需要签名与安装动作（逐用户部署一般无需管理员，但需要信任签名证书/开发者模式等条件），明显超出“拷个 exe 就能用”的当前分发模型。
- **更新/卸载**：DLL 被 Explorer 常驻加载 → 文件被锁，覆盖升级需等待 Explorer 重启或写下次启动替换；卸载必须先注销 CLSID/包再删文件，残留注册会留下失效菜单项（explorer 会忽略加载失败，体验仍是脏菜单）。版本漂移（exe 已更新、DLL 仍旧）需要额外的兼容策略。
- **与单 EXE 便携的冲突**：单文件分发被打破——需要随附 DLL（及稀疏包清单）。可行折中路径（后续若做）：把小体积 COM DLL 以字节形式嵌入 exe，设置页首次启用时解压到 `%LOCALAPPDATA%\FileWorkstation\shell\` 后逐用户注册 CLSID（先只保证旧式菜单 + 真多选），exe 升级时比对版本戳、必要时提示重启 Explorer 或重新解压注册；稀疏包（新式菜单）作为第二阶段单独评估部署成本。本期维持静态 verb + 窗口内补选的交付口径，新式菜单列后续项。

## 6. 自动化与冒烟测试结果（2026-12-14 本机，含 fix round 1 复跑）

| 项 | 命令/方法 | 结果（验证等级） |
|---|---|---|
| Rust 单元+集成测试 | `cargo test --workspace` | **已验证**：最终复跑 exit 0，60 passed / 0 failed / 1 ignored，33 个套件全 ok（尾行摘录见下方代码块）。注：首轮（交付前一轮）出现 1 例失败（`fw-hash-tool` 的 `known_vectors_abc`），15 次循环复现 2 次后定性为**既有 flake**：该 crate 两个测试共用同一临时文件路径（`crates/hash-tool/src/lib.rs:143` 的 `fw_hash_tests/abc.txt`）并行写读竞态，与本次 Phase 6 改动无关（该 crate 不在本期 diff 内）。 |
| Clippy | `cargo clippy --workspace --all-targets` | **已验证**：exit 0、0 error（`grep -c "^error"` = 0）；warning 行均为既有问题（本轮复跑计数 35 行），新模块文件（`quick_args`/`windows_integration`）无告警。 |
| 前端构建 | `npm run build`（vue-tsc + vite） | **已验证**：通过（`✓ built in 295ms`，本轮复跑）。 |
| 注册表往返集成测试 | `cargo test -p fileworkstation shell_roundtrip -- --ignored --nocapture` | **已验证**（最终提交版无暂停运行输出见代码块）：enable → `registered && path_valid && exe_path == current_exe` 且 `extensions` 长度 36 → disable → 未注册、无残留。前置保护：运行前先读状态，已注册且指向其它 exe 则中止（不销毁既有注册）；断言失败时守卫仍 disable 且失败经 `eprintln!` 可见；显式 disable 成功后守卫解除（不重复执行）；被强杀时 Drop 不跑、可能残留（测试注释已载明清理法）。本机运行前置状态为 0/36（无既有注册），保护分支未触发（靠代码审查）。另：`cargo test -p fileworkstation windows_integration`（非 ignored）4 passed / 1 ignored，普通套件不受影响。 |
| 注册表全量遍历（enable 态） | 往返测试 enable 后暂停窗口内，对 §3 的 36 个扩展名逐个 `reg query <verb 键> /s`（暂停代码为临时插入、捕获后已移除，最终版测试另行完整复跑通过，见上行） | **已验证**：36/36 存在，标签与 command 符合模板（摘录见代码块）。 |
| 注册表全量遍历（disable 态） | 同上遍历于 disable 后 | **已验证**：0 存在 / 36 ABSENT（摘录见代码块）。 |
| 他应用 verb 快照 | `reg query HKLM\...\SystemFileAssociations\.png\shell\setdesktopwallpaper /s` 前后 | **已验证（单样本）**：前后逐行一致、`diff` 为空（原文见代码块；口径边界见 §5.1 第 3 点）。 |
| Windows release | `npx tauri build --no-bundle`（`CARGO_TARGET_DIR=D:/fw-target`，构建前 touch `src-tauri/build.rs` 避免前端嵌入陈旧，mtime 触碰不产生 git 变更） | **已验证**：成功；产物拷至 `release/FileWorkstation.exe`（87,890,432 B），SHA-256 `a593ec817488205140039800249ca80de631683ee4c048e6477190402536b1f9`。 |
| Android release | `npx tauri android build --target aarch64` + `scripts/sign-android.ps1` | **已验证（仅验构建降级）**：成功，apksigner v2/v3 验证通过；签名 APK 拷至 `release/android/FileWorkstation-arm64.apk`（19,582,280 B），SHA-256 `92b75600e23973d8be5a5d145de8ca52207033cc1d5d3f8e45503817d88febd4`。产物不入交付口径。 |
| GUI 冷启动（有效文件） | `--quick-convert --source "测试 文件 (1).png"`（真实文件，中文+空格+括号）；Win32 窗口枚举 + UIAutomation | **已验证**：进程 1 个；主窗 visible=False；小窗「快速转换」visible=True；UIA 读到文件行含完整路径。 |
| GUI 二次唤起（有效文件） | 同进程下再以 `--source "第二 文件 (2).png"` 启动 | **已验证**：启动者退出、仍单进程同 pid；文件行替换为第二文件。 |
| GUI 冷启动（全部无效） | `--quick-convert --source "<不存在>1.png" --source "<不存在>2.pdf"`（双 `--source`，均不存在） | **已验证**（§6 Part A）：小窗出现、主窗隐藏，UIA 读到无效路径原文 `…\fwq7test2\fwq7-nope-1.png`（对错误文案字面「不存在」的 UIA 检索为 0 命中，故只声称路径原文上屏，不声称具体错误文案）；关窗后进程退出。 |
| GUI 热会话（主程序先开） | 先普通启动主程序，等待主窗可见；再以 `--quick-convert --source <有效 png>` 启动；枚举 + `GetForegroundWindow`；WM_CLOSE 小窗 | **已验证**（§6 Part B）：启动者退出、仍单进程；小窗出现且 `GetForegroundWindow` 即小窗（聚焦成立）；主窗保持可见（热会话不隐藏主窗，合代码）；关小窗后进程存活、主窗仍可见（仅关小窗成立）。 |
| GUI 冷会话关窗退出 | WM_CLOSE 快速转换小窗（冷启动会话） | **已验证**：两轮均于 1 秒内进程退出；冒烟后无残留进程、临时文件已清理。 |
| 转换忙时关窗拦截 | — | **代码路径，未冒烟验证**（§2：未驱动页面进入 busy 态）。 |
| Explorer 右键（单文件/多选）菜单位置、设置页点击流、移动改名修复 | — | **未验证**（§5.1：无头环境无法驱动 Explorer 菜单与 GUI 点击）。 |

命令输出摘录（本轮复跑的真实尾行/关键行，逐字粘贴；长输出以 `…` 省略中间同形行）：

```
$ cargo test --workspace   # exit 0；33 个套件全 ok（本轮计数：passed=60 failed=0 ignored=1）
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
$ cargo test -p fileworkstation shell_roundtrip -- --ignored --nocapture
test windows_integration::tests::shell_roundtrip_enable_disable ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 17 filtered out; finished in 0.02s
$ cargo test -p fileworkstation windows_integration
test result: ok. 4 passed; 0 failed; 1 ignored; 0 measured; 13 filtered out; finished in 0.00s
$ cargo clippy --workspace --all-targets   # exit 0, error 行数 0
warning: `fw-core` (manifest) generated 2 warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.19s
$ npm run build
✓ built in 295ms
```

注册表遍历摘录（enable 态，逐扩展名 `reg query …\shell\FileWorkstation.QuickConvert /s` 后提取标签行与 command 行；exe 为往返测试二进制路径）：

```
=== reg loop mode=ENABLED count=36 ===
.png PRESENT label=[(Default)    REG_SZ    使用 FileWorkstation 快速转换...]
.png command=[(Default)    REG_SZ    D:\fw-target\debug\build\fileworkstation\976987606801e049\out\fileworkstation_lib-976987606801e049.exe --quick-convert --source "%1"]
.jpg PRESENT label=[(Default)    REG_SZ    使用 FileWorkstation 快速转换...]
.jpg command=[(Default)    REG_SZ    D:\fw-target\debug\build\fileworkstation\976987606801e049\out\fileworkstation_lib-976987606801e049.exe --quick-convert --source "%1"]
.jpeg PRESENT …
…（中间 32 个扩展名同形输出，均 PRESENT 且 command 模板一致）…
.yml PRESENT label=[(Default)    REG_SZ    使用 FileWorkstation 快速转换...]
.yml command=[(Default)    REG_SZ    D:\fw-target\debug\build\fileworkstation\976987606801e049\out\fileworkstation_lib-976987606801e049.exe --quick-convert --source "%1"]
SUMMARY present=36 absent=0 total=36
```

```
=== reg loop mode=DISABLED count=36 ===
.gz ABSENT exit=1
.json ABSENT exit=1
…
.yml ABSENT exit=1
SUMMARY present=0 absent=36 total=36
```

他应用 verb 快照（运行后；运行前同文件 `diff` 为空）：

```
HKEY_LOCAL_MACHINE\Software\Classes\SystemFileAssociations\.png\shell\setdesktopwallpaper
    (Default)    REG_EXPAND_SZ    @%SystemRoot%\system32\stobject.dll,-417
    MultiSelectModel    REG_SZ    Player
    NeverDefault    REG_SZ

HKEY_LOCAL_MACHINE\Software\Classes\SystemFileAssociations\.png\shell\setdesktopwallpaper\Command
    (Default)    REG_EXPAND_SZ    %SystemRoot%\Explorer.exe
    DelegateExecute    REG_SZ    {ff609cc7-d34d-4049-a1aa-2293517ffcc6}
```

GUI 冒烟关键行摘录（Part A 全部无效冷启动 / Part B 热会话，窗口枚举与前台窗口）：

```
=== PART A: all-invalid cold launch ===
launcher pid=61588
quick window appeared after 1s
pid=61588 mainTitle=[快速转换]
  win hwnd=3866824 visible=False title=[Local File Workstation]
  win hwnd=133041682 visible=True title=[快速转换]
UIA needle hits=1
UIA hit: C:\Users\85909\AppData\Local\Temp\fwq7test2\fwq7-nope-1.png
PART A process exited after 1s
PART A cold-exit=True
=== PART B: warm session (main first, then quick) ===
second launcher exited=True
  win hwnd=133172754 visible=True title=[快速转换]
  win hwnd=8719244 visible=True title=[Local File Workstation]
  fg hwnd=133172754 pid=31716 title=[快速转换]
PART B process alive after quick close=True
```

> **终审修复（2026-12-14）**：修复四项——`Icon` 改为 `command` 写入后尽力写入（失败只记录、值整体引用 `"<exe>,0"`）、盘符根路径 `D:\` 脱尾斜杠、音频比特率非 MP3 时标注「仅 MP3 有效」并禁用、设置页部分注册（已关联扩展名 <36）时显示修复按钮。复跑：`cargo test -p fileworkstation windows_integration`（5 passed / 1 ignored，新增 `verb_icon_value` 单元测试）、`cargo clippy -p fileworkstation`（exit 0，`windows_integration.rs` 无新告警）、`npm run build`（通过，vue-tsc strict）；`#[ignore]` 注册表往返测试未重跑（仅 Icon 写入顺序/格式变更，enable/disable 语义不变，原往返结论仍有效）。

## 7. 已知限制

- 静态 verb `%1` 只传首个文件：Explorer 多选右键实际只得到一个文件，其余靠窗口内「添加文件」（代码路径，未冒烟验证）或命令行重复 `--source`（§4）。真多选需 COM 扩展，后续项。
- Win11 新式一级菜单不展示本方案的 verb（需包身份，§5.2）；当前入口位于旧式菜单路径（「显示更多选项」），实际位置未实测（§5.1）。
- Task 1（参数/命名纯函数）：`--source` 标记去重、大小写不敏感路径去重、悬空符号链接占用判定三项延后 minor。
- Task 2（workflow runner）：runner 测试缺少字节数断言一处 minor。
- Task 3（`quick_convert_run`）：`allow_overwrite` 仅对 image/media/data 生效，其余类别靠自动编号防覆盖；取消检查仅在开始前（预检）一处 minor。
- Task 4（注册表模块）：`Icon` 写入失败即整体失败（fatal）；enable 中途失败的半注册状态语义（部分扩展名已写、返回错误，下次 enable 幂等覆盖）两项 minor。
- Task 5（单实例/窗口编排）：`emit` 先于前端加载的竞态靠 `take_quick_files` 取走式兜底消解（已知延后项）；小窗关闭后 100ms 退出延迟一处 minor。忙状态关窗拦截未冒烟（§2）。
- Task 6（小窗页面/设置页）：盘符根路径的字段拼装问题、`replace` 与忙碌态竞态、数字输入钳制三项延后 minor；窗口内「添加文件」补选未冒烟（§4）。
- 注册表往返测试的运行前提：已做前置保护（已注册指向其它 exe 则中止）；但进程被强杀时守卫不执行、可能残留，清理法见测试注释（§6）。
- 既有无关 flake：`fw-hash-tool` 两测试共用临时文件导致并行竞态偶发失败（§6），不在本期修复范围，建议后续给每个测试分配独立临时目录。
- 便携性提醒：注册表只保存启用时的 exe 路径；移动/改名 exe 后右键入口失效，需在设置页点「修复」重新写入（代码路径，未冒烟验证，见 §5.1）。

## 8. 修改文件清单

实现部分以 `c8507b6` 为终点，`git diff --shortstat 48c4f5c..c8507b6` = **12 files changed, 2192 insertions(+), 14 deletions(-)**；逐文件精确增删（`git diff --numstat 48c4f5c..c8507b6`）：

| 文件 | + | − | 说明 |
|---|---|---|---|
| `Cargo.lock` | 18 | 0 | 单实例插件依赖锁定 |
| `crates/workflow/Cargo.toml` | 3 | 0 | |
| `crates/workflow/src/runner.rs` | 69 | 4 | PDF→TXT 接 `extract_pdf_text`，删过期「未实现」分支 |
| `src-tauri/Cargo.toml` | 1 | 0 | `tauri-plugin-single-instance` |
| `src-tauri/capabilities/default.json` | 3 | 2 | 小窗口 capability（`c9ef0a4` 补名单） |
| `src-tauri/src/lib.rs` | 320 | 4 | 单实例回调、窗口编排、`quick_convert_run` 与 `shell_integration_*` 命令 |
| `src-tauri/src/quick_args.rs` | 545 | 0 | 参数解析纯函数、输出命名、单元测试 |
| `src-tauri/src/windows_integration.rs` | 528 | 0 | 注册表 FFI 与状态/启停逻辑（本身不含往返测试，该测试在交付提交计） |
| `src/router/index.ts` | 2 | 0 | `/quick-convert` 路由 |
| `src/services/api.ts` | 30 | 0 | 前端命令封装 |
| `src/views/QuickConvertView.vue` | 557 | 0 | 快速转换小窗页面 |
| `src/views/SettingsView.vue` | 116 | 4 | 设置页 Windows 集成 tab |

交付提交 `7b6f897` 小计：**2 files changed, 152 insertions(+), 0 deletions** —— `docs/PHASE6_QUICK_CONVERT.md` 新增（本节计入前为 118 行）与 `src-tauri/src/windows_integration.rs` 的 `#[ignore]` 注册表往返测试（+34 行，含于该文件相对基线总计 +562 之内；fix round 1 又修改该测试守卫逻辑，增删计入 fix 提交）。本报告（fix round 1 修订版）与该测试守卫修正构成 fix round 1 提交，与上两个小计分开统计。

`release/` 下产物（`FileWorkstation.exe` 与 `FileWorkstation-arm64.apk`）按仓库约定不入 git，仅留盘并在本报告记录 SHA-256（§6）。

---

# 增补（2026-12-15）：右键格式子菜单直转 + 文件夹右键

交互升级为：右键文件 →「使用 FileWorkstation 快速转换」子菜单直接列可转格式（排除同格式），点格式即无窗口直转（`--quick-convert-direct --source "%1" --format <ext>`，默认参数：图片质量 90 / 音频 128kbps / 视频 CRF 23，输出同目录 `_converted` 自动编号，任务照常落库）；子菜单最后一项「自定义参数（打开窗口）...」打开快速转换小窗。多文件混合选择、格式不匹配、右键文件夹（`Directory` 与 `Directory\BackGround` 两个 verb）时回退到小窗界面，文件夹会展开其直属文件。设置页已注册状态下常驻“重新注册”按钮，可把旧版单项菜单一键升级为子菜单格式。

无窗口直转的执行路径：冷启动且本机无其他实例时主实例在拉起窗口前直接转换后退出；已有实例运行时副进程经单实例插件把直转请求转发给主实例后台执行（不弹窗口）。静态 Verb 多选仍只传首文件，命令行重复 `--source` 支持多文件。Explorer 菜单点击本身未在自动化环境中 端到端点通（菜单弹窗自动化不可靠），直转命令路径本身已实测（冷/热两种）。
