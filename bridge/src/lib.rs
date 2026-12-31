use godot::prelude::*;
use std::thread::{spawn, JoinHandle};
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimitsBuilder};
struct Extension;
#[gdextension]
unsafe impl ExtensionLibrary for Extension {}

#[derive(GodotClass)]
#[class(base=RefCounted,init)]
struct BaseRust {
    task: Option<JoinHandle<Result<Vec<f32>, String>>>,
    error: GString,
}

fn transform(mut data: Vec<f32>, wasm: Vec<u8>, gain: f32) -> Result<Vec<f32>, String> {
    if !wasm.is_empty() {
        let engine = Engine::new(Config::default().consume_fuel(true));
        let module = Module::new(&engine, &wasm[..]).map_err(|e| e.to_string())?;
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
            .map_err(|e| e.to_string())?;
        for (i, v) in data.iter_mut().enumerate() {
            *v = f
                .call(&mut store, (i as i32, *v))
                .map_err(|e| e.to_string())?;
            if !v.is_finite() {
                return Err("non-finite sample".into());
            }
        }
    }
    for v in &mut data {
        *v *= gain;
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
        self.task = Some(spawn(move || transform(data, code, gain)));
        true
    }
    #[func]
    fn ready(&self) -> bool {
        self.task.as_ref().is_some_and(|t| t.is_finished())
    }
    #[func]
    fn take(&mut self) -> PackedFloat32Array {
        if self.ready() {
            match self
                .task
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("worker failed".into()))
            {
                Ok(v) => return PackedFloat32Array::from(v.as_slice()),
                Err(e) => {
                    godot_error!("BaseRust::take {}:{}: {}", file!(), line!(), e);
                    self.error = e.into();
                }
            }
        }
        PackedFloat32Array::new()
    }
    #[func]
    fn last_error(&self) -> GString {
        self.error.clone()
    }
    #[func]
    fn chunk(
        &self,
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
