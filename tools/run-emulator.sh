set -eu
pkg=dev.rastcraft.base
adb install app/build/outputs/apk/nativeLab/debug/*.apk
adb logcat -c
adb shell am start -n "$pkg/.Probe"
for i in $(seq 1 45); do
  sleep 2
  adb shell run-as "$pkg" sh -c "'cat files/*.log'" > /tmp/engine.log 2>&1 || true
  adb logcat -d -s godot >>/tmp/engine.log
  if grep -Eq "BaseRust=false|SCRIPT ERROR|Unable to setup|cannot open shared object|ERROR:.*GDExtension" /tmp/engine.log; then break; fi
  if grep -q 'Rust + WASM samples: 35594' /tmp/engine.log && grep -q 'BaseRust=true VoxelBuffer=true' /tmp/engine.log && grep -q 'frame_ms=' /tmp/engine.log; then
    tail -25 /tmp/engine.log
    exit 0
  fi
done
cat /tmp/engine.log | tail -160
adb logcat -d | grep -Ei 'Godot|FATAL|AndroidRuntime|base_bridge|voxel|dev.rastcraft|linker' | tail -200
exit 1
