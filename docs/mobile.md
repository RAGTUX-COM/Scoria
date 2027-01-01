# Scoria Mobile (`scoria-mobile`)

Incremental mobile support (tracked in [issue #60](https://github.com/RAGTUX-COM/Scoria/issues/60)) reuses Scoria's UI-free core crates (`scoria-vault`, `scoria-formats`, `scoria-markdown`, `scoria-cache`, `scoria-text`, `scoria-search`) behind a thin Rust + C ABI bridge (`crates/scoria-mobile`), while leaving native touch UI to Xcode (iOS/iPadOS) and Gradle/NDK (Android).

## Architecture

- **`crates/scoria-mobile`** builds as:
  - `rlib` for Rust unit tests
  - `staticlib` (`libscoria_mobile.a`) for Xcode / Swift
  - `cdylib` (`libscoria_mobile.so`) for Android / JNI
- C header: [`crates/scoria-mobile/include/scoria_mobile.h`](../crates/scoria-mobile/include/scoria_mobile.h)
- Vault compatibility: opens `.obsidian/` vaults unchanged, renders Obsidian Flavored Markdown to HTML, indexes backlinks/headings/tags/links, resolves wikilinks, and performs safe atomic writes (`O_NOFOLLOW` on Unix).

## Building for iOS / iPadOS (macOS host + Xcode)

1. Build `target/ScoriaMobile.xcframework` (installs missing Rust iOS targets if needed, compiles `libscoria_mobile.a` for device + Simulator, and generates the modulemap XCFramework):
   ```bash
   ./mobile/ios/scripts/build-rust-xcframework.sh
   ```
2. Open [`mobile/ios/ScoriaMobile.xcodeproj`](../mobile/ios/ScoriaMobile.xcodeproj) in Xcode (or build/test via CLI on an iOS Simulator):
   ```bash
   xcodebuild test \
     -project mobile/ios/ScoriaMobile.xcodeproj \
     -scheme ScoriaMobile \
     -destination 'platform=iOS Simulator,name=iPhone 17 Pro' \
     CODE_SIGNING_ALLOWED=NO
   ```
   If you edit [`mobile/ios/project.yml`](../mobile/ios/project.yml), regenerate the Xcode project with `xcodegen generate --spec mobile/ios/project.yml`.

## Building for Android (Android NDK + `cargo-ndk`)

1. Build shared libraries (`.so`) into `mobile/android/app/src/main/jniLibs/`:
   ```bash
   ./mobile/android/scripts/build-rust-jni.sh
   ```
   (Requires Android NDK, `cargo-ndk` via `cargo install cargo-ndk`, and Android Rust targets `aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android`.)
2. Open [`mobile/android/`](../mobile/android) in Android Studio, or run unit tests and build the debug APK with Gradle:
   ```bash
   cd mobile/android
   gradle testDebugUnitTest assembleDebug
   ```
   (On Windows PowerShell without Bash, run `./mobile/android/scripts/build-rust-jni.ps1` first.)

## Dedicated Cross-Platform Sideloader (Windows, macOS, Linux)

Scoria includes dedicated installers ([`mobile/scripts/sideload.sh`](../mobile/scripts/sideload.sh) for macOS/Linux/Git Bash and [`mobile/scripts/sideload.ps1`](../mobile/scripts/sideload.ps1) for Windows PowerShell / `pwsh`) backed by [`tools/scoria-sideload`](../tools/scoria-sideload):

- **macOS / Linux / Git Bash:**
  ```bash
  ./mobile/scripts/sideload.sh --platform ios
  ./mobile/scripts/sideload.sh --platform android
  ./mobile/scripts/sideload.sh --platform both
  ```
- **Windows PowerShell:**
  ```powershell
  .\mobile\scripts\sideload.ps1 -Platform android
  .\mobile\scripts\sideload.ps1 -Platform ios -Ipa C:\path\to\ScoriaMobile.ipa
  ```

On macOS, `--platform ios` builds `target/ScoriaMobile.ipa` from `mobile/ios/` and installs either via `xcrun devicectl` (when `--team <TEAM_ID>` or `--method devicectl` provides a provisioned profile) or via `tools/scoria-sideload` (`isideload` + `idevice` + Anisette v3). On Windows and Linux, iOS sideloading signs and installs any prebuilt `.ipa` via `--ipa` (or `target/ScoriaMobile.ipa`) over `usbmuxd` (iTunes / Apple Devices on Windows, `usbmuxd` on Linux), storing Apple ID credentials in the OS credential store unless `--no-save-credentials` or `--no-keyring` is passed. On all three desktop OSes, `--platform android` compiles the Rust JNI `.so` libraries, builds the APK via Gradle, and installs onto the attached `adb` device.

## Incremental PR Roadmap

1. **Mobile core bridge & build docs** (`crates/scoria-mobile`, `docs/mobile.md`)
2. **iOS (Xcode) app skeleton & vault opener** — SwiftUI shell linking `ScoriaMobile.xcframework`, opening a vault via Document Picker (`UIDocumentPickerViewController` / security-scoped bookmarks), listing files/folders
3. **Android app skeleton & vault opener** — Gradle + Kotlin/JNI shell loading `libscoria_mobile.so`, opening a vault via SAF (`ACTION_OPEN_DOCUMENT_TREE`), listing files/folders
4. **Mobile navigation shell & Markdown reader** — touch drawer/tabs matching Obsidian's mobile layout + reading view
5. **Mobile Markdown editor & byte-preserving save** — mobile toolbar + safe writes via `scoria_mobile_write_note`
6. **Search, quick switcher, backlinks & outline** — wire `scoria_mobile_search_json` / `scoria_mobile_quick_switch_json`
7. **Mobile Settings & theming parity** — `.obsidian/appearance.json` and theme variable support
