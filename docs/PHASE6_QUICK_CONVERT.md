# Phase 6 交付报告：Windows 资源管理器右键快速转换（QuickConvert）

日期：2026-12-14。基线 `48c4f5c`，实现提交 `9d4181c` … `c9ef0a4`（共 7 个，见 §8），本次交付提交补交付文档与注册表往返集成测试。

设计依据：`docs/superpowers/specs/2026-12-14-quick-convert-design.md`。

## 1. 参数协议

启动参数：`--quick-convert --source <path> [--source <path> ...]`

- 由纯函数 `parse_quick_args`（`src-tauri/src/quick_args.rs`）解析：识别 `--quick-convert` 后收集全部 `--source` 的值，路径按 OS 原样取（Windows 引号由系统解析，不做空格拆分），中文/空格/括号/UTF-8 均可。
- 逐条校验：路径存在且为文件、去重保序；不存在/异常的路径进 `errors`（逐条列明），不中断整批。全部无效时仍开小窗展示错误列表，不静默退出。
- 无 `--quick-convert` 时忽略多余参数，普通双击启动行为不变。

## 2. 单实例 / IPC（实际采用路径）

采用官方 `tauri-plugin-single-instance`（`src-tauri/src/lib.rs` 中 Builder 首个插件），设计中备选的“自写互斥 + inbox 文件轮询”未采用、未并存：

- 冷启动：`run()` 先解析自身 argv；setup 时若带 `--quick-convert`，隐藏主窗口、创建 `quick-convert` 小窗口（标签「快速转换」），批次写入 `AppState` 待取队列，标记 `quick_session = true`。
- 前端取数：小窗页面挂载时调命令 `take_quick_files()` 取走并清空待取批次（载荷 `{files, errors}`，类型 `QuickBatch`）。
- 二次唤起：单实例插件回调在已运行实例中解析新 argv，写入待取批次、emit 事件 `quick-convert:files`（同载荷）并聚焦/创建小窗口。新批次**替换**当前文件列表（不追加）。
- 关窗语义：转换中关小窗由前端 `quick_set_busy` 上报忙状态，Rust 侧先拦截并由页面确认后才放行；冷会话（快速转换启动）确认关窗即退出进程；主程序先开的会话仅关小窗、主程序继续运行。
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
- `disable` 仅 `RegDeleteTree` 本应用的 `FileWorkstation.QuickConvert` 子键（逐扩展名），不动其它应用/系统的任何键值。
- 状态判定：首个扩展名（`.png`）的 verb 键存在即视为已注册；从其 `command` 解析 exe 路径，`path_valid` = 文件存在且 canonicalize 后与当前 exe 相同。移动/改名 exe 后设置页显示路径失效并提供「修复」（即重新 enable 覆盖）。
- 非 Windows 平台：命令安全降级（`available=false`、enable/disable 返回错误），不写任何注册表。

## 4. 多选实测结论

- **静态 Verb 的 `%1` 已知限制：资源管理器多选右键只传入第一个文件。** 这是静态 verb 命令模板的固有行为（没有多选占位符），本期如实接受并在窗口内以「添加文件」按钮补足；不在转换中途合并多次唤起（每次右键 = 新批次、替换列表）。
- 已实测的多文件路径（2026-12-14，本报告 §7 GUI 冒烟）：
  - 命令行协议支持 `--source` 重复多文件（`parse_quick_args` 多文件/去重/不存在用例由单元测试覆盖，全量测试通过）。
  - GUI 冷启动单文件 + 运行中二次唤起另一文件：单进程内批次替换，小窗文件行随之更新（UIAutomation 读到新文件名行）。
- **真实资源管理器多选右键 未验证**：无头环境无法可靠驱动 Explorer 上下文菜单，未声称通过；补选路径为窗口内「添加文件」（代码审查通过，Task 6）与命令行重复 `--source`。真正的多选直传需要 `IContextMenu` COM 扩展，列为后续项（见 §6 同类评估）。

