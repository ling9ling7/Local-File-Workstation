$ErrorActionPreference = "Stop"
$apk = "src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk"
if (-not (Test-Path $apk)) { throw "unsigned APK not found, build Android first" }
$ks = "signing/release.keystore"
$pwFile = "signing/.keystore-password.txt"
if (-not (Test-Path $ks)) { throw "missing signing/release.keystore (see signing/README.md)" }
$pw = (Get-Content $pwFile -Raw).Trim()
$signed = "release/android/FileWorkstation-arm64-signed.apk"
New-Item -ItemType Directory -Path "release/android" -Force | Out-Null
$sdkHome = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } elseif ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } else { "D:/android-sdk" }
$signer = Join-Path $sdkHome "build-tools/35.0.0/apksigner.bat"
& $signer sign --ks $ks --ks-key-alias fileworkstation --ks-pass "pass:$pw" --key-pass "pass:$pw" --out $signed $apk
if ($LASTEXITCODE -ne 0) { throw "apksigner sign failed" }
Write-Host "signed: $signed"
& $signer verify --verbose --print-certs $signed
