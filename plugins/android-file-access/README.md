# Android 文件访问插件（SAF）

任务书 5.2：Android 必须用 Storage Access Framework，不得把 `content://` 当普通路径。

## 设计

- Kotlin 插件负责：系统文件选择器、URI 读取/写入、保存位置选择、URI 授权持久化、临时文件管理。
- Rust Core 只认真实文件路径：Kotlin 层把 URI 内容**流式**拷到 cache 临时文件（大文件不全量进内存），Core 处理完再拷回目标 URI。
- Windows 端直接用真实路径，不走此插件（Platform 层隔离）。

## API（Tauri command 命名，待 Phase 2 完整实现）

- `pick_files` → 返回临时文件路径列表
- `pick_save_location` → 返回目标 URI 的临时占位路径
- `persist_uri` / `release_uri` → 授权管理

## 状态

Phase 1：工程已生成（`src-tauri/gen/android`），SAF 选择器骨架见
`src-tauri/gen/android/app/src/main/java/com/fileworkstation/app/FileAccessPlugin.kt`。
完整读写需真机/模拟器验证，本期不冒充已完成。
