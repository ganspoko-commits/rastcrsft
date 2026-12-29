use bevy_ecs::prelude::*;
use std::sync::{Arc, Mutex};

pub type Shared = Arc<Mutex<World>>;
pub static ACTIVE: Mutex<Option<Shared>> = Mutex::new(None);

#[derive(Component)]
pub struct Body {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub radius: f64,
    pub rgb: u32,
}

pub fn advance(world: &mut World, dt: f64) {
    for mut body in world.query::<&mut Body>().iter_mut(world) {
        body.x += body.vx * dt;
        body.y += body.vy * dt;
    }
}

pub fn bind(engine: &mut rhai::Engine, world: &Shared) {
    let w = world.clone();
    engine.register_fn("create_body", move |x: f64, vx: f64| {
        w.lock()
            .unwrap()
            .spawn(Body {
                x,
                y: 0.,
                vx,
                vy: 0.,
                radius: 0.45,
                rgb: 0x50e4ba,
            })
            .id()
            .to_bits() as i64
    });
    let w = world.clone();
    engine.register_fn(
        "circle",
        move |x: f64,
              y: f64,
              vx: f64,
              vy: f64,
              radius: f64,
              color: i64|
              -> Result<i64, Box<rhai::EvalAltResult>> {
            if ![x, y, vx, vy, radius].iter().all(|n| n.is_finite())
                || radius <= 0.
                || !(0..=0xffffff).contains(&color)
            {
                return Err("Проверьте координаты, радиус и цвет RGB".into());
            }
            Ok(w.lock()
                .unwrap()
                .spawn(Body {
                    x,
                    y,
                    vx,
                    vy,
                    radius,
                    rgb: color as u32,
                })
                .id()
                .to_bits() as i64)
        },
    );
    let w = world.clone();
    engine.register_fn("step", move |dt: f64| advance(&mut w.lock().unwrap(), dt));
    for name in ["position", "position_y"] {
        let w = world.clone();
        engine.register_fn(
            name,
            move |id: i64| -> Result<f64, Box<rhai::EvalAltResult>> {
                let w = w.lock().unwrap();
                Entity::try_from_bits(id as u64)
                    .ok()
                    .and_then(|e| w.get::<Body>(e))
                    .map(|b| if name == "position" { b.x } else { b.y })
                    .ok_or_else(|| "Нет сущности".into())
            },
        );
    }
}

// One instance per visible circle. The array stays in Rust and is uploaded directly to the GPU.
#[cfg(any(target_os = "android", test))]
pub fn extract(w: &mut World, aspect: f32, span: f32, out: &mut Vec<[f32; 7]>) {
    out.clear();
    let sx = 2. / span;
    let sy = sx * aspect;
    for b in w.query::<&Body>().iter(w) {
        let x = b.x as f32 * sx;
        let y = b.y as f32 * sy;
        let rx = b.radius as f32 * sx;
        let ry = b.radius as f32 * sy;
        if x.abs() <= 1. + rx && y.abs() <= 1. + ry {
            let channel = |shift: u32| ((b.rgb >> shift) & 255) as f32 / 255.;
            out.push([x, y, rx, ry, channel(16), channel(8), channel(0)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_axes_and_culling() {
        let w = Arc::new(Mutex::new(World::new()));
        let mut engine = rhai::Engine::new();
        bind(&mut engine, &w);
        let y = engine
            .eval::<f64>("let id=circle(0.0,1.0,2.0,-1.0,0.5,0xff0000); step(1.0); position_y(id)")
            .unwrap();
        assert_eq!(y, 0.);
        assert!(engine.run("circle(0.0,0.0,0.0,0.0,-1.0,0)").is_err());
        let mut w = w.lock().unwrap();
        let mut data = vec![];
        extract(&mut w, 2., 8., &mut data);
        assert_eq!(data, vec![[0.5, 0., 0.125, 0.25, 1., 0., 0.]]);
        advance(&mut w, 2.);
        extract(&mut w, 2., 8., &mut data);
        assert!(data.is_empty());
    }
    #[test]
    fn shader() {
        use naga::valid::*;
        let module = naga::front::wgsl::parse_str(include_str!("preview.wgsl")).unwrap();
        Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap();
    }
}

#[test]
fn flow_example() {
    let world = Arc::new(Mutex::new(World::new()));
    let mut engine = rhai::Engine::new();
    bind(&mut engine, &world);
    engine
        .run(include_str!("../examples/flow/main.rhai"))
        .unwrap();
    let mut world = world.lock().unwrap();
    let mut data = vec![];
    extract(&mut world, 1.6, 24., &mut data);
    assert_eq!(data.len(), 105);
    let initial = data.clone();
    advance(&mut world, 1. / 60.);
    extract(&mut world, 1.6, 24., &mut data);
    assert!(data[0][0] > initial[0][0]);
    assert!(data[15][0] < initial[15][0]);
}
