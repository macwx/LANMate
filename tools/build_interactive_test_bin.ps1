# Build the binaries used by the unattended interactive-features test (test_interactive_headless.ps1).
# They differ from the production build in one thing only: the browser startup arguments also enable a
# simulated microphone and a debugging port, because the real microphone is unavailable while the desktop
# is locked. The production executable is rebuilt afterwards so the test flags never end up in a release.
# Usage: powershell -File tools\build_interactive_test_bin.ps1   (LANMATE_ROOT may point at another checkout)
$ErrorActionPreference = "Continue"   # cargo writes progress to stderr; success is judged by the exit code
$ROOT  = if($env:LANMATE_ROOT){ $env:LANMATE_ROOT } else { "C:\Users\46712\WorkBuddy\lanMate" }
$env:PATH = "$env:PATH;$env:USERPROFILE\.cargo\bin"
Set-Location "$ROOT\app"
New-Item -ItemType Directory -Force -Path "$ROOT\tools\nv_bin" | Out-Null

$env:TAURI_CONFIG = '{"app":{"windows":[{"label":"main","width":1180,"height":760,"minWidth":960,"minHeight":640,"center":true,"decorations":false,"additionalBrowserArgs":"--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion --autoplay-policy=no-user-gesture-required --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --use-fake-device-for-media-stream --remote-debugging-port=9333"}]}}'
# Besides the simulated microphone, these flags stop the browser from suspending work while the window is
# covered by the lock screen: otherwise the recorder only finishes once the window becomes visible again.
(Get-Item "app\src\main.rs").LastWriteTime = Get-Date      # make the build pick up the merged config
cargo build --release 2>&1 | Select-Object -Last 2
if($LASTEXITCODE -ne 0){ throw "test build failed" }
cargo build --release --example probe_node 2>&1 | Select-Object -Last 1
if($LASTEXITCODE -ne 0){ throw "probe build failed" }
Copy-Item "target\release\lanmate-app.exe" "$ROOT\tools\nv_bin\lanmate-nv-app.exe" -Force
Copy-Item "target\release\examples\probe_node.exe" "$ROOT\tools\nv_bin\probe-nv.exe" -Force
Write-Output "test binaries copied to tools\nv_bin"

[Environment]::SetEnvironmentVariable("TAURI_CONFIG", $null)
(Get-Item "app\src\main.rs").LastWriteTime = Get-Date
cargo build --release 2>&1 | Select-Object -Last 1
if($LASTEXITCODE -ne 0){ throw "production rebuild failed" }
Write-Output "production executable rebuilt without test flags"
