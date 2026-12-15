# 注册/注销 FileWorkstation 右键格式子菜单（微软官方 SubCommands + CommandStore 方式）。
# CommandStore 在 HKLM，需要管理员：脚本会自提权（弹 UAC），父菜单项写当前用户 HKCU。
# 用法（普通 PowerShell 里运行即可，脚本自己提权）：
#   powershell -ExecutionPolicy Bypass -File scripts\register-quickconvert-admin.ps1
# 注销：
#   powershell -ExecutionPolicy Bypass -File scripts\register-quickconvert-admin.ps1 -Unregister
param(
    [string]$ExePath = "",
    [switch]$Unregister,
    [switch]$ElevatedHandled
)
$ErrorActionPreference = "Stop"

if (-not $ExePath) {
    $ExePath = Join-Path $PSScriptRoot "..\release\FileWorkstation.exe"
}
$ExePath = (Resolve-Path $ExePath).Path

function Test-Admin {
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    $p = New-Object Security.Principal.WindowsPrincipal($id)
    return $p.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

if (-not (Test-Admin) -and -not $ElevatedHandled) {
    Write-Host '需要写入 HKLM 的 CommandStore，正在请求管理员权限（点 UAC 的是）...'
    $extra = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", ('"' + $PSCommandPath + '"'), "-ExePath", ('"' + $ExePath + '"'), "-ElevatedHandled")
    if ($Unregister) { $extra += "-Unregister" }
    $proc = Start-Process powershell.exe -Verb RunAs -ArgumentList $extra -Wait -PassThru
    Write-Host "提权进程退出码：$($proc.ExitCode)"
    exit $proc.ExitCode
}

$qExe = '"' + $ExePath + '"'
$icon = $qExe + ",0"
$labelParent = ([char]0x4F7F + [char]0x7528 + "FileWorkstation" + [char]0x8F6C + [char]0x6362 + [char]0x683C + [char]0x5F0F)
$labelCustom = ([char]0x81EA + [char]0x5B9A + [char]0x4E49 + [char]0x53C2 + [char]0x6570 + [char]0xFF08 + [char]0x6253 + [char]0x5F00 + [char]0x7A97 + [char]0x53E3 + [char]0xFF09 + "...")
$labelPdfText = ([char]0x63D0 + [char]0x53D6 + [char]0x4E3A + " TXT " + [char]0x6587 + [char]0x672C)
$labelPdfZip = ([char]0x538B + [char]0x7F29 + " PDF")
$labelExtract = ([char]0x89E3 + [char]0x538B + [char]0x5230 + [char]0x5F53 + [char]0x524D + [char]0x6587 + [char]0x4EF6 + [char]0x5939)

$storeVerbs = [ordered]@{}
foreach ($f in @("jpg","png","webp","gif","bmp","tiff","mp3","aac","ogg","opus","wav","flac","mp4","mkv","mov","webm","avi","html","md","txt","json","xml","csv","tsv","yaml")) {
    $storeVerbs["FWConvertTo$($f.ToUpper())"] = @(([char]0x8F6C + [char]0x6362 + $f.ToUpper()), $f)
}
$storeVerbs["FWConvertPdfText"] = @($labelPdfText, "txt")
$storeVerbs["FWCompressPdf"] = @($labelPdfZip, "pdf")
$storeVerbs["FWExtractArchive"] = @($labelExtract, "extract")
$storeVerbs["FWCustomize"] = @($labelCustom, "")

function SubIds([string]$ext) {
    $base = switch ($ext) {
        { $_ -in @("png","jpg","jpeg","gif","bmp","webp","tif","tiff") } { @("jpg","png","webp","gif","bmp","tiff") }
        { $_ -in @("mp3","wav","flac","aac","ogg","opus","m4a") } { @("mp3","aac","ogg","opus","wav","flac") }
        { $_ -in @("mp4","mkv","mov","webm","avi") } { @("mp4","mkv","mov","webm","avi") }
        "md" { @("html","txt") }
        { $_ -in @("html","htm") } { @("md","txt") }
        { $_ -in @("docx","epub") } { @("txt") }
        { $_ -in @("json","xml","csv","tsv","yaml","yml") } { @("json","xml","csv","tsv","yaml") }
        default { @() }
    }
    $ids = foreach ($f in $base) {
        $same = ($f -eq $ext) -or ($ext -eq "jpeg" -and $f -eq "jpg") -or ($ext -eq "tif" -and $f -eq "tiff") -or ($ext -eq "htm" -and $f -eq "html")
        if (-not $same) { "FWConvertTo$($f.ToUpper())" }
    }
    if ($ext -eq "pdf") { $ids += @("FWConvertPdfText", "FWCompressPdf") }
    if ($ext -in @("zip","tar","tgz","gz")) { $ids += @("FWExtractArchive") }
    $ids += @("FWCustomize")
    return $ids
}
$allExts = @("png","jpg","jpeg","gif","bmp","webp","tif","tiff","mp3","wav","flac","aac","ogg","opus","m4a","mp4","mkv","mov","webm","avi","md","html","htm","docx","epub","pdf","zip","tar","tgz","gz","json","xml","csv","tsv","yaml","yml")
function Esc([string]$v) { return $v.Replace('\', '\\').Replace('"', '\"') }

$lines = New-Object System.Collections.Generic.List[string]
$lines.Add('Windows Registry Editor Version 5.00')
$lines.Add('')
if ($Unregister) {
    foreach ($id in $storeVerbs.Keys) {
        $lines.Add('[-HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\CommandStore\shell\' + $id + ']')
    }
    foreach ($e in $allExts) {
        $lines.Add('[-HKEY_CURRENT_USER\Software\Classes\SystemFileAssociations\.' + $e + '\shell\FileWorkstation.QuickConvert]')
    }
    $lines.Add('[-HKEY_CURRENT_USER\Software\Classes\Directory\shell\FileWorkstation.QuickConvert]')
    $lines.Add('[-HKEY_CURRENT_USER\Software\Classes\Directory\BackGround\shell\FileWorkstation.QuickConvert]')
} else {
    foreach ($id in $storeVerbs.Keys) {
        $label = $storeVerbs[$id][0]; $fmt = $storeVerbs[$id][1]
        if ($fmt) { $cmd = $qExe + ' --quick-convert-direct --source "%1" --format ' + $fmt }
        else { $cmd = $qExe + ' --quick-convert --source "%1"' }
        $lines.Add('[HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\CommandStore\shell\' + $id + ']')
        $lines.Add('"MUIVerb"="' + (Esc $label) + '"')
        $lines.Add('"Icon"="' + (Esc $icon) + '"')
        $lines.Add('[HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\CommandStore\shell\' + $id + '\command]')
        $lines.Add('@="' + (Esc $cmd) + '"')
        $lines.Add('')
    }
    foreach ($e in $allExts) {
        $subs = (SubIds $e) -join ';'
        $lines.Add('[HKEY_CURRENT_USER\Software\Classes\SystemFileAssociations\.' + $e + '\shell\FileWorkstation.QuickConvert]')
        $lines.Add('"MUIVerb"="' + (Esc $labelParent) + '"')
        $lines.Add('"Icon"="' + (Esc $icon) + '"')
        $lines.Add('"SubCommands"="' + $subs + '"')
        $lines.Add('')
    }
    foreach ($dirRoot in @('Directory', 'Directory\BackGround')) {
        $lines.Add('[HKEY_CURRENT_USER\Software\Classes\' + $dirRoot + '\shell\FileWorkstation.QuickConvert]')
        $lines.Add('"MUIVerb"="' + (Esc $labelParent) + '"')
        $lines.Add('"Icon"="' + (Esc $icon) + '"')
        $lines.Add('[HKEY_CURRENT_USER\Software\Classes\' + $dirRoot + '\shell\FileWorkstation.QuickConvert\command]')
        $lines.Add('@="' + (Esc ($qExe + ' --quick-convert --source "%1"')) + '"')
        $lines.Add('')
    }
}

$regPath = Join-Path $env:TEMP "fw-quickconvert-setup.reg"
[IO.File]::WriteAllText($regPath, ($lines -join "`r`n") + "`r`n", [Text.Encoding]::Unicode)
Write-Host "导入注册表脚本：$regPath"
& reg.exe import $regPath
if ($LASTEXITCODE -ne 0) { throw "reg import 失败，错误码 $LASTEXITCODE" }
if ($Unregister) {
    Write-Host '已注销：右键菜单的子菜单与文件夹项已移除。'
} else {
    Write-Host '已注册：右键文件 -> 使用FileWorkstation转换格式 -> 选格式直转（不弹窗口）；右键文件夹打开窗口载入文件。'
    Write-Host '若菜单还没变，重启一次 Windows 资源管理器（任务管理器里右键重启）再试。'
}
