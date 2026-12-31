"""Produce a plain project and a text-only patch for a blank BASE Godot project."""
from pathlib import Path
import json,base64,zipfile,sys
out=Path(sys.argv[1])
root=Path("examples/forge")
files=[{"file":"project.godot","edits":[{"old":'run/main_scene=""',"new":'run/main_scene="res://main.tscn"'}]}]
with zipfile.ZipFile(out/"Forge-0.21.1.zip","w",8) as z:
    for p in sorted(root.iterdir()):
        z.write(p,p.name)
        if p.name in ("base.json","field.wasm","project.godot"): continue
        text=p.read_text()
        if p.name=="main.gd":
            code=base64.b64encode((root/"field.wasm").read_bytes()).decode()
            text=text.replace('FileAccess.get_file_as_bytes("res://field.wasm")','Marshalls.base64_to_raw("'+code+'")')
        files.append({"file":p.name,"create":text})
(out/"Forge-0.21.1.json").write_text(json.dumps({"files":files},ensure_ascii=False,indent=2))

legacy=Path("examples/volume_lab")
patch=[{"file":p.relative_to(legacy).as_posix(),"create":p.read_text()} for p in sorted(legacy.rglob("*")) if p.is_file() and p.suffix in (".godot",".gd",".tscn")]
(out/"Volume-Migration.json").write_text(json.dumps({"files":patch},ensure_ascii=False,indent=2))
