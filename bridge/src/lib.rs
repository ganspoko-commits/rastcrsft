use godot::prelude::*;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    thread::{Builder, JoinHandle},
};
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimitsBuilder};
struct Extension;
#[gdextension]
unsafe impl ExtensionLibrary for Extension {
    fn on_level_deinit(level: InitLevel) {
        if level == InitLevel::Scene {
            shutdown();
        }
    }
}

type Output = Result<Vec<f32>, String>;
struct Job {
    cancel: Arc<AtomicBool>,
    result: Arc<OnceLock<Output>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

// The renderer never joins a running job. Drain threads before unloading the extension.
static WORKERS: Mutex<Vec<(Arc<AtomicBool>, JoinHandle<()>)>> = Mutex::new(Vec::new());
fn shutdown() {
    let workers = std::mem::take(&mut *WORKERS.lock().unwrap_or_else(|e| e.into_inner()));
    for (flag, _) in &workers {
        flag.store(true, Ordering::Relaxed);
    }
    for (_, worker) in workers {
        let _ = worker.join();
    }
}
fn start(data: Vec<f32>, code: Vec<u8>, gain: f32) -> Result<Job, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    let result = Arc::new(OnceLock::new());
    let job = Job {
        cancel: cancel.clone(),
        result: result.clone(),
    };
    let flag = cancel.clone();
    let mut workers = WORKERS.lock().unwrap_or_else(|e| e.into_inner());
    workers.retain(|(_, handle)| !handle.is_finished());
    let worker = Builder::new()
        .name("base-field".into())
        .spawn(move || {
            let answer = std::panic::catch_unwind(|| transform(data, code, gain, &flag))
                .unwrap_or_else(|_| Err("Rust worker failed".into()));
            let _ = result.set(answer);
        })
        .map_err(|e| format!("Cannot start Rust worker: {e}"))?;
    workers.push((cancel, worker));
    Ok(job)
}

#[derive(GodotClass)]
#[class(base=RefCounted,init)]
struct BaseRust {
    task: Option<Job>,
    error: GString,
}

fn transform(mut data: Vec<f32>, wasm: Vec<u8>, gain: f32, cancel: &AtomicBool) -> Output {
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
#[godot_api]
impl BaseRust {
    #[func]
    fn submit(&mut self, field: PackedFloat32Array, wasm: PackedByteArray, gain: f32) -> bool {
        if self.task.is_some() {
            return false;
        }
        let data = field.to_vec();
        let code = wasm.to_vec();
        self.error = GString::new();
        match start(data, code, gain) {
            Ok(job) => {
                self.task = Some(job);
                true
            }
            Err(message) => {
                self.error = message.into();
                false
            }
        }
    }
    #[func]
    fn cancel(&mut self) -> bool {
        if self.task.take().is_none() {
            return false;
        }
        self.error = "Cancelled".into();
        true
    }
    #[func]
    fn ready(&self) -> bool {
        self.task
            .as_ref()
            .is_some_and(|job| job.result.get().is_some())
    }
    #[func]
    fn take(&mut self) -> PackedFloat32Array {
        if !self.ready() {
            return PackedFloat32Array::new();
        }
        let Some(job) = self.task.take() else {
            return PackedFloat32Array::new();
        };
        match job.result.get() {
            Some(Ok(v)) => PackedFloat32Array::from(v.as_slice()),
            Some(Err(message)) => {
                self.error = message.as_str().into();
                godot_error!("BaseRust::take: {}", message);
                PackedFloat32Array::new()
            }
            None => PackedFloat32Array::new(),
        }
    }
    #[func]
    fn last_error(&self) -> GString {
        self.error.clone()
    }
    #[func(gd_self)]
    fn chunk(
        _this: Gd<Self>,
        vertices: PackedVector3Array,
        indices: PackedInt32Array,
        materials: PackedByteArray,
        callback: Callable,
    ) {
        callback.call(&[
            vertices.to_variant(),
            indices.to_variant(),
            materials.to_variant(),
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_nonfinite_values() {
        for (sample, gain) in [(1.0, f32::NAN), (f32::INFINITY, 0.0), (f32::MAX, 2.)] {
            assert!(transform(vec![sample], vec![], gain, &AtomicBool::new(false)).is_err());
        }
    }

    #[test]
    fn wasm_errors_are_actionable() {
        let flag = AtomicBool::new(false);
        assert!(transform(vec![1.], vec![1, 2], 1., &flag)
            .unwrap_err()
            .contains("WASM module"));
        assert!(transform(vec![1.], b"\0asm\x01\0\0\0".to_vec(), 1., &flag)
            .unwrap_err()
            .contains("sample(i32"));
    }
    #[test]
    fn cancellation_and_reuse() {
        assert_eq!(
            transform(vec![2.], vec![], 3., &AtomicBool::new(true)).unwrap_err(),
            "Cancelled"
        );
        let job = start(vec![1.], vec![], 1.).unwrap();
        let flag = job.cancel.clone();
        drop(job);
        assert!(flag.load(Ordering::Relaxed));
        let next = start(vec![2.], vec![], 3.).unwrap();
        for _ in 0..200 {
            if next.result.get().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(next.result.get(), Some(&Ok(vec![6.])));
        shutdown();
    }
}
