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

1. Install targets:
   ```bash
   rustup target add aarch64-apple-ios aarch64-apple-ios-sim
   ```
2. Build static libraries for device and Simulator:
   ```bash
   cargo build --release --target aarch64-apple-ios -p scoria-mobile
   cargo build --release --target aarch64-apple-ios-sim -p scoria-mobile
   ```
3. Optional XCFramework bundle for Xcode:
   ```bash
   xcodebuild -create-xcframework \
     -library target/aarch64-apple-ios/release/libscoria_mobile.a \
     -headers crates/scoria-mobile/include \
     -library target/aarch64-apple-ios-sim/release/libscoria_mobile.a \
     -headers crates/scoria-mobile/include \
     -output target/ScoriaMobile.xcframework
   ```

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

## Incremental PR Roadmap

1. **Mobile core bridge & build docs** (`crates/scoria-mobile`, `docs/mobile.md`)
2. **iOS (Xcode) app skeleton & vault opener** — SwiftUI shell linking `ScoriaMobile.xcframework`, opening a vault via Document Picker (`UIDocumentPickerViewController` / security-scoped bookmarks), listing files/folders
3. **Android app skeleton & vault opener** — Gradle + Kotlin/JNI shell loading `libscoria_mobile.so`, opening a vault via SAF (`ACTION_OPEN_DOCUMENT_TREE`), listing files/folders
4. **Mobile navigation shell & Markdown reader** — touch drawer/tabs matching Obsidian's mobile layout + reading view
5. **Mobile Markdown editor & byte-preserving save** — mobile toolbar + safe writes via `scoria_mobile_write_note`
6. **Search, quick switcher, backlinks & outline** — wire `scoria_mobile_search_json` / `scoria_mobile_quick_switch_json`
7. **Mobile Settings & theming parity** — `.obsidian/appearance.json` and theme variable support
