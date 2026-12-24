# Scoria.app

macOS keeps an application's icon, name and version in a bundle, not in the executable, so the
release archive ships `Scoria.app` and `bundle.sh` is what builds it:

```
jig macos-app                                              # a release build, then the bundle
tools/macos-app/bundle.sh target/release/scoria dist       # an existing binary
```

It lays out `Contents/MacOS/scoria`, `Contents/Resources/scoria.icns`,
`Contents/Info.plist` (from `crates/scoria/resources/macos/Info.plist.in`, with the workspace
version filled in) and `Contents/PkgInfo`, then ad-hoc signs the result so macOS does not call a
bundle something else has touched damaged. The icon is cut by `tools/app-icons/cut.py`.

The ad-hoc signature is not notarization: a copy that arrives with the quarantine flag on it
still wants `right-click > Open` once, or `xattr -dr com.apple.quarantine Scoria.app`. The script
runs anywhere — only the signing step needs a Mac, and it says so and carries on without one.

The archive also holds `scoria` beside the bundle, a symlink to `Scoria.app/Contents/MacOS/scoria`,
so the documented `./scoria ~/notes` keeps working.

`sign.sh` replaces the ad-hoc signature with a Developer ID one, notarizes the bundle and staples
the ticket. The release workflow runs it after `bundle.sh`; without the `APPLE_*` secrets it
prints that it is skipping and the bundle stays ad-hoc signed. It has not run yet: the secrets it
needs and what is unverified are in `docs/scoria/Development.md` under "Releases".
