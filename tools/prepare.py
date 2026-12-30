"""Prepare pinned, build-time resources. No runtime installation of native code."""
import hashlib, io, json, pathlib, shutil, sys, zipfile
base=pathlib.Path(__file__).resolve().parents[1]
src=base/'app/src'
assets=src/'main/assets'
catalog=(base/'tools/web/catalog.json').read_bytes()
def verify(data,digest):
    if hashlib.sha256(data).hexdigest()!=digest: raise ValueError('SHA-256 mismatch: '+digest)
verify(catalog,'a8d944fba0277879a991c4bcf0d4d39af9aa7502a74ee62d3331732f5f0a1777')
bundle=zipfile.ZipFile(sys.argv[2]) if len(sys.argv)>2 else None
out=assets/'packages'
out.mkdir(parents=True,exist_ok=True)
(out/'catalog.json').write_bytes(catalog)
for m in json.loads(catalog)['modules']:
    raw=bundle.read('dist/'+m['path']) if bundle else (base/'tools/web/dist'/m['path']).read_bytes()
    verify(raw,m['sha256'])
    with zipfile.ZipFile(io.BytesIO(raw)) as z:
        if sum(i.file_size for i in z.infolist())!=m['unpackedBytes']: raise ValueError(m['id'])
        z.extractall(out/m['id']/m['version'])
shutil.copytree(base/'examples/volume_lab',assets/'volume_lab',dirs_exist_ok=True)
zip_path=pathlib.Path(sys.argv[1])
verify(zip_path.read_bytes(),'600737572a5e25541ba6f503e842a3717ba19afafa5474510a6ceff995a1d2d8')
with zipfile.ZipFile(zip_path) as z:
    binary=z.read('addons/zylann.voxel/bin/libvoxel.android.template_release.arm64.so')
    verify(binary,'09d696b76112fbd0445a07d0ccc08fede1dee606d827a98611e5f4c1e12e79ec')
    dst=src/'nativeLab/jniLibs/arm64-v8a/libvoxel.so'
    dst.parent.mkdir(parents=True,exist_ok=True)
    dst.write_bytes(binary)
    (assets/'Voxel-LICENSE.txt').write_bytes(z.read('addons/zylann.voxel/LICENSE.md'))
