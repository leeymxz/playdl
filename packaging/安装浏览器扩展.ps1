# ============================================================
#  PlayDL 浏览器扩展 - 一键安装脚本 (Windows)
#  用法: 从开始菜单运行，或在 PowerShell 中执行
# ============================================================

$ErrorActionPreference = "Continue"
Write-Host ""
Write-Host "  ╔════════════════════════════════════════╗" -ForegroundColor Cyan
Write-Host "  ║     PlayDL 浏览器扩展安装向导           ║" -ForegroundColor Cyan
Write-Host "  ╚════════════════════════════════════════╝" -ForegroundColor Cyan
Write-Host ""

# ---------- 1. 找到 playdl-host.exe ----------
$hostExe = $null
$scriptDir = Split-Path $PSCommandPath -Parent
$searchPaths = @(
    (Join-Path $scriptDir "bin\playdl-host.exe"),
    (Join-Path $scriptDir "playdl-host.exe"),
    "$env:LOCALAPPDATA\Programs\PlayDL\bin\playdl-host.exe",
    "C:\Program Files\PlayDL\bin\playdl-host.exe",
    "C:\Program Files (x86)\PlayDL\bin\playdl-host.exe"
)
foreach ($p in $searchPaths) {
    if (Test-Path $p) { $hostExe = $p; break }
}
if (-not $hostExe) {
    Write-Host "  [错误] 未找到 playdl-host.exe" -ForegroundColor Red
    Write-Host "  请先安装 PlayDL（安装包内含 playdl-host.exe）" -ForegroundColor Yellow
    Write-Host ""
    pause
    exit 1
}
Write-Host "  [1/4] ✅ 找到 host: $hostExe" -ForegroundColor Green

# ---------- 2. 生成 native host manifest ----------
$hostName = "com.playdl.host"
$outDir = Join-Path $env:LOCALAPPDATA "PlayDL"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$manifest = @{
    name = $hostName
    description = "PlayDL Download Manager native host"
    path = $hostExe
    type = "stdio"
    allowed_origins = @("chrome-extension://*/*", "moz-extension://*/*")
} | ConvertTo-Json
$manifestPath = Join-Path $outDir "playdl-host.json"
$manifest | Out-File -FilePath $manifestPath -Encoding utf8
Write-Host "  [2/4] ✅ manifest: $manifestPath" -ForegroundColor Green

# ---------- 3. 注册到浏览器 ----------
$browsers = @(
    @{ Name = "Chrome";   Key = "HKCU:\Software\Google\Chrome\NativeMessagingHosts\$hostName" },
    @{ Name = "Edge";     Key = "HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\$hostName" },
    @{ Name = "Brave";    Key = "HKCU:\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\$hostName" },
    @{ Name = "Chromium"; Key = "HKCU:\Software\Chromium\NativeMessagingHosts\$hostName" },
    @{ Name = "Vivaldi";  Key = "HKCU:\Software\Vivaldi\NativeMessagingHosts\$hostName" },
    @{ Name = "Maxthon";  Key = "HKCU:\Software\Maxthon\Maxthon\NativeMessagingHosts\$hostName" },
    @{ Name = "Firefox";  Key = "HKCU:\Software\Mozilla\NativeMessagingHosts\$hostName" }
)
foreach ($b in $browsers) {
    try {
        New-Item -Path $b.Key -Force | Out-Null
        New-ItemProperty -Path $b.Key -Name "(default)" -Value $manifestPath -Force | Out-Null
        Write-Host "  [3/4] ✅ 已注册 $($b.Name)" -ForegroundColor Green
    } catch {
        Write-Host "  [3/4] ⚠️ $($b.Name) 注册失败: $_" -ForegroundColor Yellow
    }
}

# ---------- 4. 定位扩展目录 ----------
$extDir = Join-Path $scriptDir "extensions\chrome"
if (-not (Test-Path "$extDir\manifest.json")) {
    $extDir = Join-Path $scriptDir "chrome"
}
if (Test-Path "$extDir\manifest.json") {
    Write-Host "  [4/4] ✅ 扩展目录: $extDir" -ForegroundColor Green
} else {
    Write-Host "  [4/4] ⚠️ 未找到扩展目录，请在安装目录 extensions\chrome 下查找" -ForegroundColor Yellow
}

Write-Host ""
Write-Host "  ══════════════════════════════════════════" -ForegroundColor Cyan
Write-Host "  最后一步：在浏览器里加载扩展" -ForegroundColor Cyan
Write-Host "  ══════════════════════════════════════════" -ForegroundColor Cyan
Write-Host ""
Write-Host "  【Chrome / Edge / Brave / Maxthon 等 Chromium 浏览器】" -ForegroundColor White
Write-Host "  1. 打开 chrome://extensions （Edge 用 edge://extensions）" -ForegroundColor Gray
Write-Host "  2. 打开右上角「开发者模式」" -ForegroundColor Gray
Write-Host "  3. 点击「加载已解压的扩展程序」" -ForegroundColor Gray
Write-Host "  4. 选择这个文件夹：" -ForegroundColor Gray
Write-Host "     $extDir" -ForegroundColor Cyan
Write-Host ""
Write-Host "  【Firefox】" -ForegroundColor White
Write-Host "  打开 about:debugging#/runtime/this-firefox" -ForegroundColor Gray
Write-Host "  点击「临时载入附加组件」，选择 extensions\firefox\manifest.json" -ForegroundColor Gray
Write-Host ""
Write-Host "  安装后重启浏览器，PlayDL 图标变绿即连接成功" -ForegroundColor Green
Write-Host ""
pause
