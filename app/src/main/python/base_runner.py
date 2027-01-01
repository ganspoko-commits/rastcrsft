"""Trusted synchronous CPython scripts. The Android worker owns the native scene."""
import contextlib
import io
import json
import sys
import types
import traceback


class Output(io.StringIO):
    def write(self, text):
        if self.tell() + len(text) > 1024 * 1024:
            raise OverflowError("Вывод Python превысил 1 МиБ")
        return super().write(text)


class Input(io.TextIOBase):
    def __init__(self, bridge, output):
        self.bridge, self.output = bridge, output
        self.pending = ""

    def readable(self):
        return True

    def readline(self, size=-1):
        if size == 0:
            return ""
        if not self.pending:
            line = self.bridge.readLine(self.output.getvalue()[-2048:])
            if line is None:
                return ""
            self.pending = line + "\n"
        n = len(self.pending) if size < 0 else size
        text, self.pending = self.pending[:n], self.pending[n:]
        return text


def execute(payload, bridge, packages=None):
    config = json.loads(payload)
    name = config["entry"]
    base = types.ModuleType("base")
    base.args = config["args"] or []
    output = Output()

    def method(op):
        def invoke(*args):
            data = json.dumps([op, args], allow_nan=False, ensure_ascii=False)
            return json.loads(bridge.invokeNative(data))
        return invoke

    for op in ("circle", "position", "step", "gravity", "physics", "read_text"):
        setattr(base, op, method(op))

    def sample(path, values, gain=1.0):
        # Chaquopy converts a numeric sequence to Java float[] without JSON.
        return list(bridge.sampleField(path, values, gain, False))

    base.sample = sample
    base.sample_session = lambda path, values, gain=1.0: list(bridge.sampleField(path, values, gain, True))
    base.sample_reset = method("sample_reset")

    ticks = 0

    def trace(frame, event, arg):
        nonlocal ticks
        ticks += 1
        if ticks % 1024 == 0 and bridge.cancelled():
            raise KeyboardInterrupt("Остановлено")
        return trace

    old_path = sys.path[:]
    if packages:
        sys.path.insert(0, packages)
    previous = sys.gettrace(), sys.stdin, sys.argv, sys.modules.get("base")
    try:
        sys.modules["base"] = base
        sys.argv = [name, *map(str, base.args)]
        sys.stdin = Input(bridge, output)
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
            code = compile(config["source"], name, "exec")
            sys.settrace(trace)
            exec(code, {"__name__": "__main__", "__file__": name, "base": base})
    except BaseException as exc:
        sys.settrace(None)
        return json.dumps({"error": output.getvalue() + traceback.format_exc()})
    finally:
        sys.settrace(previous[0])
        sys.path[:] = old_path
        if packages:
            for key, module in list(sys.modules.items()):
                if str(getattr(module, "__file__", "")).startswith(packages + "/"):
                    sys.modules.pop(key, None)
        sys.stdin, sys.argv = previous[1:3]
        if previous[3] is None:
            sys.modules.pop("base", None)
        else:
            sys.modules["base"] = previous[3]
    return json.dumps({"ok": output.getvalue()})
