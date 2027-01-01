param(
    [ValidateSet("arm64-v8a", "armeabi-v7a", "x86_64")]
    [string[]]$Abi = @("arm64-v8a", "armeabi-v7a", "x86_64")
)

$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RootDir = (Resolve-Path (Join-Path $ScriptDir "../../..")).Path

$CargoBin = Join-Path $HOME ".cargo/bin"
if (Test-Path $CargoBin) {
    $sep = [System.IO.Path]::PathSeparator
    $env:PATH = "$CargoBin$sep$env:PATH"
}

if (-not (Get-Command cargo-ndk -ErrorAction SilentlyContinue)) {
    throw "cargo-ndk not found. Install it with: cargo install cargo-ndk"
}

if (-not $env:ANDROID_HOME -and $env:ANDROID_SDK_ROOT) {
    $env:ANDROID_HOME = $env:ANDROID_SDK_ROOT
}
if (-not $env:ANDROID_HOME) {
    $sdkCandidates = @()
    if ($env:LOCALAPPDATA) { $sdkCandidates += (Join-Path $env:LOCALAPPDATA "Android/Sdk") }
    $sdkCandidates += @(
        (Join-Path $HOME "Library/Android/sdk"),
        (Join-Path $HOME "Android/Sdk")
    )
    foreach ($candidate in $sdkCandidates) {
        if ($candidate -and (Test-Path $candidate)) {
            $env:ANDROID_HOME = $candidate
            break
        }
    }
}
if (-not $env:ANDROID_NDK_HOME -and $env:ANDROID_HOME) {
    $ndkParent = Join-Path $env:ANDROID_HOME "ndk"
    if (Test-Path $ndkParent) {
        $latestNdk = Get-ChildItem -Path $ndkParent -Directory | Sort-Object Name -Descending | Select-Object -First 1
        if ($latestNdk) {
            $env:ANDROID_NDK_HOME = $latestNdk.FullName
        }
    }
}

$installedTargets = (& rustup target list --installed)
foreach ($target in @("aarch64-linux-android", "armv7-linux-androideabi", "x86_64-linux-android")) {
    if ($installedTargets -notcontains $target) {
        Write-Host "Installing missing Rust target: $target"
        & rustup target add $target
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
}

$JniLibsOut = Join-Path $RootDir "mobile/android/app/src/main/jniLibs"
New-Item -ItemType Directory -Force -Path $JniLibsOut | Out-Null

$ndkArgs = @()
foreach ($a in $Abi) {
    $ndkArgs += @("-t", $a)
}

Write-Host "Building scoria-mobile shared libraries for Android ABIs ($($Abi -join ', '))..."
& cargo ndk @ndkArgs -o $JniLibsOut build --manifest-path (Join-Path $RootDir "Cargo.toml") --release -p scoria-mobile
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "Built JNI libraries in $JniLibsOut"
