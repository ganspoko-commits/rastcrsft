use bevy_ecs::prelude::*;
use std::sync::{Arc, Mutex};

pub type Shared = Arc<Mutex<World>>;

#[derive(Component)]
pub struct Body {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub radius: f64,
    pub rgb: u32,
    pub half_height: f64,
    pub angle: f64,
    pub box_shape: bool,
}

pub fn advance(world: &mut World, dt: f64) {
    for mut body in world
        .query_filtered::<&mut Body, Without<crate::physics::Physical>>()
        .iter_mut(world)
    {
        body.x += body.vx * dt;
        body.y += body.vy * dt;
    }
    crate::physics::advance(world, dt);
    crate::space::physics::advance(world, dt);
    crate::sprite::advance(world, dt);
}

pub fn bind(engine: &mut rhai::Engine, world: &Shared) {
    crate::physics::bind(engine, world);
    crate::sprite::bind(engine, world);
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
                half_height: 0.45,
                angle: 0.,
                box_shape: false,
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
                    half_height: radius,
                    angle: 0.,
                    box_shape: false,
                    rgb: color as u32,
                })
                .id()
                .to_bits() as i64)
        },
    );
    let w = world.clone();
    engine.register_fn(
        "rectangle",
        move |x: f64,
              y: f64,
              width: f64,
              height: f64,
              angle: f64,
              color: i64|
              -> Result<i64, Box<rhai::EvalAltResult>> {
            if ![x, y, width, height, angle]
                .iter()
                .all(|n| (*n as f32).is_finite())
                || width <= 0.
                || height <= 0.
                || !(0..=0xffffff).contains(&color)
            {
                return Err("Проверьте размер, координаты, угол и RGB".into());
            }
            Ok(w.lock()
                .unwrap()
                .spawn(Body {
                    x,
                    y,
                    vx: 0.,
                    vy: 0.,
                    radius: width / 2.,
                    half_height: height / 2.,
                    angle,
                    box_shape: true,
                    rgb: color as u32,
                })
                .id()
                .to_bits() as i64)
        },
    );
    let w = world.clone();
    engine.register_fn(
        "step",
        move |dt: f64| -> Result<(), Box<rhai::EvalAltResult>> {
            if !dt.is_finite() || dt < 0. || dt - 1. / 60. == dt {
                return Err("Недопустимый шаг времени".into());
            }
            advance(&mut w.lock().unwrap(), dt);
            if crate::STOP.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("Остановлено".into());
            }
            Ok(())
        },
    );
    for name in ["position", "position_y", "angle"] {
        let w = world.clone();
        engine.register_fn(
            name,
            move |id: i64| -> Result<f64, Box<rhai::EvalAltResult>> {
                let w = w.lock().unwrap();
                Entity::try_from_bits(id as u64)
                    .ok()
                    .and_then(|e| w.get::<Body>(e))
                    .map(|b| match name {
                        "position" => b.x,
                        "angle" => b.angle,
                        _ => b.y,
                    })
                    .ok_or_else(|| "Нет сущности".into())
            },
        );
    }
}

// One instance per visible shape. The array stays in Rust and is uploaded directly to the GPU.
#[cfg(any(target_os = "android", test))]
pub struct Batch {
    pub image: Option<Arc<image::RgbaImage>>,
    pub range: std::ops::Range<u32>,
}
#[cfg(any(target_os = "android", test))]
impl Batch {
    pub fn key(&self) -> usize {
        self.image
            .as_ref()
            .map_or(0, |img| Arc::as_ptr(img) as usize)
    }
}
#[cfg(any(target_os = "android", test))]
pub fn extract(
    w: &mut World,
    aspect: f32,
    span: f32,
    center: [f32; 2],
    out: &mut Vec<[f32; 14]>,
    batches: &mut Vec<Batch>,
) {
    batches.clear();
    out.clear();
    let sx = 2. / span;
    let sy = sx * aspect;
    let mut query = w.query::<(&Body, Option<&crate::sprite::Sprite>)>();
    let mut draw = |b: &Body, sprite: Option<&crate::sprite::Sprite>| {
        let x = (b.x as f32 - center[0]) * sx;
        let y = (b.y as f32 - center[1]) * sy;
        let (sin, cos) = (b.angle as f32).sin_cos();
        let rx = b.radius as f32;
        let ry = b.half_height as f32;
        let u = [rx * cos * sx, rx * sin * sy];
        let v = [-ry * sin * sx, ry * cos * sy];
        if x.abs() <= 1. + u[0].abs() + v[0].abs() && y.abs() <= 1. + u[1].abs() + v[1].abs() {
            let channel = |shift: u32| ((b.rgb >> shift) & 255) as f32 / 255.;
            let key = sprite.map_or(0, |s| Arc::as_ptr(&s.image) as usize);
            let start = out.len() as u32;
            if let Some(last) = batches.last_mut().filter(|last| last.key() == key) {
                last.range.end += 1;
            } else {
                batches.push(Batch {
                    image: sprite.map(|s| s.image.clone()),
                    range: start..start + 1,
                });
            }
            let uv = sprite.map_or([0., 0., 1., 1.], |s| s.uv());
            out.push([
                x,
                y,
                if sprite.is_some() {
                    2.
                } else if b.box_shape {
                    1.
                } else {
                    0.
                },
                u[0],
                u[1],
                v[0],
                v[1],
                channel(16),
                channel(8),
                channel(0),
                uv[0],
                uv[1],
                uv[2],
                uv[3],
            ]);
        }
    };
    if query.iter(w).any(|(_, s)| s.is_some()) {
        let mut ordered: Vec<_> = query.iter(w).collect();
        ordered.sort_by_key(|(_, s)| s.map_or(0, |s| s.layer));
        for (body, sprite) in ordered {
            draw(body, sprite)
        }
    } else {
        for (body, sprite) in query.iter(w) {
            draw(body, sprite)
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
        extract(&mut w, 2., 8., [0., 0.], &mut data, &mut vec![]);
        assert_eq!(
            data,
            vec![[0.5, 0., 0., 0.125, 0., 0., 0.25, 1., 0., 0., 0., 0., 1., 1.]]
        );
        advance(&mut w, 2.);
        extract(&mut w, 2., 8., [0., 0.], &mut data, &mut vec![]);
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
    extract(&mut world, 1.6, 24., [0., 0.], &mut data, &mut vec![]);
    assert_eq!(data.len(), 105);
    let initial = data.clone();
    advance(&mut world, 1. / 60.);
    extract(&mut world, 1.6, 24., [0., 0.], &mut data, &mut vec![]);
    assert!(data[0][0] > initial[0][0]);
    assert!(data[15][0] < initial[15][0]);
}
