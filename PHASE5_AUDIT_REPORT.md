# Phase 5 项目审计报告（发布前质量审计）

> 审计日期：2026-12-13 · 范围：代码/测试/实际运行/双端产物 · 原则：先审计再修复，本报告不含代码改动

## 1. 审计结论摘要

**结论：暂不建议直接宣布 Release Candidate；存在 0 个 P0，但有 2 个 P1 需修复后才可 RC。**

- 自动化测试：`cargo test --workspace` **37/37 通过**（本机实测复跑）；前端构建通过。
- Windows 单 EXE（83MB）在中文+空格路径、移动后、便携模式、双开下均正常启动（实测）✨
- Android APK（18MB，已签名 v2/v3）静态审计通过；但**真机安装/启动/SAF 未验证**（本机无设备），且 **SAF 插件未真正注册到 MainActivity**（见 P1-1）。
- 离线：无遥测/更新/远程 API/运行时下载引擎（代码与依赖双查实证）✅
- 安全：无命令注入拼接、插件最小化、解压三重防护实测有效；有覆盖保护与 CSP 两项待加固（P2）。

## 2. 仓库现状（审计0）

- Git：main 分支，4 次阶段提交（4289ec0 → c01a470 → 732fe4d → 3da6919），工作区干净。
- 结构：Rust workspace 15 crate（converters-* ×8 + core/error/storage/file-detection/engine-manager/task-manager/workflow/hash-tool）+ Vue 前端 + Tauri 外壳；源码约 5.5k 行。
- 文档债务：根 `README.md` 仍是脚手架模板；`crates/core` 仍是占位聚合 crate（无实现）；`resources/licenses/` 为空（许可证原文未落盘，清单在 manifests 中）；`docs/Phase1验收报告.md` 已累积 Phase 2–4 增补。→ P3 文档项一并记录。

## 3. 关键发现（按严重程度）

### P1（阻断 RC）
- **P1-1 Android SAF 未真正可用**：`FileAccessPlugin.kt` 只是 object 骨架，未在 MainActivity 注册 ActivityResult 回调，也无 JS↔Kotlin 桥。当前选文件走 tauri-plugin-dialog（桌面文件对话框的 Android 适配），`content://` 只出现在 Kotlin 层，前端看不到 URI —— 但真机上 dialog 返回路径的可用性、URI 授权持久化、大文件拷临时文件均未验证。且本机无真机/模拟器，Android 各项动态验收（安装、冷启、任务恢复、ABI 兼容）全部**未执行**，不能宣称通过。
- **P1-2 干净环境验收未完成**：单 EXE 在本机隔离目录验证通过，但「未装开发环境/第三方软件的干净 Windows」未测；另外单 EXE 依赖系统 WebView2 Runtime（本机有 158/159），缺失时 Tauri 窗口的降级/提示路径未验证。音视频首启解压到 AppData 已实测，但移动 exe 到 U 盘（FAT32/只读盘）未测。

### P2（RC 前建议修复）
- **P2-1 输出文件无覆盖保护**：各转换器直接 `File::create/write` 覆盖同名文件；用户手滑选到原文件路径会毁原文件（数据安全）。图片转码在输出==输入时更危险。
- **P2-2 CSP 为 null**：`tauri.conf.json` 未设内容安全策略；虽无远程资源加载，但纵深防御应设最小 CSP。
- **P2-3 `cargo clippy` 有 1 个 error**（fw-storage 假循环 `loop { return }` 风格问题）+ 若干 warning；CI 门禁角度应清零。
- **P2-4 任务并发配置未真正调度**：`max_concurrency` 仅存储/回显，`run_task` 为同步执行，批量靠前端顺序提交——大文件批量时 UI 假死风险（前端等待单个 invoke 完成）。
- **P2-5 字体名语言匹配粗糙**：`font_info` 取首个同 name_id 项，未优先中文/英文语言标签，中文系统字体可能取到非预期语言名。

### P3（体验/文档）
- UI 标签与实现不一致：图片分类仍标「裁剪/元数据清理」为开发中（实际裁剪/旋转已实现，但**元数据清理未实现**，标签把两件事混在一起）；「图片压缩（质量控制）」标开发中（质量参数实际可用）——两处需拆开标注。
- MediaToolView 未暴露采样率/声道/CRF 控件（引擎支持，UI 未给）→ 功能有了入口没有（P3）。
- 转换完成无「打开输出/定位文件」快捷入口；错误提示混用 `alert()`。
- 视频 fps 参数不支持（引擎未映射 `-r`/`fps` 过滤器），任务书 §6.3 的帧率调整如实标不支持。
- PDF 文本提取/旋转/重排/压缩、文档 DOC/XLS/PPT/ODT、7Z/RAR、编码检测、字体转换：均为如实标注的未实现项（见 FEATURE_TEST_MATRIX）。
- 文档：README 模板未替换、licenses 目录空、core 占位 crate。

## 4. 各审计项结论速览

| 审计项 | 结论 | 证据 |
|---|---|---|
| 功能完整性 | 已标记可用的均有真实测试；2 处标签与实现不一致（P3） | FEATURE_TEST_MATRIX |
| Windows 单 EXE | 本机隔离/中文空格路径/移动/便携/双开 ✅；干净机 ❌ 未测（P1） | 实测日志 |
| Android | 静态 ✅（签名/ABI/权限）；动态全未测（P1） | aapt/apksigner 实查 |
| 离线 | ✅ 无遥测/更新/下载/远程调用（代码+依赖+exe 字符串三查） | 见 SECURITY/PHASE5 |
| 安全 | 命令注入无 ✅；覆盖保护/CSP 待加固 P2 | SECURITY_AUDIT |
| 性能稳定性 | 200MB 流式哈希 ~0.14s、720p 转码 23x、取消杀进程路径存在、损坏输入被拒 ✅；并发调度未落地 P2 | PERFORMANCE |
| 许可证 | FFmpeg LGPL 实测合规；其余 MIT 系；原文未落盘 P2 | ENGINE_LICENSE_AUDIT |

## 5. 建议修复顺序（待确认后执行）

1. P1-1：SAF 注册到 MainActivity + dialog 路径真机/模拟器验证（需设备或模拟器环境，当前环境不具备则降级为「Android 功能受限发布」并在设置页明确标注）。
2. P1-2：干净机/无 WebView2 降级验证（需第二台机器或虚拟机；无条件时在 RELEASE_NOTES 声明系统前置）。
3. P2-1/2/3/4 一并修（覆盖保护、CSP、clippy 清零、并发调度改为后台任务）。
4. P3 标签与文档订正。

> 本报告为审计阶段产物，未改任何业务代码。修复阶段按上述优先级逐项带测试进行。
