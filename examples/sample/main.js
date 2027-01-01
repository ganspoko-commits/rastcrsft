const v = base.sample("field.wasm", [1, 0, -1], 2);
if (v.length !== 3 || v.some((x,i) => Math.abs(x - [1.84,-0.16,-2.16][i]) > 0.00001))
    throw new Error(String(v));
print("SAMPLE PASS QuickJS", v);
