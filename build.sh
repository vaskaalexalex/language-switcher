#!/usr/bin/env bash
set -euo pipefail

CONFIG="${1:-release}"
ACTION=""
case "$CONFIG" in
  run|install|dmg|test)
    ACTION="$CONFIG"
    CONFIG="release"
    ;;
  debug|release)
    ;;
  *)
    echo "Unknown argument: $CONFIG" >&2
    exit 1
    ;;
esac

if ! command -v cargo >/dev/null 2>&1; then
  for candidate in "$HOME/.cargo/bin" "$HOME/.rustup/toolchains/"*/bin; do
    if [ -x "$candidate/cargo" ]; then
      export PATH="$candidate:$PATH"
      break
    fi
  done
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo not found. Install Rust via https://rustup.rs" >&2
  exit 1
fi

ROOT="$(cd "$(dirname "$0")" && pwd)"
BUILD_DIR="$ROOT/build"
APP_NAME="LanguageSwitcher"
APP_DIR="$BUILD_DIR/$APP_NAME.app"
CONTENTS="$APP_DIR/Contents"
MACOS_DIR="$CONTENTS/MacOS"
RES_DIR="$CONTENTS/Resources"
LOCAL_DEV_IDENTITY="LanguageSwitcher Local Dev"

if [ "$ACTION" = "test" ]; then
  echo "==> cargo test"
  (cd "$ROOT" && cargo test)
  exit 0
fi

ICON_ICNS="$ROOT/Resources/AppIcon.icns"
if [ ! -f "$ICON_ICNS" ]; then
  echo "error: $ICON_ICNS not found" >&2
  exit 1
fi

if [ "$CONFIG" = "release" ]; then
  echo "==> cargo build --release"
  (cd "$ROOT" && cargo build --release --bin "$APP_NAME")
  BIN_PATH="$ROOT/target/release/$APP_NAME"
else
  echo "==> cargo build (debug)"
  (cd "$ROOT" && cargo build --bin "$APP_NAME")
  BIN_PATH="$ROOT/target/debug/$APP_NAME"
fi

echo "==> packaging $APP_DIR"
rm -rf "$APP_DIR"
mkdir -p "$MACOS_DIR" "$RES_DIR"

cp "$BIN_PATH" "$MACOS_DIR/$APP_NAME"
if [ "$CONFIG" = "release" ]; then
  strip "$MACOS_DIR/$APP_NAME"
fi
cp "$ROOT/Resources/Info.plist" "$CONTENTS/Info.plist"
cp "$ICON_ICNS" "$RES_DIR/AppIcon.icns"

printf 'APPL????' > "$CONTENTS/PkgInfo"

SIGN_IDENTITY="${SIGN_IDENTITY:-$LOCAL_DEV_IDENTITY}"
IS_DEVELOPER_ID=false
if [[ "$SIGN_IDENTITY" == Developer\ ID* ]]; then
  IS_DEVELOPER_ID=true
fi

if [ "$IS_DEVELOPER_ID" = true ]; then
  if ! security find-identity -v -p codesigning 2>/dev/null | grep -Fq "$SIGN_IDENTITY"; then
    echo "error: Developer ID identity '$SIGN_IDENTITY' not found in keychain." >&2
    exit 1
  fi
  ENTITLEMENTS="$ROOT/Resources/LanguageSwitcher.entitlements"
  TIMESTAMP_FLAG="--timestamp"
  export SIGN_MODE="developer-id"
else
  if ! security find-identity -p codesigning 2>/dev/null | grep -Fq "$SIGN_IDENTITY"; then
    echo "==> '$SIGN_IDENTITY' not found; running scripts/setup-signing.sh"
    "$ROOT/scripts/setup-signing.sh"
  fi
  ENTITLEMENTS="$ROOT/Resources/LanguageSwitcher.local-dev.entitlements"
  TIMESTAMP_FLAG="--timestamp=none"
  export SIGN_MODE="local-dev"
fi

echo "==> codesigning with '$SIGN_IDENTITY' (mode: $SIGN_MODE)"
codesign --force --deep --sign "$SIGN_IDENTITY" \
  --entitlements "$ENTITLEMENTS" \
  --options runtime \
  $TIMESTAMP_FLAG \
  "$APP_DIR"

echo "==> built: $APP_DIR"

case "$ACTION" in
  run)
    echo "==> launching"
    open "$APP_DIR"
    ;;
  install)
    echo "==> installing to /Applications"
    pkill -x "$APP_NAME" 2>/dev/null || true
    sleep 0.3
    rm -rf "/Applications/$APP_NAME.app"
    cp -R "$APP_DIR" "/Applications/"
    echo "Installed: /Applications/$APP_NAME.app"
    ;;
  dmg)
    "$ROOT/scripts/make-dmg.sh"
    ;;
esac
