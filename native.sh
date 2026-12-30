set -eu
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android28-clang"
export CC_aarch64_linux_android="$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
export AR_aarch64_linux_android="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-ar"
# Use only the NDK headers, even when the runner has several Clang versions.
toolchain="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64"
export CLANG_PATH="$toolchain/bin/clang"
headers="$toolchain/sysroot/usr/include"
builtin="$("$CLANG_PATH" -print-resource-dir)/include"
export BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="-nostdinc -isystem $builtin -isystem $headers/aarch64-linux-android -isystem $headers -D__ANDROID_API__=28"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --locked --target aarch64-linux-android --release
install -Dm644 target/aarch64-linux-android/release/libbase_core.so app/src/main/jniLibs/arm64-v8a/libbase_core.so
