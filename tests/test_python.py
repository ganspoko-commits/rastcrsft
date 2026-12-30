import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, "app/src/main/python")
import base_runner


class Bridge:
    def __init__(self):
        self.commands = []

    def invokeNative(self, data):
        self.commands.append(json.loads(data))
        return str(len(self.commands))

    def cancelled(self):
        return True

    def readLine(self, prompt):
        assert prompt == "n?"
        return "7"


class Runner(unittest.TestCase):
    def script(self, source, args=None):
        config = dict(entry="main.py", source=source, args=args)
        self.bridge = Bridge()
        return json.loads(base_runner.execute(json.dumps(config), self.bridge))

    def test_example(self):
        source = Path("examples/python/main.py").read_text()
        self.bridge = Bridge()
        self.bridge.cancelled = lambda: False
        config = dict(entry="main.py", source=source, args=[60])
        result = json.loads(base_runner.execute(json.dumps(config), self.bridge))
        self.assertEqual(result["ok"], "Кругов 60\n")
        self.assertEqual(len(self.bridge.commands), 60)
        self.assertEqual(self.bridge.commands[0][0], "circle")

    def test_input(self):
        self.assertEqual(self.script("print(int(input('n?')) * 6)")["ok"], "n?42\n")

    def test_stop_and_recovery(self):
        self.assertIn("KeyboardInterrupt", self.script("while True: pass")["error"])
        self.assertEqual(self.script("print(42)")["ok"], "42\n")

    def test_errors(self):
        old = sys.stdin, sys.stdout, sys.stderr, sys.argv, sys.gettrace()
        result = self.script("print('before')\nraise ValueError('bad')")
        self.assertIn('main.py", line 2', result["error"])
        self.assertIn("before", result["error"])
        self.assertEqual(old, (sys.stdin, sys.stdout, sys.stderr, sys.argv, sys.gettrace()))
        self.assertNotIn("base", sys.modules)


if __name__ == "__main__":
    unittest.main()
