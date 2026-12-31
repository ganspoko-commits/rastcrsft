set -eu
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android28-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --manifest-path patch_android/Cargo.toml --locked --target aarch64-linux-android --release
install -Dm644 patch_android/target/aarch64-linux-android/release/libbase_patch.so app/src/main/jniLibs/arm64-v8a/libbase_patch.so
