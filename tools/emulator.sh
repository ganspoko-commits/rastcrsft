# Only in an isolated CI checkout. No emulator fixture is included in distributed APKs.
set -eu
test "${GITHUB_ACTIONS:-}" = true
rustup target add x86_64-linux-android wasm32-unknown-unknown
bash tools/build-field.sh examples/rust_field
if [ "${CHECK_FIELDS:-false}" = true ]; then
    sed -e "s/arm64-v8a/x86_64/g;s/aarch64/x86_64/g;s/AARCH64/X86_64/g;s/--release//g;s@/release/@/debug/@g" native.sh > "$RUNNER_TEMP/native-test.sh"
    export CARGO_PROFILE_DEV_DEBUG=0
    bash "$RUNNER_TEMP/native-test.sh"
    sed -e "s/arm64-v8a/x86_64/g;s/aarch64/x86_64/g;s/AARCH64/X86_64/g;s/--release//g;s@/release/@/debug/@g" patch.sh > "$RUNNER_TEMP/patch-test.sh"
    bash "$RUNNER_TEMP/patch-test.sh"
fi
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/x86_64-linux-android28-clang"
cargo build --release --locked --manifest-path bridge/Cargo.toml --target x86_64-linux-android
dir=app/src/nativeLab/jniLibs/x86_64
mkdir -p "$dir"
cp bridge/target/x86_64-linux-android/release/libbase_bridge.so "$dir/"
curl -fL --retry 3 https://github.com/Zylann/godot_voxel/releases/download/v1.7x/GodotVoxelExtension.zip -o "$RUNNER_TEMP/voxel.zip"
echo "600737572a5e25541ba6f503e842a3717ba19afafa5474510a6ceff995a1d2d8  $RUNNER_TEMP/voxel.zip" | sha256sum -c -
unzip -p "$RUNNER_TEMP/voxel.zip" addons/zylann.voxel/bin/libvoxel.android.template_release.x86_64.so >"$dir/libvoxel.so"
sed -i "s/abiFilters 'arm64-v8a'/abiFilters 'x86_64'/;s@'\*\*/x86_64/\*\*'@'**/arm64-v8a/**'@;/preBuild.dependsOn verifyCore/d" app/build.gradle
mkdir -p app/src/debug/assets
cp -r examples/sample app/src/debug/assets/sample
cp examples/rust_field/field.wasm app/src/debug/assets/sample/
base64 -d examples/session/counter.b64 >app/src/debug/assets/sample/counter.wasm
for ext in js rhai py; do
    echo >> "app/src/debug/assets/sample/main.$ext"
    cat "examples/session/main.$ext" >> "app/src/debug/assets/sample/main.$ext"
done
cp -r examples/forge app/src/debug/assets/probe
cp app/src/debug/assets/sample/counter.wasm app/src/debug/assets/probe/
cp examples/capabilities/check.gd app/src/debug/assets/probe/check.gd
python3 tools/media_probe.py
python3 tools/glb_probe.py app/src/debug/assets/probe
cp examples/rust_field/field.wasm app/src/debug/assets/probe/
sed -i "s/automated = args.has.*/automated = true/" app/src/debug/assets/probe/main.gd
sed -i '/for i in 12:await get_tree().physics_frame/a\    for frame in 6:await RenderingServer.frame_post_draw\n    get_viewport().get_texture().get_image().save_png("user://probe.png")' app/src/debug/assets/probe/main.gd
sed -i -E 's/^    assert\((.*)\)$/    if not (\1): push_error("Android self-test assertion failed"); return/' app/src/debug/assets/probe/main.gd
cp tools/relaunch.gd app/src/debug/assets/
cp tools/FieldProbe.kt app/src/nativeLab/java/dev/rastcraft/base/
cp tools/SyncProbe.kt app/src/nativeLab/java/dev/rastcraft/base/
sed -i '/<application>/a\  <provider android:name=".ProbeDocuments" android:authorities="dev.rastcraft.base.probe" android:exported="true" android:grantUriPermissions="true" android:permission="android.permission.MANAGE_DOCUMENTS"><intent-filter><action android:name="android.content.action.DOCUMENTS_PROVIDER"/></intent-filter></provider>' app/src/nativeLab/AndroidManifest.xml
cp tools/Probe.kt app/src/nativeLab/java/dev/rastcraft/base/
sed -i '/<application>/a\  <activity android:name=".Probe" android:exported="true"/>' app/src/nativeLab/AndroidManifest.xml
gradle :app:assembleNativeLabDebug
if [ "${CHECK_FIELDS:-false}" = true ]; then
    unzip -Z1 app/build/outputs/apk/nativeLab/debug/*.apk > "$RUNNER_TEMP/entries"
    for lib in base_core base_patch base_bridge; do
        grep -Fx "lib/x86_64/lib$lib.so" "$RUNNER_TEMP/entries"
    done
fi
