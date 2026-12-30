//! Project-owned spatial components. No renderer or Android handles in the ECS.
use crate::scene::Shared;
use bevy_ecs::prelude::*;
use glam::{Mat4, Quat, Vec3};
use parry3d::shape::{Ball, Cone, Cuboid, Cylinder};
use rapier3d::parry as parry3d;
use std::sync::{Arc, OnceLock};

pub(crate) mod physics;
type Script<T> = Result<T, Box<rhai::EvalAltResult>>;
pub type Geometry = Arc<Vec<[f32; 6]>>;

#[derive(Resource, Clone)]
pub struct View {
    eye: Vec3,
    target: Vec3,
    fov: f32,
    light: Vec3,
    ambient: f32,
}
impl Default for View {
    fn default() -> Self {
        Self {
            eye: Vec3::new(5., 4., 8.),
            target: Vec3::ZERO,
            fov: 55.,
            light: Vec3::new(-3., 6., 4.).normalize(),
            ambient: 0.22,
        }
    }
}
impl View {
    pub fn uniforms(&self, aspect: f32) -> [[f32; 4]; 5] {
        let projection = Mat4::perspective_rh(self.fov.to_radians(), aspect, 0.05, 2000.);
        let view = Mat4::look_at_rh(self.eye, self.target, Vec3::Y);
        let [a, b, c, d] = (projection * view).to_cols_array_2d();
        [a, b, c, d, self.light.extend(self.ambient).to_array()]
    }
}
#[derive(Copy, Clone)]
enum Form {
    Box,
    Sphere,
    Cylinder,
    Cone,
    Mesh,
}

#[derive(Component)]
struct Object {
    form: Form,
    mesh: Geometry,
    pos: Vec3,
    size: Vec3,
    rotation: Quat,
    color: Vec3,
}

fn triangle(data: &mut Vec<[f32; 6]>, p: [Vec3; 3], smooth: bool) -> Script<()> {
    let n = (p[1] - p[0])
        .cross(p[2] - p[0])
        .try_normalize()
        .ok_or("Вырожденный треугольник")?;
    for v in p {
        let normal = if smooth { v.normalize() } else { n };
        data.push([v.x, v.y, v.z, normal.x, normal.y, normal.z]);
    }
    Ok(())
}

fn primitive(name: &str) -> Script<(Form, Geometry)> {
    static MESHES: [OnceLock<Geometry>; 4] = [const { OnceLock::new() }; 4];
    let form = match name {
        "box" => Form::Box,
        "sphere" => Form::Sphere,
        "cylinder" => Form::Cylinder,
        "cone" => Form::Cone,
        _ => return Err("Нужен box, sphere, cylinder или cone".into()),
    };
    let index = form as usize;
    let slot = &MESHES[index];
    if let Some(mesh) = slot.get() {
        return Ok((form, mesh.clone()));
    }
    let (vertices, faces) = match index {
        0 => Cuboid::new(parry3d::na::Vector3::repeat(0.5)).to_trimesh(),
        1 => Ball::new(0.5).to_trimesh(32, 16),
        2 => Cylinder::new(0.5, 0.5).to_trimesh(32),
        _ => Cone::new(0.5, 0.5).to_trimesh(32),
    };
    let mut data = Vec::with_capacity(faces.len() * 3);
    for face in faces {
        let p = face.map(|i| {
            let v = vertices[i as usize];
            Vec3::new(v.x, v.y, v.z)
        });
        triangle(&mut data, p, index == 1)?;
    }
    Ok((form, slot.get_or_init(|| Arc::new(data)).clone()))
}
fn vector(x: f64, y: f64, z: f64) -> Script<Vec3> {
    let p = Vec3::new(x as f32, y as f32, z as f32);
    if !p.is_finite() {
        return Err("Недопустимый вектор".into());
    }
    Ok(p)
}
fn rgb(c: i64) -> Script<Vec3> {
    if !(0..=0xffffff).contains(&c) {
        return Err("Недопустимый RGB".into());
    }
    Ok(Vec3::new((c >> 16) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32) / 255.)
}
fn spawn(shared: &Shared, (form, mesh): (Form, Geometry), color: i64) -> Script<i64> {
    let object = Object {
        form,
        mesh,
        color: rgb(color)?,
        pos: Vec3::ZERO,
        size: Vec3::ONE,
        rotation: Quat::IDENTITY,
    };
    let mut w = shared.lock().unwrap();
    w.init_resource::<View>();
    Ok(w.spawn(object).id().to_bits() as i64)
}
fn entity(id: i64) -> Script<Entity> {
    Entity::try_from_bits(id as u64).map_err(|_| "Неверный ID".into())
}

