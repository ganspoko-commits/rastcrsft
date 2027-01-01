mod mesh;
use godot::prelude::*;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    thread::{Builder, JoinHandle},
};
#[path = "../../src/field.rs"]
mod field;
use field::transform;
struct Extension;
#[gdextension]
unsafe impl ExtensionLibrary for Extension {
    fn on_level_deinit(level: InitLevel) {
        if level == InitLevel::Scene {
            shutdown();
        }
    }
}

struct Job<T = Vec<f32>> {
    cancel: Arc<AtomicBool>,
    result: Arc<OnceLock<Result<T, String>>>,
}
impl<T> Drop for Job<T> {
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
    spawn("base-field", move |flag| transform(data, code, gain, flag))
}
fn spawn<T: Send + Sync + 'static>(
    name: &str,
    compute: impl FnOnce(&AtomicBool) -> Result<T, String> + Send + std::panic::UnwindSafe + 'static,
) -> Result<Job<T>, String> {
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
        .name(name.into())
        .spawn(move || {
            let answer = std::panic::catch_unwind(|| compute(&flag))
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
    session: field::Session,
    persistent: bool,
    geometry: Option<Job<mesh::Geometry>>,
    error: GString,
}

#[godot_api]
impl BaseRust {
    #[func]
    fn submit(&mut self, field: PackedFloat32Array, wasm: PackedByteArray, gain: f32) -> bool {
        if self.task.is_some() || self.geometry.is_some() {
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
    fn submit_session(
        &mut self,
        data: PackedFloat32Array,
        code: PackedByteArray,
        gain: f32,
    ) -> bool {
        if self.task.is_some() || self.geometry.is_some() {
            return false;
        }
        let vm = self.session.clone();
        let data = data.to_vec();
        let code = code.to_vec();
        self.error = GString::new();
        match spawn("base-session", move |flag| {
            vm.process(data, &code, gain, flag)
        }) {
            Ok(job) => {
                self.task = Some(job);
                self.persistent = true;
                true
            }
            Err(e) => {
                self.error = e.into();
                false
            }
        }
    }
    #[func]
    fn sample_reset(&mut self) -> bool {
        if self.persistent {
            return false;
        }
        self.session = field::Session::default();
        true
    }
    #[func]
    fn submit_mesh(&mut self, vertices: PackedVector3Array, indices: PackedInt32Array) -> bool {
        if self.task.is_some() || self.geometry.is_some() {
            return false;
        }
        let points = vertices.to_vec();
        let triangles = indices.to_vec();
        self.error = GString::new();
        match spawn("base-mesh", move |flag| {
            mesh::analyze(&points, &triangles, flag)
        }) {
            Ok(job) => {
                self.geometry = Some(job);
                true
            }
            Err(e) => {
                self.error = e.into();
                false
            }
        }
    }

    #[func]
    fn take_mesh(&mut self) -> Dictionary {
        let mut out = Dictionary::new();
        if !self.ready() {
            return out;
        }
        let Some(job) = self.geometry.take() else {
            return out;
        };
        match job.result.get() {
            Some(Ok(g)) => {
                out.set("normals", PackedVector3Array::from(g.normals.as_slice()));
                out.set("min", g.min);
                out.set("max", g.max);
                out.set("area", g.area);
                out.set("triangles", g.triangles as i64);
                out.set("degenerate", g.degenerate as i64);
            }
            Some(Err(message)) => {
                self.error = message.as_str().into();
                godot_error!("BaseRust::take_mesh: {}", message);
            }
            None => {}
        }
        out
    }

    #[func]
    fn cancel(&mut self) -> bool {
        if self.task.take().is_none() && self.geometry.take().is_none() {
            return false;
        }
        if self.persistent {
            self.persistent = false;
            self.session = field::Session::default();
        }
        self.error = "Cancelled".into();
        true
    }
    #[func]
    fn ready(&self) -> bool {
        self.geometry
            .as_ref()
            .is_some_and(|job| job.result.get().is_some())
            || self
                .task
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
        self.persistent = false;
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
    #[test]
    #[ignore = "requires BASE_FIELD_ARTIFACT from the module build"]
    fn field_artifact() {
        let code = std::fs::read(std::env::var("BASE_FIELD_ARTIFACT").unwrap()).unwrap();
        assert!(!code.is_empty());
        let result = transform(vec![0.0, 1.0], code, 1.0, &AtomicBool::new(false)).unwrap();
        assert_eq!(result.len(), 2);
    }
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
