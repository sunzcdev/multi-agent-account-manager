#!/usr/bin/env bash
# Codespaces setup: JDK17 + Rust aarch64 + Android SDK37/NDK28 + Go + npm. Unsigned only, no secrets.
set -euo pipefail
START=$(date +%s); step(){ echo "=== $1 $(date -Is) elapsed=$(( $(date +%s)-START ))s ==="; }
export JAVA_HOME="$HOME/.local/jdk17" ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_SDK_ROOT="$ANDROID_HOME" NDK_HOME="$ANDROID_HOME/ndk/current" ANDROID_NDK_HOME="$ANDROID_HOME/ndk/current"
export PATH="$JAVA_HOME/bin:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin:$HOME/.cargo/bin:$HOME/.local/go/bin:$PATH"
step "[1/6] JDK17"
if [ ! -x "$JAVA_HOME/bin/java" ]; then mkdir -p "$HOME/.local" /tmp/jdk17; curl -fsSL -o /tmp/jdk17.tgz "https://api.adoptium.net/v3/binary/latest/17/ga/linux/x64/jdk/hotspot/normal/eclipse"; tar -xzf /tmp/jdk17.tgz -C /tmp/jdk17 --strip-components=1; rm -rf "$JAVA_HOME"; mv /tmp/jdk17 "$JAVA_HOME"; fi
"$JAVA_HOME/bin/java" -version
step "[2/6] Rust aarch64"
command -v rustup >/dev/null || { curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable; export PATH="$HOME/.cargo/bin:$PATH"; }
rustup target add aarch64-linux-android; cargo --version; rustc --version
step "[3/6] Android SDK (prefer 37.2/37, bt37, ndk28.2; fallback closest)"
SDKMANAGER="$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager"
if [ ! -x "$SDKMANAGER" ]; then mkdir -p "$ANDROID_HOME/cmdline-tools" /tmp/cmdtools; curl -fsSL -o /tmp/cmdtools.zip "https://dl.google.com/android/repository/commandlinetools-linux-11076708_latest.zip"; unzip -q -o /tmp/cmdtools.zip -d /tmp/cmdtools; rm -rf "$ANDROID_HOME/cmdline-tools/latest"; mv /tmp/cmdtools/cmdline-tools "$ANDROID_HOME/cmdline-tools/latest"; fi
yes | "$SDKMANAGER" --licenses >/dev/null || true
"$SDKMANAGER" --list 2>/dev/null | grep -E 'platforms;android-(3[5-9]|4[0-9])|build-tools;(3[5-9]|4[0-9])|ndk;(27|28|29)' | tail -40 || true
try_pkg(){ echo "try $1"; ( set +o pipefail; yes | "$SDKMANAGER" "$1" ) >/tmp/sdkmanager-last.log 2>&1 && { echo "OK $1"; return 0; } || { echo "FAIL $1"; tail -5 /tmp/sdkmanager-last.log; return 1; }; }
try_pkg "platform-tools" || true
PLATFORM=""; for v in 37.2 37.1 37.0 37 36 35; do if try_pkg "platforms;android-$v"; then PLATFORM=$v; break; fi; done
BT=""; for v in 37.0.0 36.1.0 36.0.0 35.0.0; do if try_pkg "build-tools;$v"; then BT=$v; break; fi; done
NDK=""; for v in 28.2.13676358 28.1.13356709 28.0.13004108 27.2.12479018; do if try_pkg "ndk;$v"; then NDK=$v; break; fi; done
echo "INSTALLED platform=$PLATFORM build-tools=$BT ndk=$NDK"
[ -n "$PLATFORM" ] && [ -n "$NDK" ] || { echo "ERROR no platform/ndk"; exit 1; }
ln -sfn "$ANDROID_HOME/ndk/$NDK" "$ANDROID_HOME/ndk/current"
ls "$ANDROID_HOME/platforms" "$ANDROID_HOME/build-tools" "$ANDROID_HOME/ndk"
step "[4/6] cargo linker + env"
NDK_BIN="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"; mkdir -p "$HOME/.cargo"
printf '[target.aarch64-linux-android]\nlinker = "%s/aarch64-linux-android26-clang"\nar = "%s/llvm-ar"\n' "$NDK_BIN" "$NDK_BIN" > "$HOME/.cargo/config.toml"
cat "$HOME/.cargo/config.toml"
if ! grep -qs maam-env-v2 "$HOME/.bashrc"; then cat >> "$HOME/.bashrc" <<'EOS'
# maam-env-v2
export JAVA_HOME="$HOME/.local/jdk17" ANDROID_HOME="$HOME/Android/Sdk" ANDROID_SDK_ROOT="$HOME/Android/Sdk"
export NDK_HOME="$HOME/Android/Sdk/ndk/current" ANDROID_NDK_HOME="$HOME/Android/Sdk/ndk/current"
export PATH="$JAVA_HOME/bin:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin:$HOME/.cargo/bin:$HOME/.local/go/bin:$PATH"
export CC_aarch64_linux_android="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang" CXX_aarch64_linux_android="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang++" AR_aarch64_linux_android="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-ar"
EOS
fi
step "[5/6] Go (sing-box/native helpers if needed)"
if ! command -v go >/dev/null; then GV=$(curl -fsSL 'https://go.dev/VERSION?m=text' | head -1); echo "go version $GV"; curl -fsSL -o /tmp/go.tgz "https://go.dev/dl/${GV}.linux-amd64.tar.gz"; mkdir -p "$HOME/.local"; rm -rf "$HOME/.local/go"; tar -xzf /tmp/go.tgz -C "$HOME/.local"; fi
go version || true
step "[6/6] npm ci"
node --version; npm --version; time npm ci --no-audit --no-fund
npx tauri --version || true
echo "SETUP_DONE total=$(( $(date +%s)-START ))s platform=$PLATFORM build-tools=$BT ndk=$NDK"
