let first = sample_session("counter.wasm", [0, 0], 1);
let second = sample_session("", [0], 1);
sample_reset();
if first != [1.0, 2.0] || second != [3.0] { throw "Session lost"; }
print("SESSION PASS Rhai");