## 5. Win11 新旧菜单实测与 IExplorerCommand 评估

### 5.1 本期实测/未验证边界（如实记录）

- 已验证：enable 后 HKCU 下 36 个 verb 键真实存在、`command` 指向当前 exe（注册表往返集成测试断言 + `reg query` 人工核对）；disable 后键全部消失（`reg query` 输出「系统找不到指定的注册表项」），且只删本应用子键。
- 未验证：Win11 菜单中实际出现位置（新式一级菜单 / 「显示更多选项」旧菜单）——无头会话无法交互式打开 Explorer 右键菜单，未做声称。静态 verb 注册在 `SystemFileAssociations\<ext>\shell` 下，按 Windows 机制该位置属于旧式上下文菜单（Win11 上经「显示更多选项」到达）；新式一级菜单不展示未打包的 shell verb，此为平台机制推论而非本次实测结论。
- 未验证：设置页 GUI 点击流（确认弹窗 → 启用 → 状态行刷新）、移动/改名 exe 后设置页 `path_valid` 提示与修复的端到端点击路径——状态判定逻辑由往返测试断言覆盖，GUI 点击未在无头环境执行。
- 未验证：禁用后菜单消失对其它应用菜单无影响的 Explorer 层表现（注册表层已证明仅删本应用子键）。

### 5.2 IExplorerCommand 评估（仅评估，未实现）

目标：进入 Win11 新式一级菜单、一次拿到全部多选文件、支持图标与子菜单。关键要求与冲突点：

