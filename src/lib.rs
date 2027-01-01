mod assets;
mod design;
mod field;
mod sample;
mod game;
mod git;
#[cfg(target_os = "android")]
mod gpu;
mod javascript;
mod patch;
mod physics;
mod python;
mod registry;
#[cfg(any(test, target_os = "android"))]
mod render3d;
mod scene;
mod space;
mod sprite;
mod syntax;
mod wasm;
mod web;
use anyhow::{ensure, Result};
use bevy_ecs::prelude::*;
use jni::{
    objects::{JObject, JString},
    sys::jstring,
    JNIEnv,
};
use serde_json::json;
use std::{
    fs,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
static STOP: AtomicBool = AtomicBool::new(false);
static LOCK: Mutex<()> = Mutex::new(());
fn run(src: &str, initial: World, resources: assets::Assets, base: &Path) -> Result<String> {
    let (output, game) = prepare_game(src, initial, resources, base)?;
    game::publish(game.world, game.script);
    Ok(output)
}
fn prepare_game(
    src: &str,
    mut initial: World,
    resources: assets::Assets,
    base: &Path,
) -> Result<(String, game::Game)> {
    initial.insert_resource(resources.clone());
    let world = Arc::new(Mutex::new(initial));
    let log = Arc::new(Mutex::new(String::new()));
    let mut engine = rhai::Engine::new();
    engine.disable_symbol("import");
    engine.set_max_operations(10_000_000);
    engine.set_max_string_size(4 * 1024 * 1024);
    engine.set_max_array_size(1000000);
    engine.on_progress(|_| STOP.load(Ordering::Relaxed).then(|| "Остановлено".into()));
    let out = log.clone();
    engine.on_print(move |s| {
        let mut o = out.lock().unwrap();
        if o.len() < 1024 * 1024 {
            o.push_str(s);
            o.push('\n')
        }
    });
    registry::bind(&mut engine, base);
    sample::bind(&mut engine, resources.clone());
    assets::bind(&mut engine, resources);
    scene::bind(&mut engine, &world);
    space::bind(&mut engine, &world);
    design::bind(&mut engine, &world);
    let pointer = game::bind(&mut engine);
    let ast = engine.compile(src).map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut scope = rhai::Scope::new();
    let value = engine
        .eval_ast_with_scope::<rhai::Dynamic>(&mut scope, &ast)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut s = log.lock().unwrap().clone();
    if !value.is_unit() {
        s.push_str(&value.to_string());
    }
    let has_update = ast
        .iter_functions()
        .any(|f| f.name == "update" && f.params.len() == 1);
    let script = has_update.then_some(game::Script {
        engine,
        ast,
        scope,
        pointer,
    });
    Ok((
        s,
        game::Game {
            world,
            script,
            input: Default::default(),
        },
    ))
}
#[cfg(test)]
fn execute(base: &Path, project: &str, cmd: &str, file: &str, data: &str) -> Result<String> {
    dispatch_request(base, project, cmd, file, data, &mut None)
}
fn dispatch_request(
    base: &Path,
    project: &str,
    cmd: &str,
    file: &str,
    data: &str,
    web_entry: &mut Option<String>,
) -> Result<String> {
    if cmd == "memory.trim" {
        assets::relieve_pressure();
        return Ok(String::new());
    }
    if cmd == "stop" {
        STOP.store(true, Ordering::Relaxed);
        return Ok("Запрошена остановка".into());
    }
    match cmd {
        "python.end" => return python::finish(data == "commit"),
        "python.api" => return python::command(data),
        _ => (),
    }
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    ensure!(!project.contains('/'), "Имя проекта");
    let root = patch::path(base, project)?;
    if matches!(cmd, "visual" | "web" | "js" | "py") {
        ensure!(
            !root.try_exists()?,
            "Проект уже существует. Откройте его через «Проекты»"
        )
    }
    if matches!(cmd, "init" | "visual" | "web" | "js" | "py") && !root.exists() {
        fs::create_dir_all(base)?;
        let tmp = tempfile::tempdir_in(base)?;
        let js = cmd == "js";
        let (entry, runtime, source) = if cmd == "web" {
            patch::write(
                &tmp.path().join("style.css"),
                include_str!("../examples/web/style.css"),
            )?;
            patch::write(
                &tmp.path().join("main.js"),
                include_str!("../examples/web/main.js"),
            )?;
            (
                "index.html",
                "web",
                include_str!("../examples/web/index.html"),
            )
        } else if cmd == "py" {
            (
                "main.py",
                "python",
                include_str!("../examples/python/main.py"),
            )
        } else if js {
            (
                "main.js",
                "javascript",
                include_str!("../examples/javascript/main.js"),
            )
        } else {
            (
                "main.rhai",
                "rhai",
                "let id = create_body(0.0, 3.0);\nstep(2.0);\nprint(position(id));\n",
            )
        };
        patch::write(
            &tmp.path().join("base.json"),
            &serde_json::to_string_pretty(
                &json!({"schema":1,"id":project,"name":project,"entry":entry,"runtime":runtime,"dependencies":{},"modules":[],"permissions":[]}),
            )?,
        )?;
        patch::write(&tmp.path().join(entry), source)?;
        if cmd == "visual" {
            let mut manifest: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(tmp.path().join("base.json"))?)?;
            manifest["scene"] = json!("scene.json");
            patch::write(
                &tmp.path().join("base.json"),
                &serde_json::to_string_pretty(&manifest)?,
            )?;
            patch::write(
                &tmp.path().join("scene.json"),
                &serde_json::to_string_pretty(
                    &json!({"version":1,"gravity":[0.0,-9.81],"nodes":[]}),
                )?,
            )?;
            patch::write(&tmp.path().join("main.rhai"),"// Создайте объекты в конструкторе. Для обращения к объекту используйте scene_entity(id).\n")?;
        }
        fs::rename(tmp.path(), &root)?;
    }
    ensure!(root.is_dir(), "Проект отсутствует");
    patch::recover(&root)?;
    let read = |s: &str| -> Result<String> { Ok(fs::read_to_string(patch::path(&root, s)?)?) };
    match cmd {
        "init" | "web" | "js" | "py" | "open" | "visual" => read(file),
        cmd if cmd.starts_with("edit.") => design::action(&root, cmd, data),
        "editor.save" | "editor.copy" => {
            let path = patch::path(&root, file)?;
            if cmd == "editor.save" {
                use sha2::{Digest, Sha256};
                let (expected, text) = data
                    .split_once('\n')
                    .ok_or_else(|| anyhow::anyhow!("Нет версии файла"))?;
                let mut digest = Sha256::new();
                let mut input = fs::File::open(&path)
                    .map_err(|_| anyhow::anyhow!("Файл недоступен. Сохраните копию."))?;
                std::io::copy(&mut input, &mut digest)?;
                ensure!(
                    format!("{:x}", digest.finalize()) == expected,
                    "Файл изменён вне редактора. Сохраните копию или перечитайте файл."
                );
                patch::write(&path, text)?;
            } else {
                use std::io::Write;
                let parent = path.parent().unwrap();
                fs::create_dir_all(parent)?;
                let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
                tmp.write_all(data.as_bytes())?;
                tmp.as_file().sync_all()?;
                tmp.persist_noclobber(&path)?;
                fs::File::open(parent)?.sync_all()?;
            }
            Ok("Сохранено".into())
        }
        "save" => {
            patch::write(&patch::path(&root, file)?, data)?;
            Ok("Сохранено".into())
        }
        "ls" | "projects" => {
            let mut names = vec![];
            for e in fs::read_dir(if cmd == "ls" { &root } else { base })? {
                let n = e?.file_name().to_string_lossy().to_string();
                if !n.starts_with('.') {
                    names.push(n)
                }
            }
            names.sort();
            Ok(names.join("\n"))
        }
        "module.import" => registry::install_staged(base, data),
        "terminal" | "help" | "asset" => {
            STOP.store(false, Ordering::Relaxed);
            let line = match cmd {
                "help" => "help".to_owned(),
                "asset" => format!("asset {data}"),
                _ => data.to_owned(),
            };
            registry::dispatch(base, &root, &line)
        }
        "syntax.check" => syntax::check(file, data),
        "lines" => Ok(read(file)?.lines().count().to_string()),
        "run" | "current" => {
            STOP.store(false, Ordering::Relaxed);
            let manifest: serde_json::Value = if cmd == "run" {
                serde_json::from_str(&read("base.json")?)?
            } else {
                let runtime = match Path::new(file).extension().and_then(|s| s.to_str()) {
                    Some("wat" | "wasm") => "wasm",
                    Some("html" | "htm") => "web",
                    Some("py") => "python",
                    Some("js") => "javascript",
                    Some("rhai") => "rhai",
                    _ => anyhow::bail!("Нужен файл .html, .py, .js, .rhai, .wat или .wasm"),
                };
                json!({"runtime":runtime,"entry":file})
            };
            let entry = manifest["entry"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("Нет entry"))?;
            if matches!(
                manifest["runtime"].as_str(),
                Some("web" | "html" | "browser")
            ) {
                ensure!(
                    matches!(
                        Path::new(entry).extension().and_then(|e| e.to_str()),
                        Some("html" | "htm")
                    ),
                    "Вход веб-проекта должен быть HTML"
                );
                web::open(base, project, entry)?;
                *web_entry = Some(entry.to_owned());
                return Ok(String::new());
            }
            let initial = design::load(&root, &manifest)?;
            match manifest["runtime"].as_str() {
                Some("python" | "py") => python::begin(
                    initial,
                    assets::project(&root),
                    entry,
                    read(entry)?,
                    &manifest["args"],
                ),
                Some("rhai") => run(&read(entry)?, initial, assets::project(&root), base),
                Some("javascript" | "js") => javascript::run(
                    &read(entry)?,
                    initial,
                    assets::project(&root),
                    &manifest["args"],
                )
                .map_err(|e| anyhow::anyhow!("{entry} • {e}")),
                Some("wasm") => {
                    let code = wasm::read(&patch::path(&root, entry)?)?;
                    let export = manifest["export"].as_str().unwrap_or("main");
                    let args: Vec<i32> = manifest
                        .get("args")
                        .map(|a| serde_json::from_value(a.clone()))
                        .transpose()?
                        .unwrap_or_default();
                    wasm::project(&code, initial, export, &args)
                }
                _ => anyhow::bail!("Доступны Web, Python, JavaScript, Rhai и Wasm"),
            }
        }
        "preview" | "apply" | "undo" => patch::command(&root, cmd, data),
        _ => anyhow::bail!("Неизвестная команда"),
    }
}
#[no_mangle]
pub extern "system" fn Java_dev_rastcraft_base_MainActivity_request(
    mut env: JNIEnv,
    _this: JObject,
    input: JString,
) -> jstring {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
        || -> Result<serde_json::Value> {
            let raw: String = env.get_string(&input)?.into();
            let [base, project, cmd, file, data]: [String; 5] = serde_json::from_str(&raw)?;
            let mut web = None;
            let value = dispatch_request(Path::new(&base), &project, &cmd, &file, &data, &mut web)?;
            if let Some(entry) = web {
                return Ok(json!({"web":entry}));
            }
            if matches!(cmd.as_str(), "run" | "current") && python::pending() {
                Ok(json!({"python":value}))
            } else {
                Ok(json!({"ok":value}))
            }
        },
    ))
    .unwrap_or_else(|_| Err(anyhow::anyhow!("Ошибка ядра")));
    let response = match result {
        Ok(s) => s,
        Err(e) => json!({"error":e.to_string()}),
    };
    env.new_string(response.to_string())
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editor_conflicts() -> Result<()> {
        use sha2::{Digest, Sha256};
        let dir = tempfile::tempdir()?;
        let call = |op: &str, path: &str, data: &str| execute(dir.path(), "p", op, path, data);
        let old = call("init", "main.rhai", "")?;
        let update = format!("{:x}\nПривет 🪐\r\n", Sha256::digest(&old));
        call("editor.save", "main.rhai", &update)?;
        assert!(call("editor.save", "main.rhai", &update).is_err());
        assert_eq!(call("open", "main.rhai", "")?, "Привет 🪐\r\n");
        assert!(call("editor.save", "missing", &update).is_err());
        call("editor.copy", "src/copy.txt", "draft")?;
        assert!(call("editor.copy", "src/copy.txt", "other").is_err());
        assert!(call("editor.copy", "../escape", "other").is_err());
        assert_eq!(call("open", "src/copy.txt", "")?, "draft");
        Ok(())
    }
    #[test]
    fn pipeline() -> Result<()> {
        let d = tempfile::tempdir()?;
        let call = |cmd: &str, s: &str| execute(d.path(), "Тест", cmd, "main.rhai", s);
        let source = call("init", "")?;
        assert_eq!(call("run", "")?, "6.0\n");
        let group = r#"{"files":[{"file":"main.rhai","edits":[{"old":"3.0","new":"4.0"}]},{"file":"data/a","create":"текст"}]}"#;
        assert!(call("apply", group).is_err());
        call("preview", group)?;
        call("apply", group)?;
        assert_eq!(call("run", "")?, "8.0\n");
        assert!(call("preview", group).is_err());
        call("undo", "")?;
        assert!(!d.path().join("Тест/data/a").exists());
        assert_eq!(call("open", "")?, source);
        call("preview", group)?;
        call("save", "changed")?;
        assert!(call("apply", group).is_err());
        Ok(())
    }
    #[test]
    fn conflicts() -> Result<()> {
        let d = tempfile::tempdir()?;
        let call = |cmd: &str, s: &str| execute(d.path(), "p", cmd, "f", s);
        execute(d.path(), "p", "init", "main.rhai", "")?;
        call("save", "аааб")?;
        for s in [
            r#"{"file":"../out","create":"1"}"#,
            r#"{"file":"f","edits":[{"old":"аа","new":""}]}"#,
            r#"{"file":"f","edits":[{"old":"ааа","new":""},{"old":"аб","new":""}]}"#,
            r#"{"file":"f","edits":[{"old":"Б","new":""}]}"#,
        ] {
            assert!(call("preview", s).is_err());
        }
        let patch = r#"{"file":"f","edits":[{"old":"б","new":"в"}]}"#;
        call("preview", patch)?;
        call("apply", patch)?;
        call("save", "user")?;
        assert!(call("undo", "").is_err());
        call("save", "ааав")?;
        let undo = r#"{"file":"f","undo":true}"#;
        call("preview", undo)?;
        call("apply", undo)?;
        assert_eq!(call("open", "")?, "аааб");
        Ok(())
    }
    #[test]
    fn interrupted() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::write(
            root.join(".journal"),
            r#"[[{"file":"x","before":"initial","after":"result"},{"file":"y","before":null,"after":"new"}],"[]"]"#,
        )?;
        fs::write(root.join("x"), "result")?;
        fs::write(root.join("y"), "new")?;
        patch::recover(root)?;
        patch::recover(root)?;
        assert_eq!(fs::read_to_string(root.join("x"))?, "initial");
        assert!(!root.join("y").exists());
        Ok(())
    }
}
