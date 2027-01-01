use crate::{assets::Assets, field, STOP};
use anyhow::{ensure, Result};

pub fn run(assets: &Assets, name: &str, data: Vec<f32>, gain: f32) -> Result<Vec<f32>> {
    field::transform(data, read(assets, name)?, gain, &STOP)
        .map_err(|e| anyhow::anyhow!("{name}: {e}"))
}
pub fn session(
    vm: &field::Session,
    assets: &Assets,
    name: &str,
    data: Vec<f32>,
    gain: f32,
) -> Result<Vec<f32>> {
    let code = if name.is_empty() {
        Vec::new()
    } else {
        read(assets, name)?
    };
    vm.process(data, &code, gain, &STOP)
        .map_err(|e| anyhow::anyhow!("sample_session {name}: {e}"))
}
fn read(assets: &Assets, name: &str) -> Result<Vec<u8>> {
    ensure!(name.ends_with(".wasm"), "Expected a project .wasm file");
    let limit = 16 * 1024 * 1024;
    let code = assets.read(name, 0, limit + 1)?;
    ensure!(
        !code.is_empty() && code.len() <= limit,
        "{name}: expected 1 byte to 16 MiB"
    );
    Ok(code)
}

fn number(v: &rhai::Dynamic) -> Result<f32, Box<rhai::EvalAltResult>> {
    if let Ok(n) = v.as_int() {
        return Ok(n as f32);
    }
    v.as_float()
        .map(|n| n as f32)
        .map_err(|_| "Expected a number".into())
}

pub fn bind(engine: &mut rhai::Engine, assets: Assets) {
    let vm = field::Session::default();
    let reset = vm.clone();
    engine.register_fn("sample_reset", move || reset.reset());
    for name in ["sample", "sample_session"] {
        let persistent = name == "sample_session";
        let vm = vm.clone();
        let assets = assets.clone();
        engine.register_fn(
            name,
            move |name: &str,
                  values: rhai::Array,
                  gain: rhai::Dynamic|
                  -> Result<rhai::Array, Box<rhai::EvalAltResult>> {
                let data = values.iter().map(number).collect::<Result<Vec<_>, _>>()?;
                let g = number(&gain)?;
                let result = if persistent {
                    session(&vm, &assets, name, data, g)
                } else {
                    run(&assets, name, data, g)
                };
                Ok(result
                    .map_err(|e| Box::<rhai::EvalAltResult>::from(e.to_string()))?
                    .into_iter()
                    .map(|n| rhai::Dynamic::from_float(n.into()))
                    .collect())
            },
        );
    }
}

#[test]
fn session_lifetime_and_isolation() {
    use std::sync::atomic::AtomicBool;
    let code = wat::parse_str(include_str!("../examples/session/counter.wat")).unwrap();
    let vm = field::Session::default();
    let other = field::Session::default();
    let flag = AtomicBool::new(false);
    assert_eq!(
        vm.process(vec![0., 0.], &code, 1., &flag).unwrap(),
        [1., 2.]
    );
    assert!(other.process(vec![0.], &[], 1., &flag).is_err());
    assert_eq!(vm.process(vec![0.], &[], 1., &flag).unwrap(), [3.]);
    assert_eq!(vm.process(vec![0.], &code, 1., &flag).unwrap(), [1.]);
    assert!(vm.process(vec![0.], &[], f32::MAX, &flag).is_err());
    assert!(vm.process(vec![0.], &[], 1., &flag).is_err());
    vm.process(vec![0.], &code, 1., &flag).unwrap();
    vm.reset();
    assert!(vm.process(vec![0.], &[], 1., &flag).is_err());
}
