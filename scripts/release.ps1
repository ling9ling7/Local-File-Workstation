# 一键发布：前端构建 -> Rust 测试 -> Windows EXE -> Android 签名 APK
# 用法：.\scripts\release.ps1 [-SkipWindows] [-SkipAndroid] [-SkipTests]

param(
    [switch]$SkipWindows,
    [switch]$SkipAndroid,
    [switch]$SkipTests
)

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
if ($repoRoot) { Set-Location $repoRoot }

$script:CurrentStep = "初始化发布脚本"
$script:StepNow = 0
$planned = @("前端构建")
if (-not $SkipTests) { $planned += "Rust 测试" }
if (-not $SkipWindows) { $planned += "Windows 发布构建" }
if (-not $SkipAndroid) { $planned += "Android 发布构建" }
$script:StepTotal = $planned.Count

function Write-StepProgress {
    param([Parameter(Mandatory = $true)][string]$Name)
    $script:StepNow++
    $script:CurrentStep = $Name
    Write-Host ""
    Write-Host "[$script:StepNow/$script:StepTotal] $Name"
}

function Assert-NativeOk {
    if ($LASTEXITCODE -ne 0) { throw "命令退出码：$LASTEXITCODE" }
}

function Show-ArtifactInfo {
    param([Parameter(Mandatory = $true)][string]$Path)
    $hash = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLower()
    $size = (Get-Item -LiteralPath $Path).Length
    Write-Host "产物：$Path"
    Write-Host "SHA-256：$hash"
    Write-Host "大小：$size 字节（$([math]::Round($size / 1MB, 2)) MB）"
}

# 触碰 mtime，迫使下一次构建重新嵌入前端资源（不产生 git 变更）
function Update-Timestamp {
    param([Parameter(Mandatory = $true)][string]$Path)
    (Get-Item -LiteralPath $Path).LastWriteTime = Get-Date
    Write-Host "  已刷新时间戳：$Path"
}

try {
    Write-Host "发布计划：$($planned -join ' -> ')"
    if ($SkipTests) { Write-Host "跳过：Rust 测试（-SkipTests）" }
    if ($SkipWindows) { Write-Host "跳过：Windows 发布构建（-SkipWindows）" }
    if ($SkipAndroid) { Write-Host "跳过：Android 发布构建（-SkipAndroid）" }

    $script:CurrentStep = "准备构建环境"
    # 本机开发机兜底：换机打包时用环境变量覆盖即可（CARGO_TARGET_DIR/ANDROID_HOME/ANDROID_NDK_HOME/JAVA_HOME）
    if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = "D:/fw-target" }
    $cargoBin = Join-Path $HOME ".cargo/bin"
    if ($env:PATH -notlike "*$cargoBin*") { $env:PATH = "$cargoBin;$env:PATH" }
    Write-Host "构建环境：CARGO_TARGET_DIR=$env:CARGO_TARGET_DIR，PATH 已包含 $cargoBin"

    Write-StepProgress "构建前端（npm run build）"
    & npm run build
    Assert-NativeOk

    if (-not $SkipTests) {
        Write-StepProgress "运行 Rust 测试（cargo test --workspace）"
        & cargo test --workspace
        Assert-NativeOk
    }

    if (-not $SkipWindows) {
        Write-StepProgress "构建 Windows 发布版（npx tauri build --no-bundle）"
        $script:CurrentStep = "Windows 构建（刷新前端嵌入时间戳）"
        Update-Timestamp "src-tauri/build.rs"
        $script:CurrentStep = "Windows 构建（npx tauri build --no-bundle）"
        & npx tauri build --no-bundle
        Assert-NativeOk

        $script:CurrentStep = "拷贝 Windows 产物"
        Write-Host "  拷贝产物到 release/FileWorkstation.exe"
        $windowsExe = Join-Path $env:CARGO_TARGET_DIR "release/FileWorkstation.exe"
        if (-not (Test-Path -LiteralPath $windowsExe)) { throw "未找到构建产物：$windowsExe" }
        New-Item -ItemType Directory -Path "release" -Force | Out-Null
        Copy-Item -LiteralPath $windowsExe -Destination "release/FileWorkstation.exe" -Force
        Show-ArtifactInfo "release/FileWorkstation.exe"
    }

    if (-not $SkipAndroid) {
        Write-StepProgress "构建 Android 发布版（npx tauri android build --target aarch64）"
        $script:CurrentStep = "Android 构建（设置环境变量）"
        if (-not $env:ANDROID_HOME) {
            $env:ANDROID_HOME = if ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } else { "D:/android-sdk" }
        }
        if (-not $env:ANDROID_NDK_HOME) { $env:ANDROID_NDK_HOME = Join-Path $env:ANDROID_HOME "ndk/29.0.14206865" }
        if (-not $env:JAVA_HOME) { $env:JAVA_HOME = "C:/Program Files/Eclipse Adoptium/jdk-21.0.12.8-hotspot" }
        if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = "D:/fw-target" }
        if ($env:PATH -notlike "*$cargoBin*") { $env:PATH = "$cargoBin;$env:PATH" }
        Write-Host "  ANDROID_HOME=$env:ANDROID_HOME"
        Write-Host "  ANDROID_NDK_HOME=$env:ANDROID_NDK_HOME"
        Write-Host "  JAVA_HOME=$env:JAVA_HOME"
        Write-Host "  CARGO_TARGET_DIR=$env:CARGO_TARGET_DIR"

        $script:CurrentStep = "Android 构建（应用原生补丁）"
        & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $repoRoot "scripts/apply-android-patches.ps1")
        Assert-NativeOk

        $script:CurrentStep = "Android 构建（刷新前端嵌入时间戳）"
        Update-Timestamp "src-tauri/build.rs"
        Update-Timestamp "src-tauri/src/lib.rs"

        $script:CurrentStep = "Android 构建（npx tauri android build --target aarch64）"
        & npx tauri android build --target aarch64
        Assert-NativeOk

        $script:CurrentStep = "Android 签名（scripts/sign-android.ps1）"
        Write-Host "  运行签名脚本：scripts/sign-android.ps1"
        & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $repoRoot "scripts/sign-android.ps1")
        Assert-NativeOk

        $script:CurrentStep = "拷贝 Android 产物"
        Write-Host "  拷贝签名 APK 到 release/android/FileWorkstation-arm64.apk"
        $signedApk = "release/android/FileWorkstation-arm64-signed.apk"
        if (-not (Test-Path -LiteralPath $signedApk)) { throw "未找到签名 APK：$signedApk" }
        New-Item -ItemType Directory -Path "release/android" -Force | Out-Null
        Copy-Item -LiteralPath $signedApk -Destination "release/android/FileWorkstation-arm64.apk" -Force
        Show-ArtifactInfo "release/android/FileWorkstation-arm64.apk"
    }

    Write-Host ""
    Write-Host "发布完成。"
    if (-not $SkipWindows) { Write-Host "Windows 产物：release/FileWorkstation.exe" }
    if (-not $SkipAndroid) { Write-Host "Android 产物：release/android/FileWorkstation-arm64.apk" }
}
catch {
    Write-Host ""
    Write-Host "发布失败：步骤「$script:CurrentStep」出错。$($_.Exception.Message)" -ForegroundColor Red
    throw
}
