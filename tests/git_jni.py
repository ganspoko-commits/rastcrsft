"""Check Git interoperability on Linux after cargo test --locked."""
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
        def call(cmd, data=""):
            jvm.stdin.write(json.dumps([root, "demo", cmd, "main.py", data]) + "\n")
            jvm.stdin.flush()
            result = json.loads(jvm.stdout.readline())
            assert "ok" in result, result
            return result["ok"]

        def terminal(line):
            return call("terminal", "git " + line)

        call("py")
        project = Path(root) / "demo"
        (project / ".history").write_text("private")
        terminal("init")
        terminal("add .")
        terminal("commit Первая версия")
        terminal("branch test")
        terminal("switch test")
        call("save", "print(42)\n")
        assert "+print(42)" in terminal("diff")
        terminal("add main.py")
        terminal("commit Тест")
        terminal("switch main")
        assert "import math" in call("open")
        terminal("merge test")
        assert call("open") == "print(42)\n"
        terminal("clone copy")
        for folder in ("demo", "copy"):
            def git(*args):
                return subprocess.check_output(["git", "-C", str(Path(root) / folder), *args], text=True)
            git("fsck", "--full")
            assert git("show", "HEAD:main.py") == "print(42)\n"
            assert git("log", "--format=%s").splitlines() == ["Тест", "Первая версия"]
            assert ".history" not in git("ls-files")
        print("JNI / libgit2 / Git CLI OK")
