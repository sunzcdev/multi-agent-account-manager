#!/usr/bin/env bash
# Idempotent Codespaces setup: JDK17 + Rust Android target + Android SDK/NDK + npm deps.
# No signing keys/secrets are used; unsigned builds only.
set -euo pipefail
START=$(date +%s)
export JAVA_HOME="$HOME/.local/jdk17"
export ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export NDK_HOME="$ANDROID_HOME/ndk/27.2.12479018"
export PATH="$JAVA_HOME/bin:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$HOME/.cargo/bin:$PATH"

echo "=== [1/5] JDK 17 (Temurin) ==="
if [ -x "$JAVA_HOME/bin/java" ] && "$JAVA_HOME/bin/java" -version 2>&1 | grep -q 'version "17'; then
  echo "JDK17 already installed, skipping"
else
  mkdir -p "$HOME/.local" /tmp/jdk17
  curl -fsSL -o /tmp/jdk17.tar.gz "https://api.adoptium.net/v3/binary/latest/17/ga/linux/x64/jdk/hotspot/normal/eclipse"
  tar -xzf /tmp/jdk17.tar.gz -C /tmp/jdk17 --strip-components=1
  rm -rf "$JAVA_HOME" && mv /tmp/jdk17 "$JAVA_HOME"
fi
"$JAVA_HOME/bin/java" -version


echo "=== [2/5] Rust + aarch64-linux-android target ==="
if ! command -v rustup >/dev/null 2>&1; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
  export PATH="$HOME/.cargo/bin:$PATH"
fi
rustup target add aarch64-linux-android
cargo --version; rustc --version

echo "=== [3/5] Android cmdline-tools + SDK packages ==="
SDKMANAGER="$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager"
if [ ! -x "$SDKMANAGER" ]; then
  mkdir -p "$ANDROID_HOME/cmdline-tools" /tmp/cmdtools
  curl -fsSL -o /tmp/cmdtools.zip "https://dl.google.com/android/repository/commandlinetools-linux-11076708_latest.zip"
  unzip -q -o /tmp/cmdtools.zip -d /tmp/cmdtools
  rm -rf "$ANDROID_HOME/cmdline-tools/latest"
  mv /tmp/cmdtools/cmdline-tools "$ANDROID_HOME/cmdline-tools/latest"
fi
yes | "$SDKMANAGER" --licenses >/dev/null || true
"$SDKMANAGER" "platform-tools" "platforms;android-35" "build-tools;35.0.0" "ndk;27.2.12479018"

echo "=== [4/5] Cargo Android linker config + shell env ==="
NDK_BIN="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
mkdir -p "$HOME/.cargo"
if ! grep -qs "aarch64-linux-android" "$HOME/.cargo/config.toml"; then
  cat >> "$HOME/.cargo/config.toml" <<EOF
[target.aarch64-linux-android]
linker = "$NDK_BIN/aarch64-linux-android24-clang"
ar = "$NDK_BIN/llvm-ar"
EOF
fi
if ! grep -qs "maam-codespaces-env" "$HOME/.bashrc"; then
  cat >> "$HOME/.bashrc" <<'EOF'
# maam-codespaces-env
export JAVA_HOME="$HOME/.local/jdk17"
export ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export NDK_HOME="$ANDROID_HOME/ndk/27.2.12479018"
export PATH="$JAVA_HOME/bin:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$HOME/.cargo/bin:$PATH"
EOF
fi
export CC_aarch64_linux_android="$NDK_BIN/aarch64-linux-android24-clang"
export CXX_aarch64_linux_android="$NDK_BIN/aarch64-linux-android24-clang++"
export AR_aarch64_linux_android="$NDK_BIN/llvm-ar"

echo "=== [5/5] Node dependencies (npm) ==="
node --version; npm --version
npm install --ignore-scripts

echo "=== setup.sh done in $(( $(date +%s) - START ))s ==="
# Universal image defaults JAVA_HOME to sdkman JDK25 via /etc/profile.d;
# register Temurin17 in sdkman and make it default so plain `java` is 17.
if [ -d /usr/local/sdkman ]; then
  export SDKMAN_DIR=/usr/local/sdkman
  set +u; source "$SDKMAN_DIR/bin/sdkman-init.sh"
  if [ ! -e "$SDKMAN_DIR/candidates/java/17-tem-local" ]; then
    sdk install java 17-tem-local "$HOME/.local/jdk17"
  fi
  sdk default java 17-tem-local
  set -u
fi










