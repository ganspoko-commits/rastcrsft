"""Simulate an editor, a competing writer and recovery using the desktop JNI harness."""
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

with tempfile.TemporaryDirectory() as root:
    subprocess.run(["javac", "-d", root, "tests/MainActivity.java"], check=True)
    with subprocess.Popen(
        ["java", "-Djava.library.path=target/debug/deps", "-cp", root,
         "dev.rastcraft.base.MainActivity"],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
    ) as jvm:
        def call(cmd, path="main.js", data="", expected="ok"):
            jvm.stdin.write(json.dumps([root, "demo", cmd, path, data]) + "\n")
            jvm.stdin.flush()
            result = json.loads(jvm.stdout.readline())
            assert expected in result, result
            return result[expected]

        def update(old, text, expected="ok"):
            payload = hashlib.sha256(old.encode()).hexdigest() + "\n" + text
            call("editor.save", data=payload, expected=expected)

        original = call("js")
        first = "print('🌙')\r\n"
        update(original, first)
        assert call("open") == first
        update(first, "second")
        target = Path(root) / "demo" / "main.js"
        target.write_text("external")
        update("second", "draft", "error")
        assert call("open") == "external"
        call("editor.copy", "src/копия.js", "draft")
        call("editor.copy", "src/копия.js", "other", "error")
        assert call("open", "src/копия.js") == "draft"
        assert call("open") == "external"
        print("JNI saves / conflict / copy OK")
