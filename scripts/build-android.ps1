# Builds the signed Android APK on Windows.
# Tauri's own `android build` finishes by symlinking the Rust library, which Windows
# only allows in Developer Mode. This script copies the library instead, then runs Gradle.
#
# Usage (from the project root):  powershell -ExecutionPolicy Bypass -File scripts\build-android.ps1
# Needs: JAVA_HOME (JDK 17), ANDROID_HOME, NDK_HOME, Rust targets aarch64/armv7-linux-android(eabi).
# Signing: src-tauri\gen\android\keystore.properties (see README).

# Native tools write progress to stderr; check results explicitly instead of relying on Stop.
$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$targets = @(
  @{ cli = 'aarch64'; triple = 'aarch64-linux-android'; abi = 'arm64-v8a' },
  @{ cli = 'armv7'; triple = 'armv7-linux-androideabi'; abi = 'armeabi-v7a' }
)

foreach ($t in $targets) {
  Write-Host "== Rust library for $($t.cli)" -ForegroundColor Cyan
  $so = "src-tauri\target\$($t.triple)\release\libonline_eye_lib.so"
  $before = if (Test-Path $so) { (Get-Item $so).LastWriteTime } else { [datetime]::MinValue }
  # Compiles the library with the right environment; the final symlink step may fail - that's fine.
  cmd /c "npx tauri android build --apk --target $($t.cli)"
  if (-not (Test-Path $so) -or (Get-Item $so).LastWriteTime -lt $before) { throw "Rust library for $($t.cli) was not built" }
  $dst = "src-tauri\gen\android\app\src\main\jniLibs\$($t.abi)"
  New-Item -ItemType Directory -Force $dst | Out-Null
  Remove-Item "$dst\*.so" -Force -ErrorAction SilentlyContinue
  Copy-Item $so $dst -Force
}

Write-Host "== Gradle" -ForegroundColor Cyan
$gradleDir = Join-Path $root 'src-tauri\gen\android'
$gradleArgs = @('assembleUniversalRelease', '-x', 'rustBuildUniversalRelease',
  '-PabiList=arm64-v8a,armeabi-v7a', '-ParchList=arm64,arm', '-PtargetList=aarch64,armv7', '--console=plain')
# Not -Wait: that would also wait for the Gradle daemon, which keeps running.
$p = Start-Process -FilePath (Join-Path $gradleDir 'gradlew.bat') -ArgumentList $gradleArgs `
  -WorkingDirectory $gradleDir -NoNewWindow -PassThru
$null = $p.Handle  # keeps the handle so ExitCode is available after exit
$p.WaitForExit()
$code = $p.ExitCode
if ($code -ne 0) { throw "Gradle build failed ($code)" }

$apk = 'src-tauri\gen\android\app\build\outputs\apk\universal\release\app-universal-release.apk'
New-Item -ItemType Directory -Force dist | Out-Null
$version = (Get-Content src-tauri\tauri.conf.json -Raw | ConvertFrom-Json).version
Copy-Item $apk "dist\OnlineEye-$version-android.apk" -Force
Write-Host "APK: dist\OnlineEye-$version-android.apk" -ForegroundColor Green
