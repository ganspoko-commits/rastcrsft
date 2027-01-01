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
    world.insert_non_send_resource(crate::field::Session::default());
    SESSION.set(Some(world));
    Ok(payload)
}
pub fn finish(commit: bool) -> Result<String> {
    let w = SESSION.take();
    if commit {
        ensure!(!STOP.load(Ordering::Relaxed), "Остановлено");
        let world = w.ok_or_else(|| anyhow::anyhow!("Нет сеанса Python"))?;
        let mut world = world;
        world.remove_non_send_resource::<crate::field::Session>();
        crate::game::publish(Arc::new(Mutex::new(world)), None);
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
            "sample_reset" => {
                w.non_send_resource::<crate::field::Session>().reset();
                Value::Null
            }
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

fn sample_field(name: &str, values: Vec<f32>, gain: f32) -> Result<Vec<f32>> {
    SESSION.with_borrow(|slot| {
        let w = slot
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Нет сеанса Python"))?;
        crate::sample::run(w.resource::<assets::Assets>(), name, values, gain)
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_rastcraft_base_PythonBridge_sampleField(
    mut env: jni::JNIEnv,
    _object: jni::objects::JObject,
    path: jni::objects::JString,
    values: jni::objects::JFloatArray,
    gain: f32,
    persist: jni::sys::jboolean,
) -> jni::sys::jfloatArray {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<_> {
        let name: String = env.get_string(&path)?.into();
        let size = env.get_array_length(&values)?;
        let mut data = vec![0.0; size as usize];
        env.get_float_array_region(&values, 0, &mut data)?;
        let output = if persist == 0 {
            sample_field(&name, data, gain)?
        } else {
            SESSION.with_borrow(|slot| {
                let w = slot
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("Нет сеанса Python"))?;
                crate::sample::session(
                    w.non_send_resource::<crate::field::Session>(),
                    w.resource::<assets::Assets>(),
                    &name,
                    data,
                    gain,
                )
            })?
        };
        let array = env.new_float_array(size)?;
        env.set_float_array_region(&array, 0, &output)?;
        Ok(array.into_raw())
    }))
    .unwrap_or_else(|_| Err(anyhow::anyhow!("Rust sample failed")));
    result.unwrap_or_else(|e| {
        if !env.exception_check().unwrap_or(true) {
            let _ = env.throw_new("java/lang/IllegalArgumentException", e.to_string());
        }
        std::ptr::null_mut()
    })
}

#[test]
fn same_sample_across_core_runtimes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let call = |cmd: &str, file: &str| crate::execute(dir.path(), "sample", cmd, file, "");
    call("py", "main.py")?;
    let root = dir.path().join("sample");
    let wasm = wat::parse_str(
        r#"(module
        (func (export "sample") (param i32 f32) (result f32)
         local.get 0 f32.convert_i32_s local.get 1 f32.add))"#,
    )?;
    std::fs::write(root.join("f.wasm"), wasm)?;
    std::fs::write(
        root.join("test.js"),
        r#"base.sample("f.wasm",[1,2,-3],2).join(",")"#,
    )?;
    std::fs::write(
        root.join("test.rhai"),
        r#"let v=sample("f.wasm",[1,2.0,-3],2); v[0]==2.0 && v[1]==6.0 && v[2]==-2.0"#,
    )?;
    assert_eq!(call("current", "test.js")?, "2,6,-2");
    assert_eq!(call("current", "test.rhai")?, "true");
    call("run", "main.py")?;
    assert_eq!(
        sample_field("f.wasm", vec![1., 2., -3.], 2.)?,
        vec![2., 6., -2.]
    );
    assert!(sample_field("../f.wasm", vec![1.], 1.).is_err());
    assert!(sample_field("f.wasm", vec![f32::NAN], 1.).is_err());
    std::fs::write(root.join("f.wasm"), [])?;
    assert!(sample_field("f.wasm", vec![1.], 1.).is_err());
    std::fs::write(root.join("f.wasm"), wat::parse_str("(module)")?)?;
    assert!(sample_field("f.wasm", vec![1.], 1.)
        .unwrap_err()
        .to_string()
        .contains("sample(i32"));
    finish(false)?;
    assert!(sample_field("f.wasm", vec![1.], 1.).is_err());
    Ok(())
}
