//! Shared sample ABI. A slot belongs to a single interpreter or BaseRust object.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder, TypedFunc};

struct Instance {
    store: Store<StoreLimits>,
    sample: TypedFunc<(i32, f32), f32>,
}

#[derive(Default, Clone)]
pub struct Session(Arc<Mutex<Option<Instance>>>);

impl Session {
    pub fn reset(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take();
    }

    pub fn process(
        &self,
        mut data: Vec<f32>,
        code: &[u8],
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
        validate(&data, gain)?;
        let mut slot = self.0.lock().map_err(|_| "Session failed")?;
        // Never publish partial state after a trap, cancellation or numeric overflow.
        let mut vm = if code.is_empty() {
            let mut active = slot.take().ok_or("No active sample session")?;
            active
                .store
                .set_fuel(50_000_000)
                .map_err(|e| e.to_string())?;
            active
        } else {
            slot.take();
            let engine = Engine::new(Config::default().consume_fuel(true));
            let module = Module::new(&engine, code).map_err(|e| format!("WASM module: {e}"))?;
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
            let sample = instance
                .get_typed_func::<(i32, f32), f32>(&store, "sample")
                .map_err(|e| format!("WASM sample(i32, f32) -> f32: {e}"))?;
            Instance { store, sample }
        };
        for (i, v) in data.iter_mut().enumerate() {
            check()?;
            *v = vm
                .sample
                .call(&mut vm.store, (i as i32, *v))
                .map_err(|e| format!("WASM sample[{i}]: {e}"))?;
            if !v.is_finite() {
                return Err(format!("WASM sample[{i}] is not finite"));
            }
        }
        scale(&mut data, gain, cancel)?;
        *slot = Some(vm);
        Ok(data)
    }
}
fn validate(data: &[f32], gain: f32) -> Result<(), String> {
    if !gain.is_finite() {
        return Err("gain must be finite".into());
    }
    if let Some(i) = data.iter().position(|v| !v.is_finite()) {
        return Err(format!("field[{i}] is not finite"));
    }
    Ok(())
}
fn scale(data: &mut [f32], gain: f32, cancel: &AtomicBool) -> Result<(), String> {
    for (i, v) in data.iter_mut().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        *v *= gain;
        if !v.is_finite() {
            return Err(format!("gain overflow at field[{i}]"));
        }
    }
    Ok(())
}
pub fn transform(
    mut data: Vec<f32>,
    wasm: Vec<u8>,
    gain: f32,
    cancel: &AtomicBool,
) -> Result<Vec<f32>, String> {
    if !wasm.is_empty() {
        return Session::default().process(data, &wasm, gain, cancel);
    }
    validate(&data, gain)?;
    scale(&mut data, gain, cancel)?;
    Ok(data)
}
