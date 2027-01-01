param(
    [ValidateSet("auto", "ios", "android", "both")]
    [string]$Platform = "auto",
    [switch]$NoBuild,
    [switch]$BuildOnly,
    [switch]$NoLaunch,

    [string]$Ipa = "",
    [ValidateSet("auto", "devicectl", "isideload")]
    [string]$Method = "auto",
    [string]$Team = $env:SCORIA_IOS_TEAM,
    [string]$IosDevice = "",
    [string]$Email = $env:SCORIA_APPLE_ID,
    [switch]$PasswordStdin,
    [switch]$PromptCredentials,
    [switch]$NoSaveCredentials,
    [switch]$ForgetCredentials,
    [string]$AnisetteUrl = $env:SCORIA_ANISETTE_URL,
    [ValidateSet("reuse-main", "register-all")]
    [string]$Extensions = "reuse-main",
    [ValidateSet("prompt", "revoke", "error")]
    [string]$MaxCerts = "prompt",
    [switch]$NoKeyring,

    [string]$Apk = "",
    [string]$AndroidDevice = "",
    [switch]$Release,

    [string]$Device = "",
    [switch]$Help
)

$ErrorActionPreference = "Stop"

if ($Help) {
    Write-Host @"
Usage: pwsh -File mobile/scripts/sideload.ps1 [options]

Dedicated Scoria Mobile builder & sideloader for iOS and Android (Windows, macOS, Linux).
Parameters:
  -Platform auto|ios|android|both
  -NoBuild / -BuildOnly / -NoLaunch
  -Ipa <PATH> / -Method auto|devicectl|isideload / -Team <TEAM_ID> / -IosDevice <UDID>
  -Email <APPLE_ID> / -PasswordStdin / -PromptCredentials / -NoSaveCredentials / -ForgetCredentials
  -AnisetteUrl <URL> / -Extensions reuse-main|register-all / -MaxCerts prompt|revoke|error / -NoKeyring
  -Apk <PATH> / -AndroidDevice <SERIAL> / -Release / -Device <ID>
"@
    exit 0
}

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RootDir = (Resolve-Path (Join-Path $ScriptDir "../..")).Path
$IsMac = ($IsMacOS -eq $true) -or ($env:OS -ne "Windows_NT" -and (uname -s 2>$null) -eq "Darwin")
$IsWin = ($IsWindows -eq $true) -or ($env:OS -eq "Windows_NT")

$CargoBin = Join-Path $HOME ".cargo/bin"
if (Test-Path $CargoBin) {
    $sep = [System.IO.Path]::PathSeparator
    $env:PATH = "$CargoBin$sep$env:PATH"
}

if ($Device) {
    if (-not $IosDevice) { $IosDevice = $Device }
    if (-not $AndroidDevice) { $AndroidDevice = $Device }
}

function Resolve-RepoPath([string]$RawPath) {
    if ([System.IO.Path]::IsPathRooted($RawPath)) {
        return $RawPath
    }
    return (Join-Path $RootDir $RawPath)
}

function Ensure-SideloadCli {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw "Rust/Cargo is required to build tools/scoria-sideload."
    }
    $manifest = Join-Path $RootDir "tools/scoria-sideload/Cargo.toml"
    $exeName = if ($IsWin) { "scoria-sideload.exe" } else { "scoria-sideload" }
    $bin = Join-Path $RootDir "tools/scoria-sideload/target/release/$exeName"
    Write-Host "Building tools/scoria-sideload helper..."
    & cargo build --release --manifest-path $manifest | Out-Host
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    if (-not (Test-Path $bin)) {
        throw "Expected sideload helper missing at $bin"
    }
    return $bin
}

if ($ForgetCredentials) {
    $bin = Ensure-SideloadCli
    $args = @("forget-credentials")
    if ($Email) { $args += @("--email", $Email) }
    & $bin @args
    exit $LASTEXITCODE
}

