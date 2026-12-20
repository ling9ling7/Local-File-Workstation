# 第三方组件许可证审计（Phase 5）

> 原则：按实际构建配置判定，不按项目名猜。所有外置引擎必须有 manifest 登记。

## 集成中组件

| 组件 | 版本（构建锁定） | 仓库 | 许可证 | 使用方式 | 修改源码 | 预编译二进制 | 须附声明/源码 | Win/Android |
|---|---|---|---|---|---|---|---|---|
| FFmpeg (BtbN lgpl-shared) | n8.1.4-18-g22b33bc196-20261212 | github.com/BtbN/FFmpeg-Builds（上游 FFmpeg/FFmpeg） | **LGPL（包内全文为准）**（实测 configure: `--disable-libx264 --disable-libx265 --disable-fdk-aac`，无 GPL 标志） | 外置子进程（ffmpeg/ffprobe + av dll），瘦身 zip 嵌入单EXE，SHA-256 与官方 checksums 核对一致 | 否 | **是**（BtbN 发布包，官方推荐构建方） | 须附 LGPL 声明 + 构建配置 + 提供源码获取方式 ✅（manifest 已登记，见缺口） | Win ✅ / Android ❌（未交叉编译） |
| image | 0.25.10 | github.com/image-rs/image | MIT OR Apache-2.0 | Rust crate 静态链接 | 否 | 否（源码构建） | 须附 MIT/Apache 声明 | 双 OS ✅ |
| rusqlite (bundled sqlite) | 0.39 | rusqlite 官方 | MIT | crate，SQLite C 源码随 crate 构建 | 否 | 否 | 附声明 | 双 OS ✅ |
| lopdf | 0.48 | github.com/J-F-Liu/lopdf | MIT | crate | 否 | 否 | 附声明 | 双 OS ✅ |
| zip-rs `zip` | 9.9 | github.com/zip-rs/zip2 | MIT | crate | 否 | 否 | 附声明 | 双 OS ✅ |
| tar（tar-rs） | 0.4.46 | github.com/composefs/tar-rs | MIT OR Apache-2.0 | crate | 否 | 否 | 附声明 | 双 OS ✅ |
| flate2 | 1.1 | rust-lang/flate2-rs | MIT OR Apache-2.0 | crate | 否 | 否 | 附声明 | 双 OS ✅ |
| ttf-parser | 0.25.1 | github.com/harfbuzz/ttf-parser | MIT OR Apache-2.0 | crate（零依赖） | 否 | 否 | 附声明 | 双 OS ✅ |
| yaml_serde | 0.10.7 | github.com/yaml/yaml-serde | MIT OR Apache-2.0 | crate（serde_yaml 官方维护 fork） | 否 | 否 | 附声明 | 双 OS ✅ |
| quick-xml | 0.42 | github.com/tafia/quick-xml | MIT | crate | 否 | 否 | 附声明 | 双 OS ✅ |
| csv | 1.4 | BurntSushi/rust-csv | MIT OR Apache-2.0 | crate | 否 | 否 | 附声明 | 双 OS ✅ |
| pulldown-cmark / htmd | 0.13 / 0.2 | 官方 | MIT OR Apache-2.0 | crate | 否 | 否 | 附声明 | 双 OS ✅ |
| sha2/sha1/md-5/blake3/digest | 0.11/0.11/0.11/1.8/0.11 | RustCrypto 等 | MIT OR Apache-2.0 | crate | 否 | 否 | 附声明 | 双 OS ✅ |
| Tauri 2 + wry/webview2-com | tauri 2.13 / wry 2.14 | tauri-apps | MIT OR Apache-2.0 | 框架（WebView2 为系统组件） | 否 | 系统 WebView2（Evergreen，非随包） | 附声明 | 双 OS ✅ |
| ncm2mp3-core | 0.3.2 | github.com/Johnserf-Seed/ncm2mp3 | Apache-2.0 | 纯 Rust crate 静态链接（`crates/converters-ncm` 包装适配） | 否（未改源码，仅适配包装） | 否（源码构建） | 须附 Apache-2.0 声明全文（见 `resources/licenses/ncm2mp3-core-APACHE-2.0.txt`） | 双 OS ✅ |
| music-geshizhuanhuan (MIT port) | workspace 0.1.1（移植锚点） | github.com/HRuiCcc/music-geshizhuanhuan | MIT | 纯 Rust 源码移植静态链接（`crates/converters-musicdecrypt` 逐算法移植上游 `music_unlock/ciphers.py` 与 `formats/qmc\|kgm\|kwm.py`；未引入上游二进制） | 移植自 Python 实现（算法语义一一对应，Rust 重写） | 否（源码构建） | 须附 MIT 声明全文（见 `resources/licenses/music-geshizhuanhuan-MIT.txt`）；酷狗公钥 `assets/kugou_key.xz` 为上游公开数据（xz 压缩，`lzma-rs` 运行时解压）；Kugo Music Converter（GPL-3.0）仅作功能对照，未引入其代码 | 双 OS ✅ |
| serde/serde_json/uuid/chrono/tokio 等传递依赖 | 见 Cargo.lock | — | MIT/Apache-2.0 为主 | crate | 否 | 否 | 随 Cargo.lock 可审计 | 双 OS ✅ |

## 未集成/已排除（避免分发风险）

| 组件 | 处置 | 原因 |
|---|---|---|
| FFmpeg GPL 变体（libx264/libx265/fdk-aac） | 🚫 禁用 | GPL/非自由会传染分发；已用 LGPL 变体替代，H.264 降级 libopenh264 |
| LibreOffice | ❌ 不集成 | 完整转换保真需要它，但体积（数百 MB～GB）与单 EXE 定位不兼容；文档完整转换列为不支持并在 UI 标注 |
| ImageMagick / MuPDF / PDFium / qpdf | 未评估未集成 | Phase 3 已用纯 Rust 方案覆盖基础需求；渲染级需求出现时再逐个审 LGPL/GPL/Apache 构建配置 |
| 7-Zip (p7zip) | 未集成 | LGPL 需单独核查其 7z.so 分发条款；且当前 zip/tar 已覆盖主流 |
| RAR 解压 | 🚫 不集成 | 解压算法本体为专有（unrar 许可限制再分发），UI 明确标许可证限制 |

## 缺口（P2 文档项）

1. **`resources/licenses/` 为空**：各 MIT/Apache 声明原文与 FFmpeg LGPL 全文及构建配置清单尚未落盘随包，正式分发前必须补齐（建议发布时从各 crate 仓库 `LICENSE*` 收集生成一个 THIRD_PARTY_NOTICES）。
2. FFmpeg 源码获取声明：LGPL 要求分发时能获得对应源码——manifest 已给仓库与版本，发布说明（RELEASE_NOTES）需写明「源码见 github.com/FFmpeg/FFmpeg 的 n8.1 分支 + BtbN 构建脚本仓库」。
3. Android 分发：FFmpeg 未进 Android，当前 APK 的原生分发物仅 tauri + 本项目 .so（MIT 系），无额外义务；将来若加 FFmpeg .so 必须 LGPL-only 交叉编译并重新登记。
