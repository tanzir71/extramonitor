# Run AFTER completing manual checks in TESTING.md (H6-H11 + VirusTotal scan of dist/*.zip):
# 1. Creates GitHub Release v<Version> and uploads all files in dist/
# 2. Updates docs/release.json with real download URLs and SHA-256 sums
# 3. Removes <meta name="robots" content="noindex"> from the 6 guide pages
# 4. Updates docs/sitemap.xml to include all 8 pages
# 5. Commits and pushes main so GitHub Pages publishes v1.0.0 live.
param(
    [string]$Version = "1.0.0"
)
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$Dist = Join-Path $Root "dist"
if (-not (Test-Path (Join-Path $Dist "SHA256SUMS.txt"))) {
    throw "Run packaging scripts first so dist/ and dist/SHA256SUMS.txt exist."
}

$Files = Get-ChildItem -File $Dist | Where-Object { $_.Name -match "^(extramonitor|SHA256SUMS)" }
Write-Host "==> Creating GitHub release v$Version with $($Files.Count) files..."
gh release create "v$Version" --title "ExtraMonitor $Version" --notes-file (Join-Path $Root "packaging\notes-$Version.md") ($Files.FullName)

$Base = "https://github.com/tanzir71/extramonitor/releases/download/v$Version"
$Rel = @{
    version = $Version
    date = (Get-Date -Format "yyyy-MM-dd")
    files = @{
        windows_x64 = "$Base/extramonitor-$Version-windows-x64.zip"
        linux_deb = "$Base/extramonitor_${Version}_amd64.deb"
        linux_rpm = "$Base/extramonitor-$Version.x86_64.rpm"
        android_apk = "$Base/extramonitor-$Version.apk"
        checksums = "$Base/SHA256SUMS.txt"
    }
} | ConvertTo-Json -Depth 4
Set-Content -Path (Join-Path $Root "docs\release.json") -Value $Rel -Encoding UTF8

# Open all 6 guides to search engines (`10-SEARCH.md`)
$Guides = @(
    "android-tablet-second-monitor-windows",
    "android-tablet-second-monitor-linux",
    "phone-as-second-monitor",
    "mac-as-second-monitor-for-pc",
    "ipad-second-monitor-windows-no-app",
    "laptop-as-second-monitor"
)
foreach ($g in $Guides) {
    $f = Join-Path $Root "docs\$g\index.html"
    $txt = Get-Content -Raw $f
    $txt = $txt -replace '<meta name="robots" content="noindex">\r?\n?', ''
    Set-Content -Path $f -Value $txt -NoNewline -Encoding UTF8
}

# Update sitemap.xml to all 8 pages (`10-SEARCH.md`)
@"
<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>https://tanzir71.github.io/extramonitor/</loc></url>
  <url><loc>https://tanzir71.github.io/extramonitor/android-tablet-second-monitor-windows/</loc></url>
  <url><loc>https://tanzir71.github.io/extramonitor/android-tablet-second-monitor-linux/</loc></url>
  <url><loc>https://tanzir71.github.io/extramonitor/phone-as-second-monitor/</loc></url>
  <url><loc>https://tanzir71.github.io/extramonitor/mac-as-second-monitor-for-pc/</loc></url>
  <url><loc>https://tanzir71.github.io/extramonitor/ipad-second-monitor-windows-no-app/</loc></url>
  <url><loc>https://tanzir71.github.io/extramonitor/laptop-as-second-monitor/</loc></url>
  <url><loc>https://tanzir71.github.io/extramonitor/spacedesk-alternative/</loc></url>
</urlset>
"@ | Set-Content -Path (Join-Path $Root "docs\sitemap.xml") -Encoding UTF8

Push-Location $Root
git add docs/release.json docs/sitemap.xml docs/*/index.html
git commit -m "Release $Version: publish download links and open guides to search"
git push origin main
Pop-Location
Write-Host "==> ExtraMonitor $Version published!"
