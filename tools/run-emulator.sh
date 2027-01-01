set -eu
pkg=dev.rastcraft.base
adb install app/build/outputs/apk/nativeLab/debug/*.apk
adb logcat -c
adb shell wm size 720x400
adb shell am start -n "$pkg/.Probe" --ez vk "$1"
for i in $(seq 1 75); do
  sleep 2
  adb shell run-as "$pkg" sh -c "'cat files/*.log'" > /tmp/engine.log 2>&1 || true
  adb logcat -d -s godot BASE_GPU >>/tmp/engine.log
  if adb logcat -d -b crash | grep -q "Process: $pkg"; then adb logcat -d -b crash; exit 1; fi
  if [ "$(grep -c "Vulkan queue" /tmp/engine.log || true)" -ge 6 ]; then break; fi
  if grep -Eq "BaseRust=false|Android self-test assertion failed|SCRIPT ERROR|Unable to setup|cannot open shared object|ERROR:.*GDExtension" /tmp/engine.log; then break; fi
  if grep -q 'LAB PASS 16 chunks' /tmp/engine.log && grep -q 'Rust + WASM samples: 35594' /tmp/engine.log && grep -q 'BaseRust=true VoxelBuffer=true' /tmp/engine.log && grep -q 'frame_ms=' /tmp/engine.log; then
    if grep -q "Vulkan queue" /tmp/engine.log; then echo "Vulkan presentation error"; exit 1; fi
    grep -E 'Rust . WASM|\[BASE\]|LAB PASS|SCRIPT ERROR|ERROR:' /tmp/engine.log | tail -50
    if [ "$2" = swiftshader ]; then
      grep "BASE_GPU.*fallback=true" /tmp/engine.log
      grep -q "renderer=mobile" /tmp/engine.log
    elif [ "$1" = true ]; then
      grep -q "renderer=mobile" /tmp/engine.log
    else
      grep -q "renderer=gl_compatibility" /tmp/engine.log
    fi
    adb exec-out run-as "$pkg" cat files/probe.png > /tmp/scene.png
    python3 tools/frame.py /tmp/scene.png
    adb logcat -d -s BASE_SYNC | grep "SAF PASS"
    if [ "$1" = true ]; then
      adb logcat -d -s BASE_FIELDS > /tmp/fields.log
      grep "DESCRIPTION PASS" /tmp/fields.log
      for lang in QuickJS Rhai Python; do grep "SAMPLE PASS $lang" /tmp/fields.log; done
    fi
    for retry in $(seq 1 15); do
      if ! adb shell pidof "$pkg:game" >/dev/null; then break; fi
      sleep 1
    done
    adb logcat -c
    adb shell am start -n "$pkg/.Probe" --ez vk "$1" --ez again true
    for retry in $(seq 1 40); do
      sleep 1
      adb logcat -d -s godot >/tmp/relaunch.log
      if grep -q 'BASE_CAPS' /tmp/relaunch.log; then
        grep "MEDIA PASS" /tmp/relaunch.log
        grep "GLB PASS" /tmp/relaunch.log
        grep "MESH PASS" /tmp/relaunch.log
        grep "SESSION PASS Godot" /tmp/relaunch.log
        grep "SAMPLE PASS Godot" /tmp/relaunch.log
        grep 'RELAUNCH PASS' /tmp/relaunch.log
        grep 'BASE_CAPS' /tmp/relaunch.log | grep '"rust_wasm":"pass"' | grep '"voxel":true'
        exit 0
      fi
    done
    cat /tmp/relaunch.log
    exit 1
  fi
done
adb exec-out run-as "$pkg" cat files/probe.png > /tmp/scene.png || true
cat /tmp/engine.log | tail -160
adb logcat -d | grep -Ei 'BASE_GPU|Godot|FATAL|AndroidRuntime|base_bridge|voxel|dev.rastcraft|linker' | tail -200
exit 1
