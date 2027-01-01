"""Generate version-matched documentation assets and an external session fixture."""
from pathlib import Path
import base64, json, re, sys, zipfile

root = Path(__file__).resolve().parents[1]
src = root / "examples/session"
out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
build = json.loads((root / "build-info.json").read_text())
version = build["version"]
assert "versionName '" + version + "'" in (root / "app/build.gradle").read_text()
docs = [(root / n).read_text() for n in ("BASE-API-RU.md", "BASE-AI.md")]
assert all(version in d.splitlines()[0] for d in docs)
lock = (root / "Cargo.lock").read_text()
packages = dict(re.findall(r'\[\[package\]\]\nname = "([^"]+)"\nversion = "([^"]+)"', lock))
native = {k: packages[k] for k in ("bevy_ecs", "rapier2d", "rapier3d", "wgpu", "wasmi", "rquickjs", "rhai", "tree-sitter", "git2", "image")}
native.update(python="3.12", pip=build["pip"], sora="0.23.5", chaquopy="16.1.0")
game = {"godot": build["godot"]["maven"].split(":")[-1], "voxel": build["voxel"]["tag"], "godot-rust": build["godotRust"]}
limits = dict(schema=1, units="bytes unless specified", sample=dict(abi="base.sample.v1", memory=64<<20,
    fuelPerBatch=50000000, maxFileCore=16<<20, sessionSlotsPerHost=1, stateScope="runtime only"),
    commandWasm=dict(memory=32<<20, maxFile=16<<20, maxManifest=1<<20),
    rhai=dict(operations=10000000, string=4<<20, arrayItems=1000000),
    quickjs=dict(memory=64<<20, stack=384<<10), webLock=65536,
    godot=dict(unsupportedInSnapshot=["so","gdextension","jar","apk","dex","pck","aar"]))
schemas = dict(schema=1, format="BASE contract descriptions, not a JSON Schema validator",
    project=dict(file="base.json", runtime=["godot","python","javascript","rhai","web","wasm"],
                 required=["runtime","entry"], godot=json.loads((src/"base.json").read_text())),
    patch=dict(relativePaths=True, exact=True, operations=[
        {"file":"a.txt","create":"hello"}, {"file":"a.txt","edits":[{"old":"hello","new":"world"}]},
        {"file":"a.txt","rename":"b.txt"}, {"file":"b.txt","delete":True}],
        group={"files":[{"file":"hello.txt","create":"hello"}]}, undo={"file":"hello.txt","undo":True}),
    module=json.loads((root/"examples/modules/mathkit/manifest.json").read_text()),
    build=json.loads((root/"field.build.json").read_text()),
    terminal=["describe","runtime","module catalog","module info ID","module play COMMAND [ARGS]",
              "asset stats","pip list","run","current","stop","preview","apply","undo"],
    calls={"base.sample.v1":{"export":"sample(i32,f32)->f32","imports":[],"fresh":"sample",
                            "persistent":"sample_session","continuePath":"","release":"sample_reset",
                            "godot":["submit","submit_session","ready","take","cancel","sample_reset"]}})
def dump(obj):
    return json.dumps(obj, ensure_ascii=False, indent=2)
with zipfile.ZipFile(out/"spec.zip","w",zipfile.ZIP_DEFLATED) as z:
    z.writestr("reference.md","\n\n".join(docs))
    z.writestr("libraries.json",dump(dict(version=version,core=native,game=game)))
    z.writestr("limits.json",dump(limits))
    z.writestr("schemas.json",dump(schemas))
    for name in ("main.py","main.js","main.rhai","main.gd","counter.wat","counter.b64"):
        z.write(src/name, "examples/"+name)
if len(sys.argv)>2:
    with zipfile.ZipFile(sys.argv[2],"w",zipfile.ZIP_DEFLATED) as z:
        for p in sorted(src.iterdir()):
            if p.suffix != ".b64":
                z.write(p,p.name)
        z.writestr("counter.wasm",base64.b64decode((src/"counter.b64").read_text().strip(),validate=True))
