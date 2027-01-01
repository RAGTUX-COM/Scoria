#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
cd "$ROOT_DIR"

if [[ -d "$HOME/.cargo/bin" ]]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi

OS_NAME="$(uname -s)"
CLEANUP_DIRS=()

cleanup_dirs() {
  local dir
  for dir in ${CLEANUP_DIRS[@]+"${CLEANUP_DIRS[@]}"}; do
    [[ -n "$dir" && -d "$dir" ]] && rm -rf "$dir"
  done
}
trap cleanup_dirs EXIT
PLATFORM="auto"        # auto | ios | android | both
NO_BUILD=0
BUILD_ONLY=0
LAUNCH_APP=1
ANDROID_BUILD_TYPE="debug"

IPA_OVERRIDE=""
APK_OVERRIDE=""
IOS_METHOD="auto"      # auto | devicectl | isideload
IOS_TEAM="${SCORIA_IOS_TEAM:-}"
IOS_DEVICE=""
ANDROID_DEVICE=""

APPLE_EMAIL="${SCORIA_APPLE_ID:-}"
PASSWORD_STDIN=0
PROMPT_CREDENTIALS=0
NO_SAVE_CREDENTIALS=0
FORGET_CREDENTIALS=0
ANISETTE_URL="${SCORIA_ANISETTE_URL:-}"
EXTENSIONS_MODE="reuse-main"
MAX_CERTS_MODE="prompt"
NO_KEYRING=0

usage() {
  cat <<'EOF'
Usage: mobile/scripts/sideload.sh [options]

Dedicated Scoria Mobile builder & sideloader for iOS and Android.
Runs on macOS, Linux, and Windows (Git Bash / MSYS2 / WSL; use
mobile/scripts/sideload.ps1 for native Windows PowerShell).

Platform & Build Options:
  --platform <TARGET>     auto | ios | android | both (default: auto)
  --no-build              Skip building from source; use existing artifact
  --build-only            Build/package target/ScoriaMobile.ipa and/or APK without installing
  --no-launch             Do not auto-launch after Android install

iOS Options:
  --ipa <PATH>            Sideload an existing .ipa or .app bundle (implies --no-build for iOS;
                          required on Windows/Linux unless target/ScoriaMobile.ipa already exists)
  --method <MODE>         auto | devicectl | isideload (default: auto)
  --team <TEAM_ID>        Apple Development team ID for Xcode signing on macOS (or SCORIA_IOS_TEAM)
  --ios-device, --udid <ID>
                          Target iOS UDID or CoreDevice identifier
  --email <EMAIL>         Apple ID email for Anisette sideloading (or SCORIA_APPLE_ID)
  --password-stdin        Read Apple ID password line from stdin
  --prompt-credentials    Ignore saved OS credential store email/password and prompt again
  --no-save-credentials   Do not save entered credentials to OS credential store
  --forget-credentials    Remove saved Apple ID credentials from OS credential store and exit
  --anisette-url <URL>    Remote Anisette v3 server URL (or SCORIA_ANISETTE_URL)
  --extensions <MODE>     reuse-main | register-all (default: reuse-main)
  --max-certs <MODE>      prompt | revoke | error (default: prompt)
  --no-keyring            Use 0700 filesystem storage instead of OS keyring

Android Options:
  --apk <PATH>            Install an existing .apk instead of building mobile/android
  --android-device, --serial <ID>
                          Target adb device serial
  --release               Build assembleRelease instead of assembleDebug

Shared Device Shortcut:
  --device <ID>           Apply device ID to whichever platform is selected

  -h, --help              Show this help message
EOF
}

