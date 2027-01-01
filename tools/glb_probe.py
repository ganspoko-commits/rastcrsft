"""Generate a small animated textured mesh for the runtime tests only."""
import io
import json
import struct
import sys
from pathlib import Path
from PIL import Image

root = Path(sys.argv[1])
blob = bytearray()
views = []
accessors = []


def view(data):
    blob.extend(bytes(-len(blob) % 4))
    views.append(dict(buffer=0, byteOffset=len(blob), byteLength=len(data)))
    blob.extend(data)
    return len(views) - 1


def floats(kind, values, **bounds):
    data = struct.pack(f"<{len(values)}f", *values)
    width = {"SCALAR": 1, "VEC2": 2, "VEC3": 3}[kind]
    accessors.append(dict(bufferView=view(data), componentType=5126,
                          count=len(values)//width, type=kind, **bounds))
    return len(accessors) - 1


pos = floats("VEC3", [0,0,0, 1,0,0, 0,1,0], min=[0,0,0], max=[1,1,0])
uv = floats("VEC2", [0,0, 1,0, 0,1])
times = floats("SCALAR", [0,1], min=[0], max=[1])
motion = floats("VEC3", [0,0,0, 2,0,0])
image = io.BytesIO()
Image.new("RGB", (4, 4), (240, 32, 16)).save(image, "PNG")
doc = dict(asset=dict(version="2.0"), scene=0, scenes=[dict(nodes=[0])],
           nodes=[dict(name="Mover", mesh=0)],
           meshes=[dict(primitives=[dict(attributes=dict(POSITION=pos, TEXCOORD_0=uv), material=0)])],
           images=[dict(bufferView=view(image.getvalue()), mimeType="image/png")],
           textures=[dict(source=0)],
           materials=[dict(pbrMetallicRoughness=dict(baseColorTexture=dict(index=0), metallicFactor=0.25))],
           animations=[dict(name="Slide", samplers=[dict(input=times, output=motion)],
                            channels=[dict(sampler=0, target=dict(node=0, path="translation"))])],
           buffers=[dict(byteLength=len(blob))], bufferViews=views, accessors=accessors)
header = json.dumps(doc).encode()
header += b" " * (-len(header) % 4)
blob.extend(bytes(-len(blob) % 4))
chunks = struct.pack("<I4s", len(header), b"JSON") + header + struct.pack("<I4s", len(blob), b"BIN\0") + blob
(root / "model.glb").write_bytes(struct.pack("<4sII", b"glTF", 2, len(chunks) + 12) + chunks)
(root / "model.glb.import").write_text('[remap]\nuid="uid://c567"\npath="res://.godot/imported/missing.scn"\n')
