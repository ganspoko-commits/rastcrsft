"""Pack external acceptance cases without embedding any test projects in BASE."""
import io
import json
import sys
import zipfile
from pathlib import Path

root = Path(__file__).resolve().parents[1]
out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
wasm = (root / "examples/rust_field/field.wasm").read_bytes()
catalog = json.loads((root / "tools/web/catalog.json").read_text())
lock = dict(schema=1, runtime="web", modules={
    m["id"]: dict(version=m["version"], sha256=m["sha256"]) for m in catalog["modules"]
})
with zipfile.ZipFile(out / "BASE-checks.zip", "w") as suite:
    for folder in ("sample", "capabilities", "python", "javascript", "wasm", "web_check",
                   "modules/mathkit", "modules/update", "forge", "physics"):
        path = root / "examples" / folder
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as z:
            for f in sorted(path.iterdir()):
                if f.is_file() and not f.name.startswith(".") and f.name != "field.wasm":
                    z.write(f, f.name)
            if folder in ("sample", "capabilities", "forge"):
                z.writestr("field.wasm", wasm)
            if folder == "web_check":
                z.writestr("base.modules.lock.json", json.dumps(lock))
        suite.writestr(path.name + ".zip", buf.getvalue())
        if folder == "sample":
            (out / "Sample.zip").write_bytes(buf.getvalue())
        if folder == "capabilities":
            (out / "Capabilities.zip").write_bytes(buf.getvalue())
    suite.write(root / "examples/MeshCheck.json", "MeshCheck.json")