function Setup-AndroidEnv {
    $sep = [System.IO.Path]::PathSeparator
    if ($IsMac) {
        if (Test-Path "/opt/homebrew/opt/openjdk@17/bin") {
            $env:PATH = "/opt/homebrew/opt/openjdk@17/bin$sep$env:PATH"
            if (-not $env:JAVA_HOME) { $env:JAVA_HOME = "/opt/homebrew/opt/openjdk@17" }
        }
        if (Test-Path "/opt/homebrew/opt/gradle@8/bin") {
            $env:PATH = "/opt/homebrew/opt/gradle@8/bin$sep$env:PATH"
        }
    }
    if (-not $env:ANDROID_HOME -and $env:ANDROID_SDK_ROOT) {
        $env:ANDROID_HOME = $env:ANDROID_SDK_ROOT
    }
    if (-not $env:ANDROID_HOME) {
        $sdkCandidates = @()
        if ($env:LOCALAPPDATA) { $sdkCandidates += (Join-Path $env:LOCALAPPDATA "Android/Sdk") }
        $sdkCandidates += @(
            (Join-Path $HOME "Library/Android/sdk"),
            (Join-Path $HOME "Android/Sdk"),
            "/opt/android-sdk"
        )
        foreach ($candidate in $sdkCandidates) {
            if ($candidate -and (Test-Path $candidate)) {
                $env:ANDROID_HOME = $candidate
                break
            }
        }
    }
    if ($env:ANDROID_HOME) {
        if (-not $env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT = $env:ANDROID_HOME }
        $platformTools = Join-Path $env:ANDROID_HOME "platform-tools"
        if (Test-Path $platformTools) {
            $env:PATH = "$platformTools$sep$env:PATH"
        }
        if (-not $env:ANDROID_NDK_HOME) {
            $ndkParent = Join-Path $env:ANDROID_HOME "ndk"
            if (Test-Path $ndkParent) {
                $latest = Get-ChildItem -Path $ndkParent -Directory | Sort-Object Name -Descending | Select-Object -First 1
                if ($latest) { $env:ANDROID_NDK_HOME = $latest.FullName }
            }
        }
    }
}

function Get-AdbConnectedSerials {
    $adb = Get-Command adb -ErrorAction SilentlyContinue
    if (-not $adb) { return @() }
    $lines = & $adb.Source devices 2>$null
    $serials = @()
    foreach ($line in $lines) {
        if ($line -match "^(\S+)\s+device$") {
            $serials += $Matches[1]
        }
    }
    return $serials
}

function Detect-TargetPlatform {
    if ($Platform -ne "auto") { return $Platform }
    Setup-AndroidEnv
    $hasAndroid = (Get-AdbConnectedSerials).Count -gt 0
    $hasIos = $false
    if ($IsMac -and (Get-Command xcrun -ErrorAction SilentlyContinue)) {
        $dc = (& xcrun devicectl list devices 2>$null) -join "`n"
        if ($dc -match "available \(paired\)") { $hasIos = $true }
    }
    $exeName = if ($IsWin) { "scoria-sideload.exe" } else { "scoria-sideload" }
    $cachedCli = Join-Path $RootDir "tools/scoria-sideload/target/release/$exeName"
    if (-not $hasIos -and (Test-Path $cachedCli)) {
        $devs = & $cachedCli devices 2>$null
        if ($devs -and ($devs -join "`n") -notmatch "No iOS devices connected") {
            $hasIos = $true
        }
    }

    if ($hasIos -and $hasAndroid) { return "both" }
    if ($hasIos) { return "ios" }
    if ($hasAndroid) { return "android" }
    if ($Ipa) { return "ios" }
    if ($Apk) { return "android" }
    if ($IsMac) { return "both" }
    return "android"
}

