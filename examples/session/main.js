const first = base.sample_session("counter.wasm", [0, 0], 1);
const second = base.sample_session("", [0], 1);
base.sample_reset();
if (first.join(",") !== "1,2" || second.join(",") !== "3") throw Error("Session lost");
print("SESSION PASS QuickJS", first, second);
