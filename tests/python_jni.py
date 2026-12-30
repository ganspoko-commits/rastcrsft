"""Run after cargo test on Linux with a JDK and Python 3.12."""
import json
import subprocess
import sys
import tempfile

sys.path.insert(0, "app/src/main/python")
import base_runner


with tempfile.TemporaryDirectory() as root:
    subprocess.run(["javac", "-d", root, "tests/MainActivity.java"], check=True)
    with subprocess.Popen(
        ["java", "-Djava.library.path=target/debug/deps", "-cp", root,
         "dev.rastcraft.base.MainActivity"],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
    ) as jvm:
        def call(cmd, data="", field="ok"):
            jvm.stdin.write(json.dumps([root, "example", cmd, "main.py", data]) + "\n")
            jvm.stdin.flush()
            result = json.loads(jvm.stdout.readline())
            assert field in result, result
            return result[field]

        class Bridge:
            def invokeNative(self, data):
                return call("python.api", data)

            def cancelled(self):
                return False

            def readLine(self, prompt):
                return "3"

        def run():
            response = json.loads(base_runner.execute(call("run", field="python"), Bridge()))
            assert "ok" in response, response
            call("python.end", "commit")
            return response["ok"]

        call("py")
        assert run() == "Кругов 60\n"
        call("save", """
import base
base.gravity(0, -10)
ball = base.circle(0, 1, int(input()), 0, 0.1, 0xffffff)
base.physics(ball, True)
base.step(0.5)
x, y = base.position(ball)
assert abs(x - 1.5) < 0.01 and y < 0
assert "python" in base.read_text("base.json")
print("OK")
""")
        assert run() == "OK\n"
        call("python.api", '["step",[1]]', "error")
        print("Python / JNI / ECS / Rapier OK")
