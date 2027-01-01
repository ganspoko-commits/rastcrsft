"""Build a trusted repository's cdylib and exercise the real BASE wasmi adapter."""
import hashlib
import json
import re
import subprocess
import sys
import os
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]
TARGET = "wasm32-unknown-unknown"


def config(filename):
    path = (ROOT / filename).resolve()
    if not path.is_relative_to(ROOT) or path.suffix != ".json":
        raise ValueError("Expected a JSON recipe inside the repository")
    spec = json.loads(path.read_text())
    if (set(spec) != {"schema", "abi", "crate", "name"} or type(spec["schema"]) is not int
            or spec["schema"] != 1 or spec["abi"] != "base.sample.v1"):
        raise ValueError("Expected schema 1 and base.sample.v1")
    if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", spec["name"]):
        raise ValueError("Expected a Rust library target name")
    crate = (ROOT / spec["crate"]).resolve()
    for name in ("Cargo.toml", "Cargo.lock"):
        f = (crate / name).resolve()
        if not f.is_relative_to(ROOT) or not f.is_file():
            raise ValueError("Expected a repository crate with Cargo.toml and Cargo.lock")
    return spec, crate


def package(wasm, spec, out):
    if not wasm.is_file() or wasm.stat().st_size == 0:
        raise ValueError("Missing or empty cdylib")
    test = subprocess.run(["cargo", "test", "--locked", "--manifest-path", "bridge/Cargo.toml",
                    "--lib", "--", "--ignored", "--exact", "tests::field_artifact"],
                   cwd=ROOT, env=dict(os.environ, BASE_FIELD_ARTIFACT=str(wasm.resolve())), check=True, stdout=subprocess.PIPE, text=True)
    print(test.stdout)
    if "test tests::field_artifact ... ok" not in test.stdout:
        raise ValueError("Bridge validation did not run")
    data = wasm.read_bytes()
    out.mkdir(exist_ok=False)
    (out / wasm.name).write_bytes(data)
    receipt = dict(spec, sha256=hashlib.sha256(data).hexdigest(), bytes=len(data),
                   target=TARGET, file=wasm.name, commit=os.getenv("GITHUB_SHA"))
    (out / "receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")


if __name__ == "__main__":
    spec, crate = config(sys.argv[1])
    with TemporaryDirectory() as tmp:
        subprocess.run(["cargo", "build", "--locked", "--release", "--lib",
                        "--target", TARGET, "--target-dir", tmp], cwd=crate, check=True)
        package(Path(tmp) / TARGET / "release" / (spec["name"] + ".wasm"), spec, Path(sys.argv[2]))
