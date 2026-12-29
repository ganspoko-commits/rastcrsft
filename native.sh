set -eu
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android28-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --locked --target aarch64-linux-android --release
install -Dm644 target/aarch64-linux-android/release/libbase_core.so app/src/main/jniLibs/arm64-v8a/libbase_core.so
