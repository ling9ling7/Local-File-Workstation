# Tauri android init 会重新生成 src-tauri/gen（且整目录被 .gitignore 忽略），
# 覆盖下列两个手工修正文件。重新 init 后运行本脚本恢复：
# - MainActivity.kt：状态栏安全区注入（--sat/--sab + 根视图 padding）
# - FileAccessPlugin.kt：content:// URI 与本地临时文件互拷（SAF 读写桥）
$root = Split-Path -Parent $PSScriptRoot
$dst = Join-Path $root "src-tauri\gen\android\app\src\main\java\com\fileworkstation\app"
if (-not (Test-Path $dst)) {
    throw "Android 生成目录不存在，请先运行 npx tauri android init：$dst"
}
Copy-Item (Join-Path $root "android-patches\MainActivity.kt") $dst -Force
Copy-Item (Join-Path $root "android-patches\FileAccessPlugin.kt") $dst -Force
Write-Host "android patches applied -> $dst"
