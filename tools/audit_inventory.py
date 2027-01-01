from pathlib import Path
import sys, hashlib, zipfile, json, collections, csv, struct, os, subprocess, tempfile
if not __debug__:
    raise RuntimeError("Run without -O to enable integrity checks")
os.chdir(Path(__file__).resolve().parents[1])
work=tempfile.TemporaryDirectory()
a=Path(work.name)
for folder,key in ((".", "core"),("bridge","bridge"),("patch_android","patch_android")):
    with (a / (key+".tree")).open("w") as stream:
        subprocess.run(["cargo","tree","--locked","--target","aarch64-linux-android",
                        "--manifest-path",str(Path(folder)/"Cargo.toml"),"-e","normal","--prefix","none"],
                        stdout=stream,check=True)
with (a/'android.txt').open('w') as stream:
    subprocess.run([os.environ.get('GRADLE','gradle'),"--offline","-I","tools/inventory.gradle",
                    ":app:auditResolved"],stdout=stream,check=True)
apk=Path(sys.argv[1]).resolve()
dest=Path(sys.argv[2]).resolve()
dest.mkdir(parents=True,exist_ok=True)
rows={}
def row(n,v,surface,access,limits,fix):
    key=n,v,access,limits,fix
    rows.setdefault(key,set()).add(surface)
for file,layer in [('core.tree','core'),('bridge.tree','bridge'),('patch_android.tree','patch')]:
    for l in (a/file).read_text().splitlines():
        n,v=l.split()[:2]
        row(n,v[1:],layer,'Через вызывающий Rust-компонент','Граф Cargo, отдельный интерфейс не предполагается','Проверять API владельца и тестировать при обновлении')
for l in (a/'android.txt').read_text().splitlines():
    if l.startswith('COMPONENT ') and 'BASE:app:' not in l:
        n,v=l.split()[1].rsplit(':',1)
        row(n,v,'Android','Через оболочку или движок','Gradle runtime classpath, не отдельный SDK проекта','Проверить совместимость Android перед обновлением')
sha=lambda b:hashlib.sha256(b).hexdigest()
info=json.loads(Path('build-info.json').read_text())
aar=next((Path(os.environ.get('GRADLE_USER_HOME',Path.home()/'.gradle'))/'caches/modules-2/files-2.1/org.godotengine/godot').glob('4.7.0.stable/*/*.aar'))
assert sha(aar.read_bytes())==info['godot']['aarSha256']
binary={}
with zipfile.ZipFile(apk) as z:
    for name in z.namelist():
        if name.startswith('lib/') and name.endswith('.so'):
            data=z.read(name)
            assert data[:6]==b'\x7fELF\x02\x01' and struct.unpack_from('<H',data,18)[0]==183
            binary[name]=dict(bytes=len(data),sha256=sha(data))
            row(name.split('/')[-1],sha(data)[:16],'ELF AArch64','Через соответствующий компонент','Указан префикс SHA-256. Наличие не доказывает запуск','Проверить загрузку на ARM64')
    for lib in ('base_core','base_bridge','base_patch','voxel','godot_android','python3.12'):
        assert 'lib/arm64-v8a/lib'+lib+'.so' in binary
    assert binary['lib/arm64-v8a/libvoxel.so']['sha256']==info['voxel']['arm64Sha256']
    assert sha(z.read('assets/pip.whl'))=='2913a38a2abf4ea6b64ab507bd9e967f3b53dc1ede74b01b0931e1ce548751af'
    cat=z.read('assets/packages/catalog.json')
    assert sha(cat)==info['web']['sha256']
    for m in json.loads(cat)['modules']:
        archive=Path('tools/web/dist')/m['path']
        assert sha(archive.read_bytes())==m['sha256']
        with zipfile.ZipFile(archive) as w:
            for n in w.namelist():
                assert w.read(n)==z.read('assets/packages/'+m['id']+'/'+m['version']+'/'+n),n
        for p in m['packages']:
            row(p['name'],p['version'],'Web '+m['id'],'ESM через base.modules.lock.json','Только экспорты пакета в WebView','Сверять tools/web/build.mjs и запускать web_check')
with open(dest/'LIBRARIES-0.22.csv','w',encoding='utf-8-sig',newline='') as f:
    writer=csv.writer(f,delimiter=';',lineterminator='\n')
    writer.writerow(['Библиотека','Версия или префикс SHA-256','Что установлено / источник','Что доступно проектам','Что ограничено','Как исправить'])
    for (n,v,access,limits,fix),surfaces in sorted(rows.items()):
        writer.writerow([n,v,', '.join(sorted(surfaces)),access,limits,fix])
print(len(rows),collections.Counter(x for surfaces in rows.values() for x in surfaces))
(dest/('APK-'+info['version']+'.json')).write_text(json.dumps(dict(apk=sha(apk.read_bytes()),abi="arm64-v8a",native=binary),indent=2)+'\n')
