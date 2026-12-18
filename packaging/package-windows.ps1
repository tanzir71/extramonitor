# Build and package ExtraMonitor Windows x64 release zip (`04-ENGINE.md` & `09-RELEASE.md`).
param(
    [string]$Version = "1.0.0",
    [string]$VddCacheDir = ""
)
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$Dist = Join-Path $Root "dist"
New-Item -ItemType Directory -Force -Path $Dist | Out-Null

if ($env:SSL_CERT_FILE) {
    $env:CARGO_HTTP_CAINFO = $env:SSL_CERT_FILE
    $env:CARGO_HTTP_CHECK_REVOKE = "false"
}

Write-Host "==> Building Windows x64 release binaries..."
Push-Location (Join-Path $Root "engine")
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Pop-Location

Push-Location (Join-Path $Root "desktop")
npm run build
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Push-Location "src-tauri"
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Pop-Location
Pop-Location

Push-Location (Join-Path $Root "windows")
cargo build --release -p od-windows-receiver --bin od-receiver
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Pop-Location

# Verify Virtual Display Driver 25.7.23 SHA-256 + Authenticode signature (`04-ENGINE.md`)
if (-not $VddCacheDir) {
    $VddCacheDir = Join-Path $Dist "vdd-25.7.23"
}
$VddZip = Join-Path $VddCacheDir "VirtualDisplayDriver-x86.Driver.Only.zip"
$VddLic = Join-Path $VddCacheDir "LICENSE"
$VddDriverDir = Join-Path $VddCacheDir "driver"
New-Item -ItemType Directory -Force -Path $VddDriverDir | Out-Null

$ExpectedZipSha = "e24210692b442b39af763536330ce78b423f19342b7a7792c26de3944e418b3a"
$ExpectedLicSha = "c2285c867ddc9b88f43b4f8fa2c77a9eec66207166c1217b37353a2ccd62ac03"

if (-not (Test-Path $VddZip)) {
    Invoke-WebRequest -Uri "https://github.com/VirtualDrivers/Virtual-Display-Driver/releases/download/25.7.23/VirtualDisplayDriver-x86.Driver.Only.zip" -OutFile $VddZip
}
if (-not (Test-Path $VddLic)) {
    Invoke-WebRequest -Uri "https://raw.githubusercontent.com/VirtualDrivers/Virtual-Display-Driver/25.7.23/LICENSE" -OutFile $VddLic
}

$GotZip = (Get-FileHash $VddZip -Algorithm SHA256).Hash.ToLowerInvariant()
if ($GotZip -ne $ExpectedZipSha) { throw "VDD zip SHA-256 mismatch: $GotZip != $ExpectedZipSha" }
$GotLic = (Get-FileHash $VddLic -Algorithm SHA256).Hash.ToLowerInvariant()
if ($GotLic -ne $ExpectedLicSha) { throw "VDD LICENSE SHA-256 mismatch: $GotLic != $ExpectedLicSha" }

Expand-Archive -Path $VddZip -DestinationPath $VddDriverDir -Force
$Cat = Get-ChildItem -Recurse $VddDriverDir -Filter "mttvdd.cat" | Select-Object -First 1
if (-not $Cat) { throw "mttvdd.cat not found in VDD archive" }
$Sig = Get-AuthenticodeSignature $Cat.FullName
if ($Sig.Status -ne "Valid") { throw "mttvdd.cat Authenticode status is $($Sig.Status), expected Valid" }
Write-Host "==> Verified Virtual Display Driver 25.7.23 ($($Sig.SignerCertificate.Subject))"

# Stage zip directory
$Stage = Join-Path $Dist "win-x64-stage"
if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
New-Item -ItemType Directory -Force -Path (Join-Path $Stage "driver"), (Join-Path $Stage "LICENSES") | Out-Null

Copy-Item (Join-Path $Root "desktop\src-tauri\target\release\extramonitor.exe") (Join-Path $Stage "extramonitor.exe")
Copy-Item (Join-Path $Root "engine\target\release\extramonitord.exe") (Join-Path $Stage "extramonitord.exe")
Copy-Item (Join-Path $Root "windows\target\release\od-receiver.exe") (Join-Path $Stage "extramonitor-screen.exe")

# Copy the three signed driver files + VDD LICENSE
$SrcDrvDir = $Cat.DirectoryName
Copy-Item (Join-Path $SrcDrvDir "*") (Join-Path $Stage "driver") -Force
Copy-Item $VddLic (Join-Path $Stage "driver\LICENSE") -Force

# Copy licences (`09-RELEASE.md`)
Copy-Item (Join-Path $Root "LICENSE") (Join-Path $Stage "LICENSES\LICENSE-GPL-3.0.txt")
Copy-Item (Join-Path $Root "NOTICE.md") (Join-Path $Stage "LICENSES\NOTICE.md")
Copy-Item $VddLic (Join-Path $Stage "LICENSES\VirtualDisplayDriver-MIT.txt")

@"
ExtraMonitor $Version (Windows x64)

1. Unzip this folder somewhere you want to keep it.
2. Open extramonitor.exe.
   Windows SmartScreen may say "Windows protected your PC" because this open source
   build has no paid certificate. Choose "More info", then "Run anyway".
3. Press "Add a screen" to join a tablet, phone, iPad, Mac or laptop.

Emergency display restore (works from Safe Mode):
  extramonitor.exe --restore

Source code, checksums and documentation:
  https://github.com/tanzir71/extramonitor
"@ | Set-Content -Path (Join-Path $Stage "README.txt") -Encoding UTF8

$ZipOut = Join-Path $Dist "extramonitor-$Version-windows-x64.zip"
if (Test-Path $ZipOut) { Remove-Item -Force $ZipOut }
Compress-Archive -Path (Join-Path $Stage "*") -DestinationPath $ZipOut -CompressionLevel Optimal
Remove-Item -Recurse -Force $Stage
Write-Host "==> Packaged $ZipOut"