SHARED_DEVICE=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --platform)
      [[ $# -ge 2 ]] || { echo "--platform requires a value" >&2; exit 2; }
      PLATFORM="$2"
      shift 2
      ;;
    --no-build)
      NO_BUILD=1
      shift
      ;;
    --build-only)
      BUILD_ONLY=1
      shift
      ;;
    --no-launch)
      LAUNCH_APP=0
      shift
      ;;
    --ipa)
      [[ $# -ge 2 ]] || { echo "--ipa requires a path" >&2; exit 2; }
      IPA_OVERRIDE="$2"
      shift 2
      ;;
    --apk)
      [[ $# -ge 2 ]] || { echo "--apk requires a path" >&2; exit 2; }
      APK_OVERRIDE="$2"
      shift 2
      ;;
    --method)
      [[ $# -ge 2 ]] || { echo "--method requires auto, devicectl, or isideload" >&2; exit 2; }
      IOS_METHOD="$2"
      shift 2
      ;;
    --team)
      [[ $# -ge 2 ]] || { echo "--team requires a team ID" >&2; exit 2; }
      IOS_TEAM="$2"
      shift 2
      ;;
    --device)
      [[ $# -ge 2 ]] || { echo "--device requires an identifier" >&2; exit 2; }
      SHARED_DEVICE="$2"
      shift 2
      ;;
    --ios-device|--udid)
      [[ $# -ge 2 ]] || { echo "$1 requires a UDID" >&2; exit 2; }
      IOS_DEVICE="$2"
      shift 2
      ;;
    --android-device|--serial)
      [[ $# -ge 2 ]] || { echo "$1 requires a serial" >&2; exit 2; }
      ANDROID_DEVICE="$2"
      shift 2
      ;;
    --release)
      ANDROID_BUILD_TYPE="release"
      shift
      ;;
    --email)
      [[ $# -ge 2 ]] || { echo "--email requires an Apple ID" >&2; exit 2; }
      APPLE_EMAIL="$2"
      shift 2
      ;;
    --password-stdin)
      PASSWORD_STDIN=1
      shift
      ;;
    --prompt-credentials)
      PROMPT_CREDENTIALS=1
      shift
      ;;
    --no-save-credentials)
      NO_SAVE_CREDENTIALS=1
      shift
      ;;
    --forget-credentials)
      FORGET_CREDENTIALS=1
      shift
      ;;
    --anisette-url)
      [[ $# -ge 2 ]] || { echo "--anisette-url requires a URL" >&2; exit 2; }
      ANISETTE_URL="$2"
      shift 2
      ;;
    --extensions)
      [[ $# -ge 2 ]] || { echo "--extensions requires reuse-main or register-all" >&2; exit 2; }
      EXTENSIONS_MODE="$2"
      shift 2
      ;;
    --max-certs)
      [[ $# -ge 2 ]] || { echo "--max-certs requires prompt, revoke, or error" >&2; exit 2; }
      MAX_CERTS_MODE="$2"
      shift 2
      ;;
    --no-keyring)
      NO_KEYRING=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

case "$PLATFORM" in
  auto|ios|android|both) ;;
  *) echo "--platform must be auto, ios, android, or both" >&2; exit 2 ;;
esac

case "$IOS_METHOD" in
  auto|devicectl|isideload) ;;
  *) echo "--method must be auto, devicectl, or isideload" >&2; exit 2 ;;
esac

if [[ -n "$SHARED_DEVICE" ]]; then
  [[ -n "$IOS_DEVICE" ]] || IOS_DEVICE="$SHARED_DEVICE"
  [[ -n "$ANDROID_DEVICE" ]] || ANDROID_DEVICE="$SHARED_DEVICE"
fi

resolve_path() {
  local raw="$1"
  if [[ "$raw" == /* ]] || [[ "$raw" =~ ^[A-Za-z]:[/\\] ]]; then
    echo "$raw"
  else
    echo "$ROOT_DIR/$raw"
  fi
}

ensure_sideload_cli() {
  command -v cargo >/dev/null 2>&1 || {
    echo "Rust/Cargo is required to build tools/scoria-sideload." >&2
    exit 1
  }
  local manifest="$ROOT_DIR/tools/scoria-sideload/Cargo.toml"
  local bin="$ROOT_DIR/tools/scoria-sideload/target/release/scoria-sideload"
  if [[ "$OS_NAME" == MINGW* || "$OS_NAME" == MSYS* || "$OS_NAME" == CYGWIN* ]]; then
    bin="${bin}.exe"
  fi
  echo "Building tools/scoria-sideload helper..." >&2
  cargo build --release --manifest-path "$manifest" >&2
  [[ -x "$bin" ]] || {
    echo "Expected sideload helper missing at $bin" >&2
    exit 1
  }
  echo "$bin"
}

if [[ "$FORGET_CREDENTIALS" -eq 1 ]]; then
  BIN="$(ensure_sideload_cli)"
  if [[ -n "$APPLE_EMAIL" ]]; then
    exec "$BIN" forget-credentials --email "$APPLE_EMAIL"
  else
    exec "$BIN" forget-credentials
  fi
fi

setup_android_env() {
  if [[ "$OS_NAME" == "Darwin" ]]; then
    if [[ -d "/opt/homebrew/opt/openjdk@17/bin" ]]; then
      export PATH="/opt/homebrew/opt/openjdk@17/bin:$PATH"
      export JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk@17}"
    fi
    if [[ -d "/opt/homebrew/opt/gradle@8/bin" ]]; then
      export PATH="/opt/homebrew/opt/gradle@8/bin:$PATH"
    fi
    if [[ -z "${ANDROID_HOME:-}" && -d "$HOME/Library/Android/sdk" ]]; then
      export ANDROID_HOME="$HOME/Library/Android/sdk"
    fi
  else
    if [[ -z "${ANDROID_HOME:-}" ]]; then
      for candidate in "$HOME/Android/Sdk" "/opt/android-sdk" "${LOCALAPPDATA:-}/Android/Sdk"; do
        if [[ -n "$candidate" && -d "$candidate" ]]; then
          export ANDROID_HOME="$candidate"
          break
        fi
      done
    fi
  fi

  if [[ -n "${ANDROID_SDK_ROOT:-}" && -z "${ANDROID_HOME:-}" ]]; then
    export ANDROID_HOME="$ANDROID_SDK_ROOT"
  fi
  if [[ -n "${ANDROID_HOME:-}" ]]; then
    export ANDROID_SDK_ROOT="${ANDROID_SDK_ROOT:-$ANDROID_HOME}"
    if [[ -d "$ANDROID_HOME/platform-tools" ]]; then
      export PATH="$ANDROID_HOME/platform-tools:$PATH"
    fi
    if [[ -z "${ANDROID_NDK_HOME:-}" && -d "$ANDROID_HOME/ndk" ]]; then
      local latest_ndk
      latest_ndk="$(ls -1 "$ANDROID_HOME/ndk" 2>/dev/null | sort -V | tail -n 1 || true)"
      if [[ -n "$latest_ndk" ]]; then
        export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/$latest_ndk"
      fi
    fi
  fi
}

adb_bin() {
  if command -v adb >/dev/null 2>&1; then
    echo "adb"
  elif command -v adb.exe >/dev/null 2>&1; then
    echo "adb.exe"
  elif [[ -n "${ANDROID_HOME:-}" && -x "$ANDROID_HOME/platform-tools/adb" ]]; then
    echo "$ANDROID_HOME/platform-tools/adb"
  elif [[ -n "${ANDROID_HOME:-}" && -x "$ANDROID_HOME/platform-tools/adb.exe" ]]; then
    echo "$ANDROID_HOME/platform-tools/adb.exe"
  else
    return 1
  fi
}

gradle_bin() {
  if [[ -x "$ROOT_DIR/mobile/android/gradlew" ]]; then
    echo "$ROOT_DIR/mobile/android/gradlew"
  elif command -v gradle >/dev/null 2>&1; then
    echo "gradle"
  else
    return 1
  fi
}

detect_platforms() {
  if [[ "$PLATFORM" != "auto" ]]; then
    echo "$PLATFORM"
    return
  fi

  setup_android_env
  local has_android=0
  local has_ios=0

  local adb_cmd
  if adb_cmd="$(adb_bin 2>/dev/null)"; then
    if "$adb_cmd" devices 2>/dev/null | awk 'NR>1 && $2=="device" {found=1} END {exit !found}'; then
      has_android=1
    fi
  fi

  if [[ "$OS_NAME" == "Darwin" ]] && command -v xcrun >/dev/null 2>&1; then
    if xcrun devicectl list devices 2>/dev/null | grep -q "available (paired)"; then
      has_ios=1
    fi
  fi
  if [[ "$has_ios" -eq 0 && -x "$ROOT_DIR/tools/scoria-sideload/target/release/scoria-sideload" ]]; then
    if "$ROOT_DIR/tools/scoria-sideload/target/release/scoria-sideload" devices 2>/dev/null | grep -q .; then
      has_ios=1
    fi
  fi

  if [[ "$has_ios" -eq 1 && "$has_android" -eq 1 ]]; then
    echo "both"
  elif [[ "$has_ios" -eq 1 ]]; then
    echo "ios"
  elif [[ "$has_android" -eq 1 ]]; then
    echo "android"
  elif [[ -n "$IPA_OVERRIDE" ]]; then
    echo "ios"
  elif [[ -n "$APK_OVERRIDE" ]]; then
    echo "android"
  elif [[ "$OS_NAME" == "Darwin" ]]; then
    echo "both"
  else
    echo "android"
  fi
}

package_ipa_from_app() {
  local app_dir="$1"
  local ipa_out="$2"
  local stage
  stage="$(mktemp -d "${TMPDIR:-/tmp}/scoria-ipa.XXXXXXXX")"
  CLEANUP_DIRS+=("$stage")
  mkdir -p "$stage/Payload"
  cp -R "$app_dir" "$stage/Payload/$(basename "$app_dir")"
  rm -f "$ipa_out"
  if command -v ditto >/dev/null 2>&1; then
    ditto -c -k --sequesterRsrc --keepParent "$stage/Payload" "$ipa_out"
  else
    (cd "$stage" && zip -qr "$ipa_out" Payload)
  fi
  rm -rf "$stage"
}

build_ios_artifact() {
  [[ "$OS_NAME" == "Darwin" ]] || {
    echo "Building iOS from source requires macOS + Xcode. Pass --ipa <PATH> with an IPA built on macOS." >&2
    exit 1
  }

  "$ROOT_DIR/mobile/ios/scripts/build-rust-xcframework.sh" >&2
  if command -v xcodegen >/dev/null 2>&1; then
    xcodegen generate --spec "$ROOT_DIR/mobile/ios/project.yml" >&2
  fi

  local out_dir="$ROOT_DIR/target/ios-build"
  local derived="$ROOT_DIR/target/ios-derived"
  rm -rf "$out_dir"
  mkdir -p "$out_dir"

  local xcode_args=(
    -project "$ROOT_DIR/mobile/ios/ScoriaMobile.xcodeproj"
    -scheme ScoriaMobile
    -configuration Release
    -destination "generic/platform=iOS"
    -derivedDataPath "$derived"
    "CONFIGURATION_BUILD_DIR=$out_dir"
  )

  if [[ -n "$IOS_TEAM" ]]; then
    xcode_args+=("DEVELOPMENT_TEAM=$IOS_TEAM" "-allowProvisioningUpdates")
  elif [[ "$IOS_METHOD" == "devicectl" ]]; then
    echo "Pass --team <TEAM_ID> (or configure DEVELOPMENT_TEAM) when using --method devicectl without --ipa." >&2
    exit 1
  else
    xcode_args+=("CODE_SIGNING_ALLOWED=NO" "CODE_SIGNING_REQUIRED=NO")
  fi

  echo "Building ScoriaMobile iOS app..." >&2
  xcodebuild build "${xcode_args[@]}" >&2

  local built_app
  built_app="$(find "$out_dir" -maxdepth 2 -name '*.app' | head -n 1)"
  [[ -n "$built_app" && -d "$built_app" ]] || {
    echo "Failed to locate built .app under $out_dir" >&2
    exit 1
  }

  local ipa_out="$ROOT_DIR/target/ScoriaMobile.ipa"
  package_ipa_from_app "$built_app" "$ipa_out"
  echo "Packaged $ipa_out" >&2
  echo "$ipa_out"
}

run_ios() {
  local artifact=""
  if [[ -n "$IPA_OVERRIDE" ]]; then
    artifact="$(resolve_path "$IPA_OVERRIDE")"
    [[ -e "$artifact" ]] || { echo "IPA/.app not found at $artifact" >&2; exit 1; }
  elif [[ "$NO_BUILD" -eq 1 ]]; then
    if [[ -f "$ROOT_DIR/target/ScoriaMobile.ipa" ]]; then
      artifact="$ROOT_DIR/target/ScoriaMobile.ipa"
    elif [[ -d "$ROOT_DIR/target/ios-build/ScoriaMobile.app" ]]; then
      artifact="$ROOT_DIR/target/ios-build/ScoriaMobile.app"
    else
      echo "No existing iOS artifact found. Re-run without --no-build or pass --ipa <PATH>." >&2
      exit 1
    fi
  else
    artifact="$(build_ios_artifact)"
  fi

  if [[ "$BUILD_ONLY" -eq 1 ]]; then
    echo "iOS build complete: $artifact"
    return
  fi

  local work=""
  work="$(mktemp -d "${TMPDIR:-/tmp}/scoria-ios-install.XXXXXXXX")"
  CLEANUP_DIRS+=("$work")

  local app_bundle=""
  if [[ -d "$artifact" && "$artifact" == *.app ]]; then
    app_bundle="$artifact"
  else
    unzip -q "$artifact" -d "$work/unzipped"
    app_bundle="$(find "$work/unzipped/Payload" -maxdepth 1 -name '*.app' | head -n 1 || true)"
  fi

  local has_provision=0
  if [[ "$OS_NAME" == "Darwin" && -n "$app_bundle" && -f "$app_bundle/embedded.mobileprovision" ]]; then
    if codesign --verify --deep --strict "$app_bundle" >/dev/null 2>&1; then
      has_provision=1
    fi
  fi

  local method="$IOS_METHOD"
  if [[ "$method" == "auto" ]]; then
    if [[ "$has_provision" -eq 1 ]] && command -v xcrun >/dev/null 2>&1; then
      method="devicectl"
    else
      method="isideload"
    fi
  fi

  if [[ "$method" == "devicectl" ]]; then
    [[ "$OS_NAME" == "Darwin" ]] || {
      echo "--method devicectl is only available on macOS." >&2
      exit 1
    }
    [[ "$has_provision" -eq 1 ]] || {
      echo "$artifact has no valid Xcode provisioning profile; re-run with --team <TEAM_ID> or --method isideload." >&2
      exit 1
    }
    local dev_id="$IOS_DEVICE"
    if [[ -z "$dev_id" ]]; then
      xcrun devicectl list devices --json-output "$work/devices.json" >/dev/null 2>&1 || true
      if [[ -f "$work/devices.json" ]] && command -v python3 >/dev/null 2>&1; then
        dev_id="$(python3 - "$work/devices.json" <<'PY'
import json, sys
with open(sys.argv[1], "r", encoding="utf-8") as f:
    data = json.load(f)
devices = data.get("result", {}).get("devices", [])
candidates = [
    d.get("identifier")
    for d in devices
    if d.get("connectionProperties", {}).get("pairingState") == "paired"
    and d.get("deviceProperties", {}).get("platform") == "iOS"
    and d.get("identifier")
]
if len(candidates) == 1:
    print(candidates[0])
PY
)"
      fi
    fi
    [[ -n "$dev_id" ]] || {
      echo "Could not auto-select a single paired iPhone via devicectl; pass --ios-device <ID>." >&2
      xcrun devicectl list devices >&2 || true
      exit 1
    }
    echo "Installing provisioned Scoria Mobile onto $dev_id via xcrun devicectl..."
    xcrun devicectl device install app --device "$dev_id" "$app_bundle"
  else
    local bin
    bin="$(ensure_sideload_cli)"
    local args=(
      install "$artifact"
      --extensions "$EXTENSIONS_MODE"
      --max-certs "$MAX_CERTS_MODE"
    )
    [[ -z "$IOS_DEVICE" ]] || args+=(--udid "$IOS_DEVICE")
    [[ -z "$APPLE_EMAIL" ]] || args+=(--email "$APPLE_EMAIL")
    [[ "$PASSWORD_STDIN" -eq 0 ]] || args+=(--password-stdin)
    [[ "$PROMPT_CREDENTIALS" -eq 0 ]] || args+=(--prompt-credentials)
    [[ "$NO_SAVE_CREDENTIALS" -eq 0 ]] || args+=(--no-save-credentials)
    [[ -z "$ANISETTE_URL" ]] || args+=(--anisette-url "$ANISETTE_URL")
    [[ "$NO_KEYRING" -eq 0 ]] || args+=(--no-keyring)
    "$bin" "${args[@]}"
  fi
}

run_android() {
  setup_android_env
  local apk_path=""

  if [[ -n "$APK_OVERRIDE" ]]; then
    apk_path="$(resolve_path "$APK_OVERRIDE")"
    [[ -f "$apk_path" ]] || { echo "APK not found at $apk_path" >&2; exit 1; }
  elif [[ "$NO_BUILD" -eq 1 ]]; then
    if [[ "$ANDROID_BUILD_TYPE" == "release" ]]; then
      apk_path="$ROOT_DIR/mobile/android/app/build/outputs/apk/release/app-release-unsigned.apk"
      [[ -f "$ROOT_DIR/mobile/android/app/build/outputs/apk/release/app-release.apk" ]] && \
        apk_path="$ROOT_DIR/mobile/android/app/build/outputs/apk/release/app-release.apk"
    else
      apk_path="$ROOT_DIR/mobile/android/app/build/outputs/apk/debug/app-debug.apk"
    fi
    [[ -f "$apk_path" ]] || { echo "No existing APK found at $apk_path; re-run without --no-build or pass --apk <PATH>." >&2; exit 1; }
  else
    "$ROOT_DIR/mobile/android/scripts/build-rust-jni.sh"
    local gradle_cmd
    gradle_cmd="$(gradle_bin)" || {
      echo "gradle / gradlew not found. Install Gradle 8+ or open mobile/android in Android Studio." >&2
      exit 1
    }
    local task="assembleDebug"
    [[ "$ANDROID_BUILD_TYPE" == "release" ]] && task="assembleRelease"
    echo "Building Android APK ($task)..." >&2
    (cd "$ROOT_DIR/mobile/android" && "$gradle_cmd" "$task")
    if [[ "$ANDROID_BUILD_TYPE" == "release" ]]; then
      apk_path="$ROOT_DIR/mobile/android/app/build/outputs/apk/release/app-release.apk"
      [[ -f "$apk_path" ]] || apk_path="$ROOT_DIR/mobile/android/app/build/outputs/apk/release/app-release-unsigned.apk"
    else
      apk_path="$ROOT_DIR/mobile/android/app/build/outputs/apk/debug/app-debug.apk"
    fi
  fi

  if [[ "$BUILD_ONLY" -eq 1 ]]; then
    echo "Android build complete: $apk_path"
    return
  fi

  local adb_cmd
  adb_cmd="$(adb_bin)" || {
    echo "adb not found. Install Android Platform-Tools and ensure adb is on PATH or under ANDROID_HOME/platform-tools." >&2
    exit 1
  }

  local serial="$ANDROID_DEVICE"
  if [[ -z "$serial" ]]; then
    local connected=()
    local line=""
    while IFS= read -r line; do
      [[ -n "$line" ]] && connected+=("$line")
    done < <("$adb_cmd" devices 2>/dev/null | awk 'NR>1 && $2=="device" {print $1}')
    if [[ "${#connected[@]}" -eq 0 ]]; then
      echo "No authorized Android devices or emulators detected over adb. Connect with USB debugging enabled and accept the RSA prompt." >&2
      "$adb_cmd" devices >&2 || true
      exit 1
    elif [[ "${#connected[@]}" -gt 1 ]]; then
      echo "Multiple Android devices connected (${connected[*]}). Pass --android-device <SERIAL>." >&2
      exit 1
    fi
    serial="${connected[0]}"
  fi

  echo "Installing $apk_path onto Android device $serial..."
  "$adb_cmd" -s "$serial" install -r -d "$apk_path"
  if [[ "$LAUNCH_APP" -eq 1 ]]; then
    "$adb_cmd" -s "$serial" shell am start -n "cc.scoria.mobile/.MainActivity" >/dev/null 2>&1 || true
  fi
  echo "Scoria Mobile installed on Android device $serial."
}

TARGET="$(detect_platforms)"
echo "Scoria Mobile target platform: $TARGET"

case "$TARGET" in
  ios)
    run_ios
    ;;
  android)
    run_android
    ;;
  both)
    run_ios
    run_android
    ;;
esac
