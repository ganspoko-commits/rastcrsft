import base
v = base.sample("field.wasm", [1.0, 0.0, -1.0], 2.0)
if len(v) != 3 or any(abs(x - y) > 0.00001 for x, y in zip(v, [1.84, -0.16, -2.16])):
    raise ValueError(v)
print("SAMPLE PASS Python", v)
