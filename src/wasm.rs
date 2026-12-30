//! Wasmi ABI v1. No WASI, filesystem or Java imports.
use crate::{scene::Body, STOP};
use anyhow::{anyhow, ensure, Result};
use bevy_ecs::world::World;
use std::{path::Path, sync::atomic::Ordering};
use wasmi::{
    core::ValType, Caller, Config, Engine, Instance, Linker, Module, ResumableCall, Store,
    StoreLimits, StoreLimitsBuilder, Val,
};

struct Host {
    limits: StoreLimits,
    log: String,
    world: Option<World>,
}
pub struct Vm {
    store: Store<Host>,
    instance: Instance,
}

pub fn read(path: &Path) -> Result<Vec<u8>> {
    let file = std::fs::File::open(path)?;
    ensure!(
        file.metadata()?.len() <= 16 * 1024 * 1024,
        "Файл WASM превышает бюджет загрузки 16 МиБ"
    );
    let bytes = std::fs::read(path)?;
    match path.extension().and_then(|s| s.to_str()) {
        Some("wat") => Ok(wat::parse_bytes(&bytes)?.into_owned()),
        Some("wasm") => Ok(bytes),
        _ => anyhow::bail!("Нужен файл .wasm или .wat"),
    }
}
impl Vm {
    pub fn new(code: &[u8], log: bool, world: Option<World>) -> Result<Self> {
        let mut cfg = Config::default();
        cfg.consume_fuel(true);
        let engine = Engine::new(&cfg);
        let module = Module::new(&engine, code)?;
        let mut linker = Linker::<Host>::new(&engine);
        if log {
            linker.func_wrap("base", "print", |mut c: Caller<'_, Host>, n: i32| {
                let text = &mut c.data_mut().log;
                if text.len() < 65536 {
                    text.push_str(&format!("{n}\n"))
                }
            })?;
        }
        if world.is_some() {
            linker.func_wrap(
                "base",
                "circle",
                |mut c: Caller<'_, Host>,
                 x: i32,
                 y: i32,
                 r: i32,
                 rgb: i32|
                 -> Result<i64, wasmi::Error> {
                    if r <= 0 || !(0..=0xffffff).contains(&rgb) {
                        return Err(wasmi::Error::new("Проверьте радиус и цвет"));
                    }
                    let fuel = c.get_fuel()?.saturating_sub(1000);
                    c.set_fuel(fuel)?;
                    let w = c.data_mut().world.as_mut().unwrap();
                    let radius = r as f64 / 100.;
                    Ok(w.spawn(Body {
                        x: x as f64 / 100.,
                        y: y as f64 / 100.,
                        vx: 0.,
                        vy: 0.,
                        radius,
                        half_height: radius,
                        box_shape: false,
                        angle: 0.,
                        rgb: rgb as u32,
                    })
                    .id()
                    .to_bits() as i64)
                },
            )?;
        }
        let limits = StoreLimitsBuilder::new()
            .memory_size(32 * 1024 * 1024)
            .memories(1)
            .tables(1)
            .table_elements(65536)
            .instances(1)
            .trap_on_grow_failure(true)
            .build();
        let mut store = Store::new(
            &engine,
            Host {
                limits,
                log: String::new(),
                world,
            },
        );
        store.limiter(|host| &mut host.limits);
        store.set_fuel(10_000_000)?;
        let instance = linker
            .instantiate(&mut store, &module)?
            .ensure_no_start(&mut store)?;
        Ok(Self { instance, store })
    }
    pub fn signature(&self, name: &str) -> Result<usize> {
        let f = self
            .instance
            .get_func(&self.store, name)
            .ok_or_else(|| anyhow!("Нет экспорта {name}"))?;
        let ty = f.ty(&self.store);
        ensure!(
            ty.params().iter().all(|v| *v == ValType::I32) && ty.results() == [ValType::I32],
            "Экспорт {name} должен принимать i32 и возвращать один i32"
        );
        Ok(ty.params().len())
    }
    pub fn call(&mut self, name: &str, args: &[i32]) -> Result<i32> {
        let count = self.signature(name)?;
        ensure!(args.len() == count, "{name} ожидает аргументов: {count}");
        let f = self.instance.get_func(&self.store, name).unwrap();
        let inputs: Vec<_> = args.iter().copied().map(Val::I32).collect();
        let mut outputs = [Val::I32(0)];
        let mut remaining = 50_000_000u64;
        let mut next = 100_000;
        let mut state = None;
        loop {
            ensure!(!STOP.load(Ordering::Relaxed), "Остановлено");
            let chunk = next.min(remaining);
            ensure!(chunk > 0, "Исчерпан бюджет Wasm");
            remaining -= chunk;
            self.store.set_fuel(chunk)?;
            let result = match state.take() {
                None => f.call_resumable(&mut self.store, &inputs, &mut outputs)?,
                Some(ResumableCall::OutOfFuel(call)) => {
                    call.resume(&mut self.store, &mut outputs)?
                }
                _ => unreachable!(),
            };
            match result {
                ResumableCall::Finished => return Ok(outputs[0].i32().unwrap()),
                ResumableCall::HostTrap(e) => return Err(e.into_host_error().into()),
                ResumableCall::OutOfFuel(ref e) => {
                    next = e.required_fuel().max(100_000);
                    state = Some(result);
                }
            }
        }
    }
    pub fn output(&self, value: i32) -> String {
        format!("{}{value}", self.store.data().log)
    }
}
pub fn project(code: &[u8], world: World, entry: &str, args: &[i32]) -> Result<String> {
    let mut vm = Vm::new(code, true, Some(world))?;
    let result = vm.call(entry, args)?;
    let world = vm.store.data_mut().world.take().unwrap();
    *crate::scene::ACTIVE.lock().unwrap() = Some(std::sync::Arc::new(std::sync::Mutex::new(world)));
    Ok(vm.output(result))
}
