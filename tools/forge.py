"""Produce a plain project and a text-only patch for a fresh BASE Rhai project."""
from pathlib import Path
import json,base64,zipfile,sys
out=Path(sys.argv[1])
root=Path("app/src/main/assets/forge")
edits=[{"old":a,"new":b} for a,b in [('"schema": 1','"schema": 2'),('"runtime": "rhai"','"runtime": "godot", "renderer": "gles"'),('"entry": "main.rhai"','"entry": "project.godot"')]]
files=[{"file":"base.json","edits":edits},{"file":"main.rhai","delete":True}]
with zipfile.ZipFile(out/"Forge-0.21.zip","w",8) as z:
    for p in sorted(root.iterdir()):
        z.write(p,p.name)
        if p.name in ("base.json","field.wasm"): continue
        text=p.read_text()
        if p.name=="main.gd":
            code=base64.b64encode((root/"field.wasm").read_bytes()).decode()
            text=text.replace('FileAccess.get_file_as_bytes("res://field.wasm")','Marshalls.base64_to_raw("'+code+'")')
        files.append({"file":p.name,"create":text})
(out/"Forge-0.21.json").write_text(json.dumps({"files":files},ensure_ascii=False,indent=2))
