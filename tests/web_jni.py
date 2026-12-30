"""Desktop test of project creation and typed JNI routing before Android WebView."""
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
        def call(cmd, path="index.html"):
            jvm.stdin.write(json.dumps([root, "site", cmd, path, ""]) + "\n")
            jvm.stdin.flush()
            return json.loads(jvm.stdout.readline())

        assert "<canvas" in call("web")["ok"]
        assert call("run") == call("current") == {"web": "index.html"}
        assert "error" in call("current", "../index.html")
        site = Path(root) / "site"
        for name in ("main.js", "style.css", "index.html"):
            assert (site / name).read_bytes() == (Path("examples/web") / name).read_bytes()
        config = site / "base.json"
        for runtime in ("browser", "html", "web"):
            config.write_text(json.dumps(dict(entry="index.html", runtime=runtime)))
            assert call("run") == {"web": "index.html"}
        config.write_text(json.dumps(dict(entry="main.js", runtime="web")))
        assert "error" in call("run")
        print("Web project / HTML entry / JNI routing OK")
