# Release Notes — Local File Workstation（候选发布版说明）

> 状态：**Release Candidate 前质量审计完成，待 P1 修复后定版**（见 PHASE5_AUDIT_REPORT.md）。本文件为随附说明草案。

## 产物
- Windows：`release/FileWorkstation.exe`（83 MB，单文件，双击运行；含 FFmpeg LGPL 瘦身包，首启自动解压到数据目录，全程离线）
- Android：`release/android/FileWorkstation-arm64.apk`（18 MB，arm64-v8a，**已签名**）

## 系统要求
- Windows 10 1803+ / Windows 11（需系统 WebView2 Runtime，Win11 自带；普通用户权限即可，不需管理员）
- Android：arm64-v8a 设备，Android 7+（minSdk 24）；🔴 真机兼容性待 P1 验证（见 KNOWN_ISSUES）

## 已支持（真实引擎，非占位）
图片互转/缩放/旋转/裁剪/质量、音频转码、视频转码/提取音轨、PDF 合并/提取/拆分/信息/旋转/重排/文本提取/压缩、数据互转(JSON/XML/CSV/TSV/YAML)、ZIP/TAR 安全解压、文档 MD↔HTML↔TXT 与 DOCX/EPUB 提取、字体信息(TTF/OTF)、哈希五算法、文件签名识别、JPEG EXIF 查看与清理、文本编码检测、工作流（识别→哈希→转换→校验→报告）。

## 已知限制（完整清单见 KNOWN_ISSUES.md）
Android 无 FFmpeg（音视频不可用）；DOC/XLS/PPT/ODT 完整转换、HEIC/AVIF、7Z/RAR 解压、字体转换与 PDF 图片提取不在本版提供（见 KNOWN_ISSUES）；H.264 无 x264（LGPL 限制）、WOFF2 只识别不解析；PDF 压缩为结构层压缩。

## 隐私与离线
完全离线：无账号、无遥测、无自动更新、无运行时下载引擎、不上传文件。任务与设置仅保存在本机数据库。

## 第三方声明
引擎与许可证见 ENGINE_LICENSE_AUDIT.md 与 engines/manifests/。FFmpeg 源码：github.com/FFmpeg/FFmpeg（n8.1 分支）；构建方 BtbN/FFmpeg-Builds（lgpl 变体）。签名密钥（signing/）由项目方自行保管，不随包分发。

## 升级注意
覆盖安装同签名即可保留数据；误删 FileWorkstation_Data/便携目录将清空本地历史（不影响产出文件）。