function Install-Ios {
    $artifact = ""
    if ($Ipa) {
        $artifact = Resolve-RepoPath $Ipa
        if (-not (Test-Path $artifact)) { throw "IPA/.app not found at $artifact" }
    } elseif ($NoBuild) {
        $defaultIpa = Join-Path $RootDir "target/ScoriaMobile.ipa"
        $defaultApp = Join-Path $RootDir "target/ios-build/ScoriaMobile.app"
        if (Test-Path $defaultIpa) { $artifact = $defaultIpa }
        elseif (Test-Path $defaultApp) { $artifact = $defaultApp }
        else { throw "No existing iOS artifact found. Re-run without -NoBuild or pass -Ipa <PATH>." }
    } else {
        if (-not $IsMac) {
            $defaultIpa = Join-Path $RootDir "target/ScoriaMobile.ipa"
            if (Test-Path $defaultIpa) {
                $artifact = $defaultIpa
            } else {
                throw "Building iOS from source requires macOS + Xcode. Pass -Ipa <PATH> pointing to ScoriaMobile.ipa built on macOS or downloaded from Releases."
            }
        } else {
            & bash (Join-Path $RootDir "mobile/ios/scripts/build-rust-xcframework.sh")
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
            if (Get-Command xcodegen -ErrorAction SilentlyContinue) {
                & xcodegen generate --spec (Join-Path $RootDir "mobile/ios/project.yml")
                if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
            }
            $outDir = Join-Path $RootDir "target/ios-build"
            $derived = Join-Path $RootDir "target/ios-derived"
            if (Test-Path $outDir) { Remove-Item -Recurse -Force $outDir }
            New-Item -ItemType Directory -Force -Path $outDir | Out-Null

            $xArgs = @(
                "build",
                "-project", (Join-Path $RootDir "mobile/ios/ScoriaMobile.xcodeproj"),
                "-scheme", "ScoriaMobile",
                "-configuration", "Release",
                "-destination", "generic/platform=iOS",
                "-derivedDataPath", $derived,
                "CONFIGURATION_BUILD_DIR=$outDir"
            )
            if ($Team) {
                $xArgs += @("DEVELOPMENT_TEAM=$Team", "-allowProvisioningUpdates")
            } elseif ($Method -eq "devicectl") {
                throw "Pass -Team <TEAM_ID> when using -Method devicectl without -Ipa."
            } else {
                $xArgs += @("CODE_SIGNING_ALLOWED=NO", "CODE_SIGNING_REQUIRED=NO")
            }
            & xcodebuild @xArgs
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

            $builtApp = Get-ChildItem -Path $outDir -Filter "*.app" -Directory | Select-Object -First 1
            if (-not $builtApp) { throw "Failed to locate built .app under $outDir" }

            $stage = Join-Path ([System.IO.Path]::GetTempPath()) ("scoria-ipa-" + [guid]::NewGuid().ToString("N"))
            $payloadDir = Join-Path $stage "Payload"
            New-Item -ItemType Directory -Force -Path $payloadDir | Out-Null
            Copy-Item -Recurse -Force $builtApp.FullName (Join-Path $payloadDir $builtApp.Name)
            $ipaOut = Join-Path $RootDir "target/ScoriaMobile.ipa"
            if (Test-Path $ipaOut) { Remove-Item -Force $ipaOut }
            & ditto -c -k --sequesterRsrc --keepParent $payloadDir $ipaOut
            Remove-Item -Recurse -Force $stage
            $artifact = $ipaOut
            Write-Host "Packaged $artifact"
        }
    }

    if ($BuildOnly) {
        Write-Host "iOS build complete: $artifact"
        return
    }

    $chosenMethod = $Method
    if ($chosenMethod -eq "auto") {
        if ($IsMac -and $Team -and (Get-Command xcrun -ErrorAction SilentlyContinue)) {
            $chosenMethod = "devicectl"
        } else {
            $chosenMethod = "isideload"
        }
    }

    if ($chosenMethod -eq "devicectl") {
        if (-not $IsMac) { throw "-Method devicectl is only supported on macOS." }
        $appToInstall = $artifact
        $tempDir = $null
        if ($artifact -like "*.ipa") {
            $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("scoria-ios-" + [guid]::NewGuid().ToString("N"))
            Expand-Archive -Path $artifact -DestinationPath $tempDir -Force
            $foundApp = Get-ChildItem -Path (Join-Path $tempDir "Payload") -Filter "*.app" -Directory | Select-Object -First 1
            if (-not $foundApp) { throw "No .app found inside $artifact" }
            $appToInstall = $foundApp.FullName
        }
        $devId = $IosDevice
        if (-not $devId) { throw "Pass -IosDevice <IDENTIFIER> when using -Method devicectl from PowerShell." }
        & xcrun devicectl device install app --device $devId $appToInstall
        if ($tempDir -and (Test-Path $tempDir)) { Remove-Item -Recurse -Force $tempDir }
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        return
    }

    $bin = Ensure-SideloadCli
    $cliArgs = @(
        "install", $artifact,
        "--extensions", $Extensions,
        "--max-certs", $MaxCerts
    )
    if ($IosDevice) { $cliArgs += @("--udid", $IosDevice) }
    if ($Email) { $cliArgs += @("--email", $Email) }
    if ($PasswordStdin) { $cliArgs += "--password-stdin" }
    if ($PromptCredentials) { $cliArgs += "--prompt-credentials" }
    if ($NoSaveCredentials) { $cliArgs += "--no-save-credentials" }
    if ($AnisetteUrl) { $cliArgs += @("--anisette-url", $AnisetteUrl) }
    if ($NoKeyring) { $cliArgs += "--no-keyring" }

    & $bin @cliArgs
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

function Install-Android {
    Setup-AndroidEnv
    $apkPath = ""

    if ($Apk) {
        $apkPath = Resolve-RepoPath $Apk
        if (-not (Test-Path $apkPath)) { throw "APK not found at $apkPath" }
    } elseif ($NoBuild) {
        $apkPath = if ($Release) {
            $signed = Join-Path $RootDir "mobile/android/app/build/outputs/apk/release/app-release.apk"
            if (Test-Path $signed) { $signed } else { Join-Path $RootDir "mobile/android/app/build/outputs/apk/release/app-release-unsigned.apk" }
        } else {
            Join-Path $RootDir "mobile/android/app/build/outputs/apk/debug/app-debug.apk"
        }
        if (-not (Test-Path $apkPath)) { throw "No existing APK found at $apkPath; re-run without -NoBuild or pass -Apk <PATH>." }
    } else {
        & (Join-Path $RootDir "mobile/android/scripts/build-rust-jni.ps1")
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

        $gradlew = if ($IsWin) { Join-Path $RootDir "mobile/android/gradlew.bat" } else { Join-Path $RootDir "mobile/android/gradlew" }
        $gradleCmd = if (Test-Path $gradlew) { $gradlew } else { (Get-Command gradle -ErrorAction SilentlyContinue).Source }
        if (-not $gradleCmd) {
            throw "gradle / gradlew not found. Install Gradle 8+ or add it to PATH."
        }
        $task = if ($Release) { "assembleRelease" } else { "assembleDebug" }
        Write-Host "Building Android APK ($task)..."
        Push-Location (Join-Path $RootDir "mobile/android")
        try {
            & $gradleCmd $task
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        } finally {
            Pop-Location
        }
        $apkPath = if ($Release) {
            $signed = Join-Path $RootDir "mobile/android/app/build/outputs/apk/release/app-release.apk"
            if (Test-Path $signed) { $signed } else { Join-Path $RootDir "mobile/android/app/build/outputs/apk/release/app-release-unsigned.apk" }
        } else {
            Join-Path $RootDir "mobile/android/app/build/outputs/apk/debug/app-debug.apk"
        }
    }

    if ($BuildOnly) {
        Write-Host "Android build complete: $apkPath"
        return
    }

    $adb = Get-Command adb -ErrorAction SilentlyContinue
    if (-not $adb) {
        throw "adb not found. Install Android Platform-Tools and ensure adb is on PATH or under ANDROID_HOME\platform-tools."
    }

    $serial = $AndroidDevice
    if (-not $serial) {
        $connected = Get-AdbConnectedSerials
        if ($connected.Count -eq 0) {
            & $adb.Source devices
            throw "No authorized Android devices or emulators detected over adb. Connect with USB debugging enabled and accept the RSA prompt."
        }
        if ($connected.Count -gt 1) {
            throw "Multiple Android devices connected ($($connected -join ', ')). Pass -AndroidDevice <SERIAL>."
        }
        $serial = $connected[0]
    }

    Write-Host "Installing $apkPath onto Android device $serial..."
    & $adb.Source -s $serial install -r -d $apkPath
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    if (-not $NoLaunch) {
        & $adb.Source -s $serial shell am start -n "cc.scoria.mobile/.MainActivity" | Out-Null
    }
    Write-Host "Scoria Mobile installed on Android device $serial."
}

$target = Detect-TargetPlatform
Write-Host "Scoria Mobile target platform: $target"

switch ($target) {
    "ios" { Install-Ios }
    "android" { Install-Android }
    "both" {
        Install-Ios
        Install-Android
    }
}
