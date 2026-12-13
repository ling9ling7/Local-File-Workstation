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
