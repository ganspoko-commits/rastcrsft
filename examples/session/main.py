import base
first = base.sample_session("counter.wasm", [0.0, 0.0], 1.0)
second = base.sample_session("", [0.0], 1.0)
base.sample_reset()
if first != [1, 2] or second != [3]:
    raise ValueError((first, second))
print("SESSION PASS Python", first, second)
