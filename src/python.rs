//! A pending world belongs to the calling Android worker thread.
use crate::{
    assets, physics,
    scene::{self, Body},
    STOP,
};
use anyhow::{ensure, Result};
use bevy_ecs::prelude::*;
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    sync::{atomic::Ordering, Arc, Mutex},
};
thread_local! {static SESSION:RefCell<Option<World>>=const{RefCell::new(None)};}
pub fn pending() -> bool {
    SESSION.with_borrow(Option::is_some)
}
pub fn begin(
    mut world: World,
    assets: assets::Assets,
    entry: &str,
    source: String,
    args: &Value,
) -> Result<String> {
    ensure!(
        args.is_null() || args.is_array(),
        "args должен быть массивом"
    );
    let payload = json!({"entry":entry,"source":source,"args":args}).to_string();
    world.insert_resource(assets);
    SESSION.set(Some(world));
    Ok(payload)
}
pub fn finish(commit: bool) -> Result<String> {
    let w = SESSION.take();
    if commit {
        ensure!(!STOP.load(Ordering::Relaxed), "Остановлено");
        let world = w.ok_or_else(|| anyhow::anyhow!("Нет сеанса Python"))?;
        *scene::ACTIVE.lock().unwrap() = Some(Arc::new(Mutex::new(world)));
    }
    Ok(String::new())
}
pub fn command(data: &str) -> Result<String> {
    ensure!(!STOP.load(Ordering::Relaxed), "Остановлено");
    let (op, args): (String, Value) = serde_json::from_str(data)?;
    SESSION.with_borrow_mut(|slot| -> Result<String> {
        let w = slot
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("Нет сеанса Python"))?;
        let result = match op.as_str() {
            "circle" => {
                let (x, y, vx, vy, r, rgb): (f64, f64, f64, f64, f64, u32) =
                    serde_json::from_value(args)?;
                ensure!(
                    r > 0.
                        && rgb <= 0xffffff
                        && [x, y, vx, vy, r].iter().all(|n| (*n as f32).is_finite()),
                    "Проверьте параметры круга"
                );
                json!(w
                    .spawn(Body {
                        x,
                        y,
                        vx,
                        vy,
                        radius: r,
                        half_height: r,
                        angle: 0.,
                        box_shape: false,
                        rgb
                    })
                    .id()
                    .to_bits())
            }
            "position" => {
                let [id]: [u64; 1] = serde_json::from_value(args)?;
                let b = w
                    .get::<Body>(Entity::try_from_bits(id)?)
                    .ok_or_else(|| anyhow::anyhow!("Нет объекта"))?;
                json!([b.x, b.y])
            }
            "gravity" => {
                let [x, y]: [f32; 2] = serde_json::from_value(args)?;
                physics::scene_gravity(w, x.into(), y.into());
                Value::Null
            }
            "physics" => {
                let (id, dynamic): (u64, bool) = serde_json::from_value(args)?;
                physics::attach(w, id as i64, dynamic).map_err(|e| anyhow::anyhow!("{e}"))?;
                Value::Null
            }
            "step" => {
                let [dt]: [f64; 1] = serde_json::from_value(args)?;
                ensure!(dt >= 0. && dt - 1. / 60. != dt, "Недопустимый шаг");
                scene::advance(w, dt);
                Value::Null
            }
            "read_text" => {
                let [name]: [String; 1] = serde_json::from_value(args)?;
                let bytes = w.resource::<assets::Assets>().read(&name, 0, 1048577)?;
                ensure!(bytes.len() <= 1048576, "Ресурс больше 1 МиБ");
                Value::String(String::from_utf8(bytes)?)
            }
            _ => anyhow::bail!("Неизвестный метод Python"),
        };
        Ok(result.to_string())
    })
}

#[test]
fn session() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let call = |cmd: &str| crate::execute(dir.path(), "demo", cmd, "main.py", "");
    call("py")?;
    for cmd in ["run", "current"] {
        let start = call(cmd)?;
        ensure!(start.contains("base.circle"));
        let id = command(r#"["circle",[1,2,3,4,0.2,0]]"#)?;
        command(r#"["step",[2]]"#)?;
        assert_eq!(command(&format!(r#"["position",[{id}]]"#))?, "[7.0,10.0]");
        assert!(command(r#"["read_text",["../secret"]]"#).is_err());
        finish(false)?;
        assert!(!pending());
    }
    Ok(())
}