pub fn bind(engine: &mut rhai::Engine, world: &Shared) {
    physics::bind(engine, world);
    let w = world.clone();
    engine.register_fn("shape3d", move |name: &str, c: i64| {
        spawn(&w, primitive(name)?, c)
    });
    let w = world.clone();
    engine.register_fn(
        "mesh3d",
        move |coords: rhai::Array, c: i64| -> Script<i64> {
            if coords.is_empty() || coords.len() % 9 != 0 {
                return Err("Нужно 9 координат на треугольник".into());
            }
            let mut data = vec![];
            for points in coords.chunks_exact(9) {
                let mut xyz = [Vec3::ZERO; 3];
                for (p, values) in xyz.iter_mut().zip(points.chunks_exact(3)) {
                    let f = |i: usize| {
                        values[i]
                            .as_float()
                            .map_err(|_| "Нужны вещественные координаты")
                    };
                    *p = vector(f(0)?, f(1)?, f(2)?)?;
                }
                triangle(&mut data, xyz, false)?;
            }
            spawn(&w, (Form::Mesh, Arc::new(data)), c)
        },
    );
    for name in ["move3d", "scale3d", "rotate3d"] {
        let w = world.clone();
        engine.register_fn(name, move |id: i64, x: f64, y: f64, z: f64| -> Script<()> {
            let v = vector(x, y, z)?;
            let mut w = w.lock().unwrap();
            let e = entity(id)?;
            let previous = w.get::<Object>(e).ok_or("Нет объекта 3D")?.size;
            let mut obj = w.get_mut::<Object>(e).unwrap();
            match name {
                "move3d" => obj.pos = v,
                "scale3d" => {
                    if v.min_element() <= 0. || !v.recip().is_finite() {
                        return Err("Размеры должны быть положительными".into());
                    }
                    obj.size = v;
                }
                _ => obj.rotation = Quat::from_euler(glam::EulerRot::XYZ, v.x, v.y, v.z),
            }
            if let Err(err) = physics::transform(&mut w, e, name == "scale3d") {
                w.get_mut::<Object>(e).unwrap().size = previous;
                return Err(err);
            }
            Ok(())
        });
    }
    let w = world.clone();
    engine.register_fn("color3d", move |id: i64, c: i64| -> Script<()> {
        w.lock()
            .unwrap()
            .get_mut::<Object>(entity(id)?)
            .ok_or("Нет объекта 3D")?
            .color = rgb(c)?;
        Ok(())
    });
    let w = world.clone();
    engine.register_fn("remove3d", move |id: i64| -> Script<()> {
        let mut w = w.lock().unwrap();
        let e = entity(id)?;
        w.get::<Object>(e).ok_or("Нет объекта 3D")?;
        physics::remove(&mut w, e);
        w.despawn(e);
        Ok(())
    });
    let w = world.clone();
    engine.register_fn(
        "camera3d",
        move |x: f64, y: f64, z: f64, tx: f64, ty: f64, tz: f64, fov: f64| -> Script<()> {
            let eye = vector(x, y, z)?;
            let target = vector(tx, ty, tz)?;
            if !(fov > 0. && fov < 180.)
                || !(target - eye)
                    .normalize()
                    .cross(Vec3::Y)
                    .length()
                    .is_normal()
                || !Mat4::perspective_rh((fov as f32).to_radians(), 1., 0.05, 2000.).is_finite()
            {
                return Err("Проверьте угол обзора и направление камеры (ось Y вверх)".into());
            }
            let mut w = w.lock().unwrap();
            let mut v = w.get_resource_or_insert_with(View::default);
            v.eye = eye;
            v.target = target;
            v.fov = fov as f32;
            Ok(())
        },
    );
    let w = world.clone();
    engine.register_fn(
        "light3d",
        move |x: f64, y: f64, z: f64, ambient: f64| -> Script<()> {
            let dir = vector(x, y, z)?
                .try_normalize()
                .ok_or("Нулевое направление")?;
            if !(0.0..=1.0).contains(&ambient) {
                return Err("Фоновый свет от 0.0 до 1.0".into());
            }
            let mut w = w.lock().unwrap();
            let mut v = w.get_resource_or_insert_with(View::default);
            v.light = dir;
            v.ambient = ambient as f32;
            Ok(())
        },
    );
}

#[cfg(any(test, target_os = "android"))]
pub struct Batch {
    pub mesh: Geometry,
    pub instances: Vec<[[f32; 4]; 4]>,
}
#[cfg(any(test, target_os = "android"))]
pub fn extract(w: &mut World) -> Option<(View, Vec<Batch>)> {
    let camera = w.get_resource::<View>()?.clone();
    let mut batches: Vec<Batch> = vec![];
    let mut indices = std::collections::HashMap::new();
    for obj in w.query::<&Object>().iter(w) {
        let key = Arc::as_ptr(&obj.mesh);
        let i = *indices.entry(key).or_insert_with(|| {
            batches.push(Batch {
                mesh: obj.mesh.clone(),
                instances: vec![],
            });
            batches.len() - 1
        });
        batches[i].instances.push([
            obj.pos.extend(0.).to_array(),
            obj.size.extend(0.).to_array(),
            obj.rotation.to_array(),
            obj.color.extend(1.).to_array(),
        ]);
    }
    Some((camera, batches))
}
