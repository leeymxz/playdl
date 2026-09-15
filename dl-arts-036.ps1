$ErrorActionPreference = "Stop"
$token = $env:GITHUB_TOKEN
if (-not $token) { Write-Output "ERROR"; exit 1 }
$headers = @{ Authorization = "token $token" }
$runId = 34817816985  # v0.3.6 release build
$tmp = "$env:TEMP\playdl-036-arts"
New-Item -ItemType Directory -Force -Path $tmp | Out-Null

# 列出 artifacts
$arts = Invoke-RestMethod -Uri "https://api.github.com/repos/leeymxz/playdl/actions/runs/$runId/artifacts" -Headers $headers
Write-Output "Artifacts found: $($arts.total_count)"
$arts.artifacts | ForEach-Object { Write-Output "  $($_.name) ($([math]::Round($_.size_in_bytes/1MB,1)) MB, expired=$($_.expired))" }

# 下载非 Windows 的三个（Windows 全量包已是新的）
foreach ($a in $arts.artifacts) {
    if ($a.name -eq "playdl-windows-amd64") { continue }
    if ($a.expired) { Write-Output "SKIP expired: $($a.name)"; continue }
    $dest = Join-Path $tmp "$($a.name).zip"
    Write-Output "Downloading $($a.name) ..."
    Invoke-RestMethod -Uri $a.archive_download_url -Headers $headers -OutFile $dest -ErrorAction Stop
    Write-Output "  saved: $dest ($([math]::Round((Get-Item $dest).Length/1MB,1)) MB)"
}
Write-Output "DOWNLOAD_DONE"