#!/bin/sh
# The Android app that hosts servers: sh scripts/build-phone.sh <arm64-v8a|x86_64> [debug]
# Needs ANDROID_HOME, NDK_HOME and JAVA_HOME (Java 21).
set -eu
cd "$(dirname "$0")/.."
abi=$1
mode=${2:-release}
case $abi in
  arm64-v8a) rust=aarch64 ;;
  x86_64) rust=x86_64 ;;
  *) echo "Only arm64-v8a and x86_64" >&2; exit 64 ;;
esac
tools=$(ls -d "$NDK_HOME"/toolchains/llvm/prebuilt/*/ | head -1)
target=$rust-linux-android
upper=$(echo "$rust" | tr a-z A-Z)
export "CC_${rust}_linux_android=$tools/bin/${target}28-clang"
export "AR_${rust}_linux_android=$tools/bin/llvm-ar"
export "CARGO_TARGET_${upper}_LINUX_ANDROID_LINKER=$tools/bin/${target}28-clang"
flag=--release
[ "$mode" = debug ] && flag=
npm --prefix apps/desktop-frontend run build
# The program that keeps the servers on and loads Java. Android only runs what
# is called like a library.
cargo build -p fogat-phone --bin fogat-runner --target "$target" $flag
libs=apps/phone/gen/android/app/src/main/jniLibs/$abi
rm -rf apps/phone/gen/android/app/src/main/jniLibs
mkdir -p "$libs"
cp "${CARGO_TARGET_DIR:-target}/$target/$mode/fogat-runner" "$libs/libfogatrunner.so"
cp "$tools/sysroot/usr/lib/$target/libc++_shared.so" "$libs/"
[ "$mode" = debug ] || "$tools/bin/llvm-strip" "$libs"/*.so
cd apps/phone
../../node_modules/.bin/tauri android build --apk --target "$rust" $([ "$mode" = debug ] && echo --debug) --ci
