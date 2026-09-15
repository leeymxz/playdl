import json
import sys

sys.stdout.reconfigure(encoding="utf-8")
print("const ARTIFACTS = {")
print("  # name: archive_download_url")
# 输出 PowerShell 可用的映射
arts = {
    "playdl-linux-amd64": None,
    "playdl-macos-amd64": None,
    "playdl-macos-arm64": None,
}
print(json.dumps(arts, indent=2))