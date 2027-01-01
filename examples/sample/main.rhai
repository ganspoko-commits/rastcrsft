let v = sample("field.wasm", [1, 0.0, -1], 2.0);
if v.len() != 3 || abs(v[0]-1.84) > 0.00001 || abs(v[1]+0.16) > 0.00001 || abs(v[2]+2.16) > 0.00001 {
    throw "sample mismatch";
}
print("SAMPLE PASS Rhai");
print(v);
