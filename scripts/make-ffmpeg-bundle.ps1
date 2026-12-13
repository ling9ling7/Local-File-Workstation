# 生成随单 EXE 的 FFmpeg 瘦身包：src-tauri/resources/ffmpeg-minimal.zip
# 来源：engines/windows/extracted/.../bin（BtbN LGPL，见 engines/manifests/ffmpeg.toml）
# 只打转码必需 9 文件（剔除 ffplay 等闲置），不入 git（67MB），发布构建时本地生成。
$ErrorActionPreference = "Stop"
$bin = Get-ChildItem -Recurse -Directory "engines/windows/extracted" | Where-Object { $_.Name -eq "bin" } | Select-Object -First 1
if (-not $bin) { throw "未找到 BtbN bin 目录，请先按 manifests/ffmpeg.toml 下载解压到 engines/windows/" }
$files = @("ffmpeg.exe","ffprobe.exe","avcodec-62.dll","avdevice-62.dll","avfilter-11.dll","avformat-62.dll","avutil-60.dll","swresample-6.dll","swscale-9.dll")
$stage = Join-Path $env:TEMP "fw_ffmpeg_stage"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage -Force | Out-Null
foreach ($f in $files) { Copy-Item (Join-Path $bin.FullName $f) $stage }
New-Item -ItemType Directory -Path "src-tauri/resources" -Force | Out-Null
$zip = "src-tauri/resources/ffmpeg-minimal.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path "$stage/*" -DestinationPath $zip -CompressionLevel Optimal
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
Write-Host "bundle: $zip"
Write-Host "sha256: $hash"
Write-Host "sizeMB: $([math]::Round((Get-Item $zip).Length/1MB,1))"
# 同步真实哈希到运行时校验清单（供 src-tauri/src/ffmpeg_bundle.rs 编译期 include 在构建时生成）
$hash | Set-Content -Encoding ascii "src-tauri/resources/ffmpeg-bundle.sha256"
Write-Host "已写入 src-tauri/resources/ffmpeg-bundle.sha256"
