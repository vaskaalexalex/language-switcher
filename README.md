# LanguageSwitcher for macOS

A tiny, ultra-fast pure-Rust macOS menu-bar app that fixes text typed in the wrong keyboard layout (EN ⇄ RU) with a single tap of the **Option (⌥) key**.

- **With a selection** → converts the selection.
- **Without a selection** → converts the word immediately to the left of the caret.
- **Optional Punto Switcher suite (all OFF by default)** — keeps manual Option-tap mode unchanged out of the box, with opt-in toggles in Settings:
  - **Auto-Switch while typing** (with 3-second `Esc` undo + per-session ignore)
  - **Auto-fix accidental Caps Lock** (`пРИВЕТ` / `ПРивет` → `Привет`)
  - **Auto-Replace snippets** (custom trigger → expansion pairs)
  - **Word Rules** (never auto-switch list)
  - **Extra conversion modes & hotkeys**: Convert Last Line (`⌃⌥L`), Invert Case / Fix Caps (`⌃⌥R`), Transliterate RU ⇄ Lat (`⌃⌥T`), Convert Clipboard (`⌃⌥C`) — also available anytime in *Menu Bar → Convert More*
  - **Menu bar layout indicator**: Icon `⇄` (default), Text (`EN`/`RU`), or Flag (`🇺🇸`/`🇷🇺`)
  - **In-memory Clipboard History** (last 20 items, skips blacklisted apps)
  - **Native switch/typing sounds** and **floating switch HUD**
- **Per-app exceptions** — disable the app in Terminal, password managers, etc.
- **Runs at login by default** — enabled automatically the first time the app launches from `/Applications`. Toggle it off in Settings if you don't want it.
- **Self-cleaning install** — when launched from a DMG, the app offers to install itself into `/Applications`, ejects the mounted volume, and trashes the downloaded `.dmg` on next launch.
- **Zero third-party frameworks** — pure Rust calling native macOS frameworks directly (AppKit, CoreGraphics, ApplicationServices, Carbon, ServiceManagement). No SwiftUI, no Sparkle, minimal disk & RAM footprint.
- **100% local.** No analytics, nothing phones home (update checks only run when you explicitly click *Check for Updates…*).

## Install (DMG)

Download the latest `.dmg` from
[GitHub Releases](https://github.com/vaskaalexalex/language-switcher/releases/latest).

1. Download `LanguageSwitcher-<version>.dmg` from the latest release.
2. Open the DMG and double-click `LanguageSwitcher.app`. On first launch the app detects it is running from a mounted disk image and offers to install itself into `/Applications`.
3. Because the app is self-signed (not notarized), strip quarantine if Gatekeeper warns:

   ```bash
   xattr -dr com.apple.quarantine /Applications/LanguageSwitcher.app
   ```

4. Grant **Accessibility** permission in **System Settings → Privacy & Security → Accessibility**.

## Stack

- **Rust (edition 2024)**, zero-cost native FFI to AppKit, CoreGraphics, ApplicationServices, Carbon HIToolbox, and ServiceManagement
- `CGEventTap` for the bare Option-tap hotkey
- Batched `AXUIElementCopyMultipleAttributeValues` + `AXUIElement` direct writes
- Fast single-session pasteboard fallback with adaptive AX early-exit confirmation
- Cached `TISInputSource` keyboard layout switching
- `SMAppService` for login-item registration
- macOS 13 (Ventura) or later

## Requirements (to build from source)

- macOS 13+
- Rust toolchain (`rustup` / `cargo`)
- Xcode Command Line Tools (`xcode-select --install`)

## Build & install from source

```bash
./build.sh            # release build  ->  ./build/LanguageSwitcher.app
./build.sh test       # run unit tests (cargo test)
./build.sh run        # build and launch
./build.sh install    # build and install to /Applications
./build.sh debug      # debug build
./build.sh dmg        # build and package ./dist/LanguageSwitcher-<ver>.dmg
```

## Architecture

```
src/
  main.rs / lib.rs    Entry point and crate root
  app/                NSApplication delegate, permission polling, hotkey lifecycle
  hotkey/             CGEventTap state machine for bare Option-tap detection
  macos/              Thin FFI bindings (objc, cf, cg, ax, tis, appkit)
  text/               Compile-time LUT LayoutConverter, KeyboardSynth, fast TextReplacer
  services/           Preferences, FrontmostApp, cached InputSource, async Logger, Diagnostics, Installer, Updater
  ui/                 Native AppKit NSStatusItem menu, Settings window, Onboarding window

Resources/
  Info.plist                        LSUIElement=YES (no dock icon)
  LanguageSwitcher.entitlements     no sandbox (required for AX + event tap)

build.sh                            Builds Rust release binary and assembles .app bundle
scripts/make-dmg.sh                 Packages the .app into a distributable .dmg
```

## Usage

Type something in the wrong layout, then:

- Tap and release **Option** alone (under 400 ms, no other key pressed): converts the last word in place.
- Or select text first, then tap **Option**: converts the selection.

## Reporting a bug (diagnostics)

1. Reproduce the issue.
2. Menu-bar icon → **Diagnostics → Copy Logs for Bug Report** (or Settings… → General → Diagnostics).
3. Paste the clipboard into your report. Logs are written locally to `~/Library/Logs/LanguageSwitcherMac/app.log`.
