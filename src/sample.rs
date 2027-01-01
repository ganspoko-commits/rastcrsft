use crate::{assets::Assets, field, STOP};
use anyhow::{ensure, Result};

pub fn run(assets: &Assets, name: &str, data: Vec<f32>, gain: f32) -> Result<Vec<f32>> {
    ensure!(name.ends_with(".wasm"), "Expected a project .wasm file");
    let limit = 16 * 1024 * 1024;
    let code = assets.read(name, 0, limit + 1)?;
    ensure!(
        !code.is_empty() && code.len() <= limit,
        "{name}: expected 1 byte to 16 MiB"
    );
    field::transform(data, code, gain, &STOP).map_err(|e| anyhow::anyhow!("{name}: {e}"))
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
    engine.register_fn(
        "sample",
        move |name: &str,
              values: rhai::Array,
              gain: rhai::Dynamic|
              -> Result<rhai::Array, Box<rhai::EvalAltResult>> {
            let data = values.iter().map(number).collect::<Result<Vec<_>, _>>()?;
            Ok(run(&assets, name, data, number(&gain)?)
                .map_err(|e| Box::<rhai::EvalAltResult>::from(e.to_string()))?
                .into_iter()
                .map(|n| rhai::Dynamic::from_float(n.into()))
                .collect())
        },
    );
}