- **原生 COM DLL（进程内）**：新式菜单扩展必须是实现 `IExplorerCommand` + `IClassFactory` 的 in-process COM 服务器（导出 `DllGetClassObject` 等），由资源管理器进程 `explorer.exe` 直接加载。Rust 可经 `windows` crate 手工实现 COM 接口，但需自己维护 vtable/引用计数与 `DllRegisterServer` 导出；Tauri 应用本身（WebView2 前端 + Rust 主 exe）不能直接充当该 DLL，DLL 内只能回调参数或经命名管道把文件列表转交主 exe。
- **多选传递**：`IExplorerCommand::Invoke` 收到的是全部选中项（`IObjectArray`），可一次传全——这是静态 verb 解决不了、COM 方案的核心收益；子菜单经 `GetSubCommands`（`IEnumExplorerCommand`），图标经 `GetIcon`。
- **注册与包身份**：未打包的逐用户 COM 注册（`HKCU\Software\Classes\CLSID\{...}` + `SystemFileAssociations` 关联）只能出现在旧式菜单。Win11 新式一级菜单要求应用包身份：正式做法是 MSIX，或“稀疏包（Sparse Package）”——一个仅含 `windows.fileExplorerContextMenus` 扩展声明的 MSIX 包、指向 exe 所在目录的外部位置，安装后 Explorer 才把该 verb 提升到新式菜单；稀疏包部署需要签名与安装动作（逐用户部署一般无需管理员，但需要信任签名证书/开发者模式等条件），明显超出“拷个 exe 就能用”的当前分发模型。
- **更新/卸载**：DLL 被 Explorer 常驻加载 → 文件被锁，覆盖升级需等待 Explorer 重启或写下次启动替换；卸载必须先注销 CLSID/包再删文件，残留注册会留下失效菜单项（explorer 会忽略加载失败，体验仍是脏菜单）。版本漂移（exe 已更新、DLL 仍旧）需要额外的兼容策略。
- **与单 EXE 便携的冲突**：单文件分发被打破——需要随附 DLL（及稀疏包清单）。可行折中路径（后续若做）：把小体积 COM DLL 以字节形式嵌入 exe，设置页首次启用时解压到 `%LOCALAPPDATA%\FileWorkstation\shell\` 后逐用户注册 CLSID（先只保证旧式菜单 + 真多选），exe 升级时比对版本戳、必要时提示重启 Explorer 或重新解压注册；稀疏包（新式菜单）作为第二阶段单独评估部署成本。本期维持静态 verb + 窗口内补选的交付口径，新式菜单列后续项。

## 6. 自动化与冒烟测试结果（2026-12-14 本机）

| 项 | 命令/方法 | 结果 |
|---|---|---|
| Rust 单元+集成测试 | `cargo test --workspace` | 最终全绿：60 passed / 0 failed / 1 ignored（33 个测试二进制套件全部 ok）。注：首轮出现 1 例失败（`fw-hash-tool` 的 `known_vectors_abc`），15 次循环复现 2 次后定性为**既有 flake**：该 crate 两个测试共用同一临时文件路径（`crates/hash-tool/src/lib.rs:143` 的 `fw_hash_tests/abc.txt`）并行写读竞态，与本次 Phase 6 改动无关（该 crate 不在本期 diff 内）。 |
| Clippy | `cargo clippy --workspace --all-targets` | 0 error；34 条 warning 行均为既有问题，新模块文件（`quick_args`/`windows_integration`）无告警。 |
| 前端构建 | `npm run build`（vue-tsc + vite） | 通过。 |
| 注册表往返集成测试 | `cargo test -p fileworkstation shell_roundtrip -- --ignored --nocapture` | 通过（1/1）：enable → `registered && path_valid && exe_path == current_exe` 且 36 个扩展名 → disable → 未注册；测试带作用域守卫，断言失败也会执行 disable。 |
| 注册表清理证据 | `reg query HKCU\...\SystemFileAssociations\.<ext>\shell\FileWorkstation.QuickConvert /s`（png/pdf/zip/mp4） | 4 个全为「系统找不到指定的注册表项」（exit 1），无残留。 |
| Windows release | `npx tauri build --no-bundle`（`CARGO_TARGET_DIR=D:/fw-target`，构建前 touch `src-tauri/build.rs` 避免前端嵌入陈旧） | 成功；产物拷至 `release/FileWorkstation.exe`（87,890,432 B），SHA-256 `a593ec817488205140039800249ca80de631683ee4c048e6477190402536b1f9`。 |
| Android release | `npx tauri android build --target aarch64` + `scripts/sign-android.ps1` | 成功（仅验 Windows-only 命令 cfg 降级不破构建）；签名 APK 拷至 `release/android/FileWorkstation-arm64.apk`（19,582,280 B），SHA-256 `92b75600e23973d8be5a5d145de8ca52207033cc1d5d3f8e45503817d88febd4`（apksigner v2/v3 验证通过）。 |
| GUI 冒烟（冷启动） | 以 `--quick-convert --source "测试 文件 (1).png"`（真实文件，中文+空格+括号）启动 release exe；Win32 窗口枚举 + UIAutomation | 进程 1 个；主窗口 `Local File Workstation` visible=False（已隐藏）；小窗「快速转换」visible=True；UIA 读到文件行 `测试 文件 (1).png C:\Users\...\fwq7test\测试 文件 (1).png`。 |
| GUI 冒烟（二次唤起） | 再次以 `--source "第二 文件 (2).png"` 启动同一 exe | 第二启动者进程自行退出（单实例转发），仍为同一进程（pid 不变）；UIA 文件行替换为 `第二 文件 (2).png ...`——批次替换与聚焦成立。 |
| GUI 冒烟（关窗退出） | 对「快速转换」窗口发送 WM_CLOSE | 进程 1 秒内退出（冷会话语义成立）；冒烟后无残留进程（`FileWorkstation` 计数 0），临时测试文件已清理。 |
| Explorer 右键多选 / Win11 菜单位置 / 设置页点击流 / 移动改名修复 | — | **未验证**（见 §4/§5.1，无头环境无法可靠驱动 Explorer 菜单与设置页点击，已如实标注，未作通过声称）。 |

## 7. 已知限制

- 静态 verb `%1` 只传首个文件：Explorer 多选右键实际只得到一个文件，其余靠窗口内「添加文件」或命令行重复 `--source`（§4）。真多选需 COM 扩展，后续项。
- Win11 新式一级菜单不展示本方案的 verb（需包身份，§5.2）；当前入口位于旧式菜单路径（「显示更多选项」），实际位置未实测（§5.1）。
- Task 1（参数/命名纯函数）：`--source` 标记去重、大小写不敏感路径去重、悬空符号链接占用判定三项延后 minor。
- Task 2（workflow runner）：runner 测试缺少字节数断言一处 minor。
- Task 3（`quick_convert_run`）：`allow_overwrite` 仅对 image/media/data 生效，其余类别靠自动编号防覆盖；取消检查仅在开始前（预检）一处 minor。
- Task 4（注册表模块）：`Icon` 写入失败即整体失败（fatal）；enable 中途失败的半注册状态语义（部分扩展名已写、返回错误，下次 enable 幂等覆盖）两项 minor。
- Task 5（单实例/窗口编排）：`emit` 先于前端加载的竞态靠 `take_quick_files` 取走式兜底消解（已知延后项）；小窗关闭后 100ms 退出延迟一处 minor。
- Task 6（小窗页面/设置页）：盘符根路径的字段拼装问题、`replace` 与忙碌态竞态、数字输入钳制三项延后 minor。
- 既有无关 flake：`fw-hash-tool` 两测试共用临时文件导致并行竞态偶发失败（§6），不在本期修复范围，建议后续给每个测试分配独立临时目录。
- 便携性提醒：注册表只保存启用时的 exe 路径；移动/改名 exe 后右键入口失效，需在设置页点「修复」重新写入（逻辑已实现，端到端点击未验证，见 §5.1）。

## 8. 修改文件清单（基线 `48c4f5c` → 本次交付）

交付前 7 个实现提交（`9d4181c`、`9dc8577`、`72c771d`、`92a61d4`、`91aeb2a`、`c9ef0a4`、`c8507b6`）共 12 个文件 +2192/-14；本次交付追加 `windows_integration.rs` 的注册表往返集成测试与本文件。`git diff --stat 48c4f5c..HEAD`（实现部分）：

| 文件 | 变化 |
|---|---|
| `Cargo.lock` | +18（单实例插件依赖锁定） |
| `crates/workflow/Cargo.toml` | +3 |
| `crates/workflow/src/runner.rs` | +73/-（PDF→TXT 接 `extract_pdf_text`，删过期「未实现」分支） |
| `src-tauri/Cargo.toml` | +1（`tauri-plugin-single-instance`） |
| `src-tauri/capabilities/default.json` | +5/-（小窗口 capability；后续 `c9ef0a4` 补名单） |
| `src-tauri/src/lib.rs` | +324/-（单实例回调、窗口编排、`quick_convert_run` 与 `shell_integration_*` 命令） |
| `src-tauri/src/quick_args.rs` | +545（参数解析纯函数、输出命名、单元测试） |
| `src-tauri/src/windows_integration.rs` | +528（注册表 FFI 与状态/启停逻辑）+ 本次交付的往返集成测试 +34 |
| `src/router/index.ts` | +2（`/quick-convert` 路由） |
| `src/services/api.ts` | +30（前端命令封装） |
| `src/views/QuickConvertView.vue` | +557（快速转换小窗页面） |
| `src/views/SettingsView.vue` | +120/-（设置页 Windows 集成 tab） |
| `docs/PHASE6_QUICK_CONVERT.md` | 本文件（交付时新增） |

`release/` 下产物（`FileWorkstation.exe` 与 `FileWorkstation-arm64.apk`）按仓库约定不入 git，仅留盘并在本报告记录 SHA-256（§6）。
