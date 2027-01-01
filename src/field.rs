//! base.sample.v1. Shared implementation used by the core and GDExtension.
use std::sync::atomic::{AtomicBool, Ordering};
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimitsBuilder};

pub fn transform(
    mut data: Vec<f32>,
    wasm: Vec<u8>,
    gain: f32,
    cancel: &AtomicBool,
) -> Result<Vec<f32>, String> {
    let check = || {
        if cancel.load(Ordering::Relaxed) {
            Err("Cancelled".to_string())
        } else {
            Ok(())
        }
    };
    check()?;
    if !gain.is_finite() {
        return Err("gain must be finite".into());
    }
    if let Some(i) = data.iter().position(|v| !v.is_finite()) {
        return Err(format!("field[{i}] is not finite"));
    }
    if !wasm.is_empty() {
        let engine = Engine::new(Config::default().consume_fuel(true));
        let module = Module::new(&engine, &wasm[..]).map_err(|e| format!("WASM module: {e}"))?;
        check()?;
        let limits = StoreLimitsBuilder::new()
            .memory_size(64 << 20)
            .memories(1)
            .table_elements(65536)
            .tables(1)
            .build();
        let mut store = Store::new(&engine, limits);
        store.limiter(|s| s);
        store.set_fuel(50_000_000).map_err(|e| e.to_string())?;
        let instance = Linker::new(&engine)
            .instantiate(&mut store, &module)
            .and_then(|i| i.start(&mut store))
            .map_err(|e| e.to_string())?;
        let f = instance
            .get_typed_func::<(i32, f32), f32>(&store, "sample")
            .map_err(|e| format!("WASM sample(i32, f32) -> f32: {e}"))?;
        for (i, v) in data.iter_mut().enumerate() {
            check()?;
            *v = f
                .call(&mut store, (i as i32, *v))
                .map_err(|e| format!("WASM sample[{i}]: {e}"))?;
            if !v.is_finite() {
                return Err(format!("WASM sample[{i}] is not finite"));
            }
        }
    }
    for (i, v) in data.iter_mut().enumerate() {
        check()?;
        *v *= gain;
        if !v.is_finite() {
            return Err(format!("gain overflow at field[{i}]"));
        }
    }
    Ok(data)
}
