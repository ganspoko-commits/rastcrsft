//! Commands are rebuilt from an atomic catalog. Module code is immutable and content-addressed.
use crate::{assets, patch, wasm};
use anyhow::{anyhow, bail, ensure, Result};
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    id: String,
    version: String,
    entry: String,
    api_version: u32,
    runtime: String,
    capabilities: Vec<String>,
    commands: BTreeMap<String, String>,
    #[serde(default)]
    dependencies: BTreeMap<String, String>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Package {
    manifest: Manifest,
    digest: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Installed {
    active: Package,
    previous: Option<Package>,
    enabled: bool,
}
type Catalog = BTreeMap<String, Installed>;

enum Handler {
    Help,
    Git,
    Runtime,
    Module,
    Asset,
    Wasm,
    Extension(String, String),
}
struct Registry {
    dir: PathBuf,
    items: Catalog,
    commands: BTreeMap<String, Handler>,
}

fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(&c))
}
fn digest(code: &[u8]) -> String {
    format!("{:x}", Sha256::digest(code))
}
fn split(line: &str) -> (&str, &str) {
    let line = line.trim();
    line.split_once(char::is_whitespace)
        .map(|(a, b)| (a, b.trim_start()))
        .unwrap_or((line, ""))
}
pub fn args(text: &str) -> Result<Vec<i32>> {
    text.split_whitespace()
        .map(|n| n.parse().map_err(|_| anyhow!("Ожидается целое i32: {n}")))
        .collect()
}
impl Package {
    fn check(&self, code: &[u8]) -> Result<wasm::Vm> {
        let m = &self.manifest;
        ensure!(digest(code) == self.digest, "Повреждён код {}", m.id);
        ensure!(
            identifier(&m.id) && m.api_version == 1 && m.runtime == "wasm",
            "Проверьте id, apiVersion и runtime"
        );
        Version::parse(&m.version)?;
        ensure!(!m.commands.is_empty(), "Не объявлены команды");
        ensure!(
            m.capabilities.iter().all(|s| s == "log"),
            "Запрещённая возможность"
        );
        let vm = wasm::Vm::new(code, m.capabilities.iter().any(|s| s == "log"), None)?;
        for (name, export) in &m.commands {
            ensure!(identifier(name), "Недопустимое имя команды {name}");
            vm.signature(export)?;
        }
        Ok(vm)
    }
}
impl Registry {
    fn open(base: &Path) -> Result<Self> {
        let dir = base.join(".modules");
        let state = dir.join("state.json");
        let items = if state.try_exists()? {
            serde_json::from_slice(&fs::read(state)?)?
        } else {
            Catalog::new()
        };
        let mut this = Self {
            dir,
            items,
            commands: BTreeMap::new(),
        };
        this.rebuild()?;
        Ok(this)
    }
    fn rebuild(&mut self) -> Result<()> {
        self.commands.clear();
        for (name, cmd) in [
            ("help", Handler::Help),
            ("git", Handler::Git),
            ("module", Handler::Module),
            ("runtime", Handler::Runtime),
            ("asset", Handler::Asset),
            ("wasm", Handler::Wasm),
        ] {
            self.commands.insert(name.into(), cmd);
        }
        let reserved="stop check history web py js ls projects save design visual scene run current lines open project new preview apply undo";
        let mut unresolved = BTreeMap::new();
        for (id, item) in &self.items {
            if !item.enabled {
                continue;
            }
            let m = &item.active.manifest;
            for (name, export) in &m.commands {
                ensure!(
                    !reserved.split_whitespace().any(|s| s == name)
                        && !self.commands.contains_key(name),
                    "Команда {name} уже зарегистрирована"
                );
                self.commands
                    .insert(name.clone(), Handler::Extension(id.clone(), export.clone()));
            }
            for (dep, req) in &m.dependencies {
                let installed = self
                    .items
                    .get(dep)
                    .filter(|x| x.enabled)
                    .ok_or_else(|| anyhow!("{id} требует включённый {dep}"))?;
                ensure!(
                    VersionReq::parse(req)?
                        .matches(&Version::parse(&installed.active.manifest.version)?),
                    "{id} требует {dep} {req}"
                );
            }
            unresolved.insert(
                id.clone(),
                m.dependencies.keys().cloned().collect::<BTreeSet<_>>(),
            );
        }
        while !unresolved.is_empty() {
            let ready: Vec<_> = unresolved
                .iter()
                .filter(|(_, deps)| deps.is_empty())
                .map(|(id, _)| id.clone())
                .collect();
            ensure!(!ready.is_empty(), "Циклические зависимости модулей");
            for id in ready {
                unresolved.remove(&id);
                for deps in unresolved.values_mut() {
                    deps.remove(&id);
                }
            }
        }
        Ok(())
    }
    fn code(&self, p: &Package) -> Result<Vec<u8>> {
        ensure!(
            p.digest.len() == 64 && p.digest.bytes().all(|b| b.is_ascii_hexdigit()),
            "Неверный SHA-256"
        );
        Ok(fs::read(self.dir.join(format!("{}.wasm", p.digest)))?)
    }
    fn save(&mut self) -> Result<()> {
        self.rebuild()?;
        patch::write(
            &self.dir.join("state.json"),
            &serde_json::to_string(&self.items)?,
        )?;
        // Clean orphaned managed blobs only after the new catalog is durable.
        let keep: BTreeSet<_> = self
            .items
            .values()
            .flat_map(|i| std::iter::once(&i.active).chain(i.previous.iter()))
            .map(|p| format!("{}.wasm", p.digest))
            .collect();
        if let Ok(files) = fs::read_dir(&self.dir) {
            for f in files.flatten() {
                let n = f.file_name().to_string_lossy().to_string();
                if n.ends_with(".wasm") && n.len() == 69 && !keep.contains(&n) {
                    let _ = fs::remove_file(f.path());
                }
            }
        }
        Ok(())
    }
    fn install(&mut self, folder: &Path) -> Result<String> {
        let source = patch::path(folder, "manifest.json")?;
        ensure!(
            fs::metadata(&source)?.len() <= 1024 * 1024,
            "Манифест больше 1 МиБ"
        );
        let manifest: Manifest = serde_json::from_slice(&fs::read(source)?)?;
        let code = wasm::read(&patch::path(folder, &manifest.entry)?)?;
        let package = Package {
            manifest,
            digest: digest(&code),
        };
        package.check(&code)?;
        let id = package.manifest.id.clone();
        let version = Version::parse(&package.manifest.version)?;
        let old = self.items.get(&id);
        if let Some(item) = old {
            ensure!(
                version > Version::parse(&item.active.manifest.version)?,
                "Для обновления нужна более новая версия"
            )
        }
        let enabled = old.is_none_or(|i| i.enabled);
        let previous = old.map(|i| i.active.clone());
        let target = self.dir.join(format!("{}.wasm", package.digest));
        self.items.insert(
            id.clone(),
            Installed {
                active: package,
                previous,
                enabled,
            },
        );
        self.rebuild()?;
        fs::create_dir_all(&self.dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(&self.dir)?;
        std::io::Write::write_all(&mut tmp, &code)?;
        tmp.as_file().sync_all()?;
        tmp.persist(&target)?;
        fs::File::open(&self.dir)?.sync_all()?;
        self.save()?;
        Ok(format!("Установлен {id} {version}"))
    }
    fn extension(&self, name: &str, arguments: &str) -> Result<(i32, String)> {
        let Some(Handler::Extension(id, export)) = self.commands.get(name) else {
            bail!("Нет включённой команды {name}")
        };
        let pkg = &self.items[id].active;
        let mut vm = pkg.check(&self.code(pkg)?)?;
        let value = vm.call(export, &args(arguments)?)?;
        Ok((value, vm.output(value)))
    }
    fn module(&mut self, root: &Path, line: &str) -> Result<String> {
        let (op, id) = split(line);
        match op{
 "install"=>return self.install(&patch::path(root,id)?),
 "play"=>{let (command,argv)=split(id);return Ok(self.extension(command,argv)?.1)},
 "catalog"=>return Ok(serde_json::to_string(&self.items)?),
 "list"|""=>{
 if self.items.is_empty(){return Ok("Нет установленных модулей".into())}
 return Ok(self.items.iter().map(|(id,i)|format!("{} {} • {} • {}",id,i.active.manifest.version,if i.enabled{"вкл"}else{"выкл"},i.active.manifest.commands.keys().cloned().collect::<Vec<_>>().join(", "))).collect::<Vec<_>>().join("\n"))
 },
 "remove"=>{ensure!(self.items.remove(id).is_some(),"Не найден модуль {id}")},
 "enable"|"disable"|"rollback"|"info"=>{
 let i=self.items.get_mut(id).ok_or_else(||anyhow!("Не найден модуль {id}"))?;
 match op{
 "info"=>return Ok(serde_json::to_string_pretty(i)?),
 "rollback"=>{let prev=i.previous.as_mut().ok_or_else(||anyhow!("Нет предыдущей версии"))?;std::mem::swap(&mut i.active,prev);}
 _=>i.enabled=op=="enable"
 }
 if i.enabled{let p=i.active.clone();p.check(&self.code(&p)?)?;}
 },
 _=>bail!("module list | install DIR | info ID | enable ID | disable ID | rollback ID | remove ID | play COMMAND [ARGS]")
 }
        self.save()?;
        Ok(format!("{op} • {id}"))
    }
}

pub fn install_staged(base: &Path, name: &str) -> Result<String> {
    ensure!(
        name.starts_with(".stage-") && !name.contains('/') && !name.contains('\\'),
        "Неверный каталог установки"
    );
    let dir = base.join(name);
    ensure!(!dir.is_symlink() && dir.is_dir(), "Нет пакета");
    Registry::open(base)?.install(&dir)
}

pub fn bind(engine: &mut rhai::Engine, base: &Path) {
    let base = base.to_owned();
    engine.register_fn(
        "module_call",
        move |name: &str, input: &str| -> Result<i64, Box<rhai::EvalAltResult>> {
            Registry::open(&base)
                .and_then(|r| r.extension(name, input))
                .map(|(v, _)| v as i64)
                .map_err(|e| e.to_string().into())
        },
    );
}

pub fn dispatch(base: &Path, root: &Path, line: &str) -> Result<String> {
    let mut reg = Registry::open(base)?;
    let (name, input) = split(line);
    match reg.commands.get(name){
 Some(Handler::Help)=>Ok(format!("projects • check • history • web NAME • py NAME • js NAME • project NAME • ls • open PATH • new PATH • save • run • scene • design • visual NAME • current • stop • lines • preview • apply • undo\n{}",reg.commands.keys().cloned().collect::<Vec<_>>().join(" • "))),
 Some(Handler::Git)=>crate::git::command(root,input),
 Some(Handler::Runtime)=>Ok("web (Android WebView) • python (CPython 3.12) • javascript (QuickJS, .js) • rhai • wasm (Wasmi, .wat / .wasm, ABI 1)".into()),
 Some(Handler::Module)=>reg.module(root,input),
 Some(Handler::Asset)=>assets::project(root).command(input),
 Some(Handler::Wasm)=>{
 let (path,rest)=split(input);let (export,values)=split(rest);
 let code=wasm::read(&patch::path(root,path)?)?;
 wasm::project(&code,bevy_ecs::world::World::new(),if export.is_empty(){"main"}else{export},&args(values)?)
 },
 Some(Handler::Extension(..))=>Ok(reg.extension(name,input)?.1),
 None=>bail!("Неизвестная команда {name}. Введите help")
 }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example(dest: &Path, name: &str) -> Result<()> {
        fs::create_dir_all(dest)?;
        for file in ["manifest.json", "tools.wat"] {
            fs::copy(format!("examples/modules/{name}/{file}"), dest.join(file))?;
        }
        Ok(())
    }

    #[test]
    fn lifecycle() -> Result<()> {
        let d = tempfile::tempdir()?;
        let call = |cmd: &str, s: &str| crate::execute(d.path(), "p", cmd, "main.rhai", s);
        call("init", "")?;
        example(&d.path().join(".stage-a"), "mathkit")?;
        call("module.import", ".stage-a")?;
        let term = |s: &str| call("terminal", s);
        assert_eq!(term("square 7")?, "49");
        assert!(term("square").is_err());
        call("save", r#"print(module_call("square", "9"));"#)?;
        assert!(call("run", "")?.contains("81"));
        example(&d.path().join("p/kit"), "update")?;
        term("module install kit")?;
        assert_eq!(term("module play cube -3")?, "-27");
        assert!(term("module install kit").is_err());
        term("module rollback mathkit")?;
        assert!(term("cube 3").is_err());
        term("module disable mathkit")?;
        assert!(term("square 3").is_err());
        term("module enable mathkit")?;
        assert!(term("help")?.contains("square"));
        let r = Registry::open(d.path())?;
        fs::write(
            r.dir
                .join(format!("{}.wasm", r.items["mathkit"].active.digest)),
            b"bad",
        )?;
        assert!(term("square 4").is_err());
        term("module remove mathkit")?;
        assert_eq!(term("module catalog")?, "{}");
        Ok(())
    }

    #[test]
    fn reject_invalid_packages() -> Result<()> {
        let d = tempfile::tempdir()?;
        let dir = d.path().join(".stage-x");
        example(&dir, "mathkit")?;
        let file = dir.join("manifest.json");
        let raw = fs::read_to_string(&file)?;
        for invalid in [
            raw.replace("[]", r#"["network"]"#),
            raw.replace("Version\":1", "Version\":2"),
            raw.replace("{}", r#"{"absent":"^1"}"#),
            raw.replace("\"square\":", "\"run\":"),
        ] {
            fs::write(&file, invalid)?;
            assert!(install_staged(d.path(), ".stage-x").is_err());
            assert!(Registry::open(d.path())?.items.is_empty());
        }
        Ok(())
    }

    #[test]
    fn wasm_binary_and_limits() -> Result<()> {
        let d = tempfile::tempdir()?;
        let code = wasm::read(Path::new("examples/wasm/main.wat"))?;
        let file = d.path().join("main.wasm");
        fs::write(&file, &code)?;
        assert!(wasm::Vm::new(&code, false, None).is_err());
        let mut vm = wasm::Vm::new(
            &wasm::read(&file)?,
            true,
            Some(bevy_ecs::world::World::new()),
        )?;
        assert_eq!(vm.call("main", &[])?, 21);
        let endless = wat::parse_str(
            r#"(module (func (export "spin") (result i32) (loop (br 0)) unreachable))"#,
        )?;
        assert!(wasm::Vm::new(&endless, false, None)?
            .call("spin", &[])
            .is_err());
        Ok(())
    }
}
