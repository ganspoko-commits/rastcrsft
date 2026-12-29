mod patch;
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
#[derive(Component)]
struct Body {
    x: f64,
    v: f64,
}
fn run(src: &str) -> Result<String> {
    let world = Arc::new(Mutex::new(World::new()));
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
    let w = world.clone();
    engine.register_fn("create_body", move |x: f64, v: f64| {
        w.lock().unwrap().spawn(Body { x, v }).id().to_bits() as i64
    });
    let w = world.clone();
    engine.register_fn("step", move |dt: f64| {
        let mut w = w.lock().unwrap();
        for mut b in w.query::<&mut Body>().iter_mut(&mut w) {
            b.x += b.v * dt;
        }
    });
    engine.register_fn(
        "position",
        move |id: i64| -> Result<f64, Box<rhai::EvalAltResult>> {
            let w = world.lock().unwrap();
            Entity::try_from_bits(id as u64)
                .ok()
                .and_then(|e| w.get::<Body>(e))
                .map(|b| b.x)
                .ok_or_else(|| "Нет сущности".into())
        },
    );
    let value = engine
        .eval::<rhai::Dynamic>(src)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut s = log.lock().unwrap().clone();
    if !value.is_unit() {
        s.push_str(&value.to_string());
    }
    Ok(s)
}
fn execute(base: &Path, project: &str, cmd: &str, file: &str, data: &str) -> Result<String> {
    if cmd == "stop" {
        STOP.store(true, Ordering::Relaxed);
        return Ok("Запрошена остановка".into());
    }
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    ensure!(!project.contains('/'), "Имя проекта");
    let root = patch::path(base, project)?;
    if cmd == "init" && !root.exists() {
        fs::create_dir_all(base)?;
        let tmp = tempfile::tempdir_in(base)?;
        patch::write(
            &tmp.path().join("base.json"),
            &serde_json::to_string_pretty(
                &json!({"schema":1,"id":project,"name":project,"entry":"main.rhai","runtime":"rhai","dependencies":{},"modules":[],"permissions":[]}),
            )?,
        )?;
        patch::write(
            &tmp.path().join("main.rhai"),
            "let id = create_body(0.0, 3.0);\nstep(2.0);\nprint(position(id));\n",
        )?;
        fs::rename(tmp.path(), &root)?;
    }
    ensure!(root.is_dir(), "Проект отсутствует");
    patch::recover(&root)?;
    let read = |s: &str| -> Result<String> { Ok(fs::read_to_string(patch::path(&root, s)?)?) };
    match cmd {
        "init" | "open" => read(file),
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
        "lines" => Ok(read(file)?.lines().count().to_string()),
        "run" | "current" => {
            STOP.store(false, Ordering::Relaxed);
            let src = if cmd == "run" {
                let m: serde_json::Value = serde_json::from_str(&read("base.json")?)?;
                ensure!(m["runtime"] == "rhai", "Поддерживается только Rhai");
                read(
                    m["entry"]
                        .as_str()
                        .ok_or_else(|| anyhow::anyhow!("Нет entry"))?,
                )?
            } else {
                ensure!(file.ends_with(".rhai"), "Нужен файл .rhai");
                read(file)?
            };
            run(&src)
        }
        "preview" | "apply" | "undo" => patch::command(&root, cmd, data),
        "help" => Ok("projects • project NAME • ls • open PATH • new PATH • save • run • current • stop • lines • preview • apply • undo".into()),
        _ => anyhow::bail!("Неизвестная команда"),
    }
}
#[no_mangle]
pub extern "system" fn Java_dev_rastcraft_base_MainActivity_request(
    mut env: JNIEnv,
    _this: JObject,
    input: JString,
) -> jstring {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<String> {
        let raw: String = env.get_string(&input)?.into();
        let [base, project, cmd, file, data]: [String; 5] = serde_json::from_str(&raw)?;
        execute(Path::new(&base), &project, &cmd, &file, &data)
    }))
    .unwrap_or_else(|_| Err(anyhow::anyhow!("Ошибка ядра")));
    let response = match result {
        Ok(s) => json!({"ok":s}),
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
