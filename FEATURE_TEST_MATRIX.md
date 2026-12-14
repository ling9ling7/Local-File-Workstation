# 功能测试矩阵（Phase 5 审计实测）

图例：✅ 已实现且有真实（非 Mock）自动化/实测证据 · ⚠️ 部分实现（注明限制）· ❌ 未实现（界面不挂入口，仅本文与 KNOWN_ISSUES 记录边界）· 🚫 已按产品决定不集成

## 图片（image crate 0.25）
| 功能 | 状态 | 证据/备注 |
|---|---|---|
| PNG/JPG/GIF/BMP/WebP/TIFF 互转 | ✅ | png_to_jpg_real_conversion 测试；输出经 validate_output 再解码 |
| 尺寸调整 | ✅ | resize 测试（4×3→2×2） |
| 裁剪/旋转/水平镜像 | ✅ | rotate_and_crop_real（4×2→90°=2×4、越界报错）；UI 已标已实现 |
| 质量控制（JPG） | ✅ | quality 参数，UI 滑杆+数值（仅 JPG 启用）；UI 已标已实现 |
| 透明通道 | ⚠️ | PNG 保留 RGBA；转 JPG 丢 alpha（to_rgb8，安全但需告知用户） |
| 批量 | ✅ | 前端逐个 save+convert（交互可用，非后台队列） |
| 元数据查看/清理 | ✅ | exif_view_and_clean_on_convert：JPEG APP1 解析（Make/Model/Orientation/软件/时间/尺寸）；转 JPG/PNG 输出不带 APP1 实测通过 |
| HEIC/AVIF/SVG/ICO | ❌ | 需额外引擎；界面不挂入口。SVG 本质矢量非 image 范围 |

## 音频/视频（FFmpeg BtbN LGPL）
| 功能 | 状态 | 证据/备注 |
|---|---|---|
| 音频转换 MP3/AAC/OGG/OPUS/WAV/FLAC | ✅ | WAV→MP3(libmp3lame) 真转码测试 |
| 比特率/采样率/声道 | ✅ 引擎 | ffprobe 实测 64k/192k、48kHz、双声道均正确；⚠️ UI 只暴露比特率（P3） |
| 视频转换 MP4/MKV/MOV/WebM/AVI（容器） | ✅ | testsrc→MP4(libopenh264) + ffprobe codec=h264/320×240 |
| 分辨率调整 | ✅ 引擎 | -vf scale 实测 640×480→320×240；UI 未暴露（P3） |
| 帧率调整 | ❌ | Adapter 未映射 fps 参数（参数级不支持，如实） |
| 音轨提取 | ✅ | extract_audio 路径存在（-vn+音频编码） |
| 音视频时长一致 | ✅ | 实测双流 2.0s 对齐（-shortest） |
| H.264 高质量编码(x264) | 🚫 | LGPL 构建无 libx264；界面已标注 libopenh264 弱于 x264；参数拦截防误用 |
| 媒体信息 | ✅ | ffprobe JSON |

## PDF（lopdf 0.48 MIT）
| 功能 | 状态 | 证据 |
|---|---|---|
| 信息（页数/版本/标题/作者） | ✅ | pdf_info 测试 |
| 合并 | ✅ | 2+1 页合并=3（xref 撞号 bug 已修） |
| 页面提取 | ✅ | 提取第 2 页剩下 1（一次性删页修后） |
| 拆分（逐页） | ✅ | 3 页→3 文件 |
| 页面旋转 | ✅ | rotate_reorder_text_compress：全部页/单页 /Rotate 写入回读、非法角度拒绝 |
| 页面重排 | ✅ | 同上：3,1,2 重排后文本顺序验证、不完整排列拒绝 |
| 文本提取 | ✅ | 同上：全页提取落 .txt；无文本（扫描版）明确报错不产空文件 |
| PDF 压缩 | ⚠️ | 同上：结构层压缩（流 Flate+剪无引用对象+对象流），回读页数校验；不重编码内嵌图片 |
| 图片提取 | ❌ | 未实现，界面不挂入口 |

## 文档
| MD→HTML / HTML→MD / HTML·MD→TXT | ✅ | pulldown-cmark/htmd 往返测试 |
| DOCX 文本提取 | ✅ | 自造 OOXML 样例（段落 w:t 拼接） |
| EPUB 文本提取 | ✅ | 自造 OPF/spine 样例；纯图片书明确报错不产空文件 |
| DOC/XLS/PPT/ODT/RTF/DOCX完整转换 | ❌ | 需 LibreOffice（体积与单 EXE 定位冲突）；界面不挂入口，转换入口对未支持格式报错 |

## 压缩包（zip-rs/tar/flate2）
| ZIP 创建/查看/解压 | ✅ | 往返+中文子目录（collect_dir 长短路径已修） |
| TAR/TAR.GZ | ✅ | 往返测试 |
| 路径穿越/炸弹防护 | ✅ | `../escape.txt` 被拒实测；单文件 512MB/总量 2GB/10万条目上限 |
| 完整性检查（CRC） | ⚠️ | zip crate 解压时校验 CRC（库行为），无独立「完整性检查」工具页 |
| 7Z | ❌ | 未集成，界面不挂入口；后端入口明确拒绝（rar_and_7z_rejected_explicitly） |
| RAR | 🚫 | 已按产品决定砍掉：界面无入口，后端 list/extract 明确拒绝“不支持 RAR 解压” |

## 数据（serde_json/yaml_serde/quick-xml/csv）
| JSON↔YAML/XML/CSV/TSV 互转 | ✅ | 往返测试；CSV 类型推断（数/布尔/字符串） |
| 校验格式化 | ✅ | JSON/YAML/XML 美化+校验；坏 JSON 拒绝 |
| 编码检测 | ✅ | encoding_detection_cases：UTF-8/UTF-8 BOM/UTF-16LE(BOM+无BOM启发)/空文件通过；非 UTF-8 只标疑似 GBK 等不臆测具体编码；>8MiB 只看前 8MiB 样本并注明 truncated |

## 字体/其他
| TTF/OTF/TTC 信息 | ✅ | 系统真实字体解析（家族名/字形数）；语言匹配粗糙 P2 |
| WOFF/WOFF2 | ⚠️ | 只识别格式，ttf-parser 官方不支持容器解析（issue #122），不伪造信息 |
| 字体转换 | ❌ | 未实现（WOFF/WOFF2 无可靠双向转换链路），界面不挂入口 |
| MIME/签名识别 | ✅ | 签名优先+依据/可信度（4 测试含扩展名欺骗用例） |
| 哈希 MD5/SHA1/256/512/BLAKE3 | ✅ | "abc" 标准向量全对、流式 64KB、取消可中断 |

## 工作流/平台
| 工作流执行 | ✅ | 识别→SHA256→六引擎分发转换→校验→报告；批量同规则 |
| 可视化编辑器 | ❌ | 仅预设+执行（Phase 4 水平） |
| Windows 便携/独立双模式 | ✅ | 实测双启动、中文空格路径、移动后启动、双开 |
| Android 安装/启动/SAF | ✅ 主链路 | 2026-12-13 真机（NX769J/Android 16）走通选图→转换→回拷落盘，详见 KNOWN_ISSUES；细分项（大文件/后台恢复）未逐项验 |
