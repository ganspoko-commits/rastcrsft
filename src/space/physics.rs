//! A Rapier world is created only when the project opts into 3D physics.
use super::{entity, vector, Form, Object, Script, Shared};
use bevy_ecs::prelude::{Component, Entity, Mut, Resource, World};
use glam::{Quat, Vec3};
use rapier3d::{na, prelude::*};

use rapier3d::crossbeam::channel::{unbounded, Receiver};

struct Contacts {
    handler: ChannelEventCollector,
    reader: Receiver<CollisionEvent>,
    changes: Vec<(i64, i64, bool, bool)>,
}
impl Default for Contacts {
    fn default() -> Self {
        let (sender, reader) = unbounded();
        Self {
            handler: ChannelEventCollector::new(sender, unbounded().0),
            reader,
            changes: vec![],
        }
    }
}
#[derive(Resource, Default)]
struct Simulation {
    contacts: Contacts,
    pipeline: PhysicsPipeline,
    gravity: Vector<f32>,
    islands: IslandManager,
    broad: BroadPhaseMultiSap,
    narrow: NarrowPhase,
    bodies: RigidBodySet,
    shapes: ColliderSet,
    joints: ImpulseJointSet,
    links: MultibodyJointSet,
    ccd: CCDSolver,
    queries: QueryPipeline,
    dirty: bool,
}
#[derive(Component, Clone, Copy)]
struct Handles(RigidBodyHandle, ColliderHandle);

fn handles(w: &World, id: i64) -> Script<Handles> {
    w.get::<Handles>(entity(id)?)
        .copied()
        .ok_or_else(|| "Сначала подключите dynamic3d или fixed3d".into())
}
fn vec3(v: Vec3) -> Vector<f32> {
    Vector::new(v.x, v.y, v.z)
}
fn pose(o: &Object) -> Isometry<f32> {
    let q = o.rotation;
    Isometry::from_parts(
        vec3(o.pos).into(),
        na::UnitQuaternion::new_normalize(na::Quaternion::new(q.w, q.x, q.y, q.z)),
    )
}
fn shape(obj: &Object, dynamic: bool) -> Script<SharedShape> {
    let s = obj.size * 0.5;
    if !(s.x * s.y * s.z).is_normal() {
        return Err("Размер коллайдера вне диапазона".into());
    }
    Ok(match obj.form {
        Form::Box => SharedShape::cuboid(s.x, s.y, s.z),
        Form::Sphere if s.x == s.y && s.x == s.z => SharedShape::ball(s.x),
        Form::Cylinder if s.x == s.z => SharedShape::cylinder(s.y, s.x),
        Form::Cone if s.x == s.z => SharedShape::cone(s.y, s.x),
        _ => {
            let mut vertices = Vec::with_capacity(obj.mesh.len());
            for v in obj.mesh.iter() {
                let p = Vec3::new(v[0], v[1], v[2]) * obj.size;
                if !p.is_finite() {
                    return Err("Слишком большой масштаб сетки".into());
                }
                vertices.push(Point::from(vec3(p)));
            }
            if dynamic {
                SharedShape::convex_hull(&vertices)
                    .ok_or("Для подвижного тела нужна объёмная выпуклая оболочка")?
            } else {
                let indices = (0..vertices.len() as u32)
                    .step_by(3)
                    .map(|i| [i, i + 1, i + 2])
                    .collect();
                SharedShape::trimesh(vertices, indices).map_err(|e| e.to_string())?
            }
        }
    })
}
fn attach(w: &mut World, id: i64, dynamic: bool) -> Script<()> {
    let e = entity(id)?;
    if w.get::<Handles>(e).is_some() {
        return Err("Физика 3D уже включена".into());
    }
    let obj = w.get::<Object>(e).ok_or("Нет объекта 3D")?;
    let collider = ColliderBuilder::new(shape(obj, dynamic)?)
        .active_events(ActiveEvents::COLLISION_EVENTS)
        .user_data(id as u128);
    let body = if dynamic {
        RigidBodyBuilder::dynamic().ccd_enabled(true)
    } else {
        RigidBodyBuilder::fixed()
    };
    let body = body.position(pose(obj));
    let mut res = w.get_resource_or_insert_with(Simulation::default);
    let p = &mut *res;
    let rb = p.bodies.insert(body);
    let col = p.shapes.insert_with_parent(collider, rb, &mut p.bodies);
    p.dirty = true;
    w.entity_mut(e).insert(Handles(rb, col));
    Ok(())
}
pub(super) fn transform(w: &mut World, e: Entity, resize: bool) -> Script<()> {
    let Some(&Handles(rb, col)) = w.get::<Handles>(e) else {
        return Ok(());
    };
    let obj = w.get::<Object>(e).unwrap();
    let position = pose(obj);
    let replacement = if resize {
        Some(shape(
            obj,
            w.resource::<Simulation>().bodies[rb].is_dynamic(),
        )?)
    } else {
        None
    };
    let mut res = w.resource_mut::<Simulation>();
    let p = &mut *res;
    if let Some(new) = replacement {
        p.shapes[col].set_shape(new);
        p.bodies[rb].recompute_mass_properties_from_colliders(&p.shapes);
        p.bodies[rb].wake_up(true);
    }
    p.bodies[rb].set_position(position, true);
    p.dirty = true;
    Ok(())
}
pub(super) fn remove(w: &mut World, e: Entity) {
    let Some(&Handles(rb, _)) = w.get::<Handles>(e) else {
        return;
    };
    let mut res = w.resource_mut::<Simulation>();
    let p = &mut *res;
    p.bodies.remove(
        rb,
        &mut p.islands,
        &mut p.shapes,
        &mut p.joints,
        &mut p.links,
        true,
    );
    p.dirty = true;
}
pub(crate) fn advance(w: &mut World, dt: f64) {
    if dt <= 0. || !w.contains_resource::<Simulation>() {
        return;
    }
    w.resource_scope(|w, mut state: Mut<Simulation>| {
        let p = &mut *state;
        p.contacts.changes.clear();
        let mut left = dt;
        let mut params = IntegrationParameters::default();
        while left > (dt * f64::EPSILON * 16.).min(1e-10)
            && !crate::STOP.load(std::sync::atomic::Ordering::Relaxed)
        {
            let delta = left.min(1. / 60.);
            params.dt = delta as f32;
            if params.dt == 0. {
                break;
            }
            p.pipeline.step(
                &p.gravity,
                &params,
                &mut p.islands,
                &mut p.broad,
                &mut p.narrow,
                &mut p.bodies,
                &mut p.shapes,
                &mut p.joints,
                &mut p.links,
                &mut p.ccd,
                None,
                &(),
                &p.contacts.handler,
            );
            for event in p.contacts.reader.try_iter() {
                if let (Some(a), Some(b)) = (
                    p.shapes.get(event.collider1()),
                    p.shapes.get(event.collider2()),
                ) {
                    p.contacts.changes.push((
                        a.user_data as i64,
                        b.user_data as i64,
                        event.started(),
                        event.sensor(),
                    ));
                }
            }
            p.dirty = true;
            left -= delta;
        }
        for (mut obj, h) in w.query::<(&mut Object, &Handles)>().iter_mut(w) {
            let body = &p.bodies[h.0];
            let t = body.translation();
            let q = body.rotation().quaternion();
            obj.pos = Vec3::new(t.x, t.y, t.z);
            obj.rotation = Quat::from_xyzw(q.i, q.j, q.k, q.w);
        }
    });
}

pub(super) fn bind(engine: &mut rhai::Engine, world: &Shared) {
    for (name, dynamic) in [("dynamic3d", true), ("fixed3d", false)] {
        let w = world.clone();
        engine.register_fn(name, move |id: i64| {
            attach(&mut w.lock().unwrap(), id, dynamic)
        });
    }
    let w = world.clone();
    engine.register_fn("collisions3d", move || -> rhai::Array {
        let w = w.lock().unwrap();
        let Some(p) = w.get_resource::<Simulation>() else {
            return vec![];
        };
        p.contacts
            .changes
            .iter()
            .map(|&(a, b, start, sensor)| {
                let row: rhai::Array = vec![a.into(), b.into(), start.into(), sensor.into()];
                row.into()
            })
            .collect()
    });
    let w = world.clone();
    engine.register_fn("gravity3d", move |x: f64, y: f64, z: f64| -> Script<()> {
        let g = vec3(vector(x, y, z)?);
        let mut w = w.lock().unwrap();
        let mut p = w.get_resource_or_insert_with(Simulation::default);
        if p.gravity != g {
            p.gravity = g;
            for (_, b) in p.bodies.iter_mut() {
                if b.is_dynamic() {
                    b.wake_up(true)
                }
            }
        }
        Ok(())
    });
    let w = world.clone();
    engine.register_fn("position3d", move |id: i64| -> Script<rhai::Array> {
        let w = w.lock().unwrap();
        let v = w.get::<Object>(entity(id)?).ok_or("Нет объекта 3D")?.pos;
        Ok(v.to_array().map(|n| (n as f64).into()).to_vec())
    });
    for name in ["velocity3d", "spin3d", "impulse3d", "force3d", "torque3d"] {
        let w = world.clone();
        engine.register_fn(name, move |id: i64, x: f64, y: f64, z: f64| -> Script<()> {
            let v = vec3(vector(x, y, z)?);
            let mut w = w.lock().unwrap();
            let h = handles(&w, id)?;
            let mut p = w.resource_mut::<Simulation>();
            let b = &mut p.bodies[h.0];
            if !b.is_dynamic() {
                return Err("Нужно подвижное тело 3D".into());
            }
            match name {
                "velocity3d" => b.set_linvel(v, true),
                "spin3d" => b.set_angvel(v, true),
                "impulse3d" => b.apply_impulse(v, true),
                "torque3d" => {
                    b.reset_torques(true);
                    b.add_torque(v, true)
                }
                _ => {
                    b.reset_forces(true);
                    b.add_force(v, true)
                }
            }
            Ok(())
        });
    }
    let w = world.clone();
    engine.register_fn(
        "material3d",
        move |id: i64, friction: f64, bounce: f64, density: f64| -> Script<()> {
            if !(friction as f32).is_finite()
                || friction < 0.
                || !(0.0..=1.0).contains(&bounce)
                || !(density as f32).is_normal()
                || density <= 0.
            {
                return Err("Проверьте трение, упругость и плотность".into());
            }
            let mut w = w.lock().unwrap();
            let h = handles(&w, id)?;
            let mut res = w.resource_mut::<Simulation>();
            let p = &mut *res;
            let c = &mut p.shapes[h.1];
            c.set_friction(friction as f32);
            c.set_restitution(bounce as f32);
            c.set_density(density as f32);
            p.bodies[h.0].recompute_mass_properties_from_colliders(&p.shapes);
            p.bodies[h.0].wake_up(true);
            Ok(())
        },
    );
    let w = world.clone();
    engine.register_fn("sensor3d", move |id: i64, on: bool| -> Script<()> {
        let mut w = w.lock().unwrap();
        let h = handles(&w, id)?;
        w.resource_mut::<Simulation>().shapes[h.1].set_sensor(on);
        Ok(())
    });
    let w = world.clone();
    engine.register_fn("touching3d", move |a: i64, b: i64| -> Script<bool> {
        let w = w.lock().unwrap();
        let a = handles(&w, a)?.1;
        let b = handles(&w, b)?.1;
        let n = &w.resource::<Simulation>().narrow;
        Ok(n.intersection_pair(a, b).unwrap_or(false)
            || n.contact_pair(a, b)
                .is_some_and(|p| p.has_any_active_contact))
    });
    let w = world.clone();
    engine.register_fn(
        "joint3d",
        move |a: i64, b: i64, x: f64, y: f64, z: f64| -> Script<()> {
            if a == b {
                return Err("Нужны два разных тела".into());
            }
            let anchor = Point::from(vec3(vector(x, y, z)?));
            let mut w = w.lock().unwrap();
            let a = handles(&w, a)?.0;
            let b = handles(&w, b)?.0;
            let mut p = w.resource_mut::<Simulation>();
            let joint = SphericalJointBuilder::new()
                .local_anchor1(p.bodies[a].position().inverse_transform_point(&anchor))
                .local_anchor2(p.bodies[b].position().inverse_transform_point(&anchor))
                .contacts_enabled(false);
            p.joints.insert(a, b, joint, true);
            Ok(())
        },
    );
    let w = world.clone();
    engine.register_fn(
        "raycast3d",
        move |x: f64, y: f64, z: f64, tx: f64, ty: f64, tz: f64| -> Script<i64> {
            let start = Point::from(vec3(vector(x, y, z)?));
            let d = vec3(vector(tx - x, ty - y, tz - z)?);
            if !d.norm_squared().is_normal() {
                return Err("Нужен ненулевой отрезок".into());
            }
            let mut w = w.lock().unwrap();
            let Some(mut res) = w.get_resource_mut::<Simulation>() else {
                return Ok(-1);
            };
            let p = &mut *res;
            if p.dirty {
                p.bodies
                    .propagate_modified_body_positions_to_colliders(&mut p.shapes);
                p.queries.update(&p.shapes);
                p.dirty = false;
            }
            let hit = p.queries.cast_ray(
                &p.bodies,
                &p.shapes,
                &Ray::new(start, d),
                1.,
                true,
                QueryFilter::default(),
            );
            Ok(hit.map_or(-1, |(h, _)| p.shapes[h].user_data as i64))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn check(code: &str) {
        let w = Arc::new(Mutex::new(World::new()));
        let mut engine = rhai::Engine::new();
        crate::scene::bind(&mut engine, &w);
        crate::space::bind(&mut engine, &w);
        assert!(engine.eval::<bool>(code).unwrap());
    }
    #[test]
    fn falling_body_and_sensor() {
        check(
            r#"
        gravity3d(0.0,-9.81,0.0);
        let floor=shape3d("box",0);
        scale3d(floor,10.0,1.0,10.0); fixed3d(floor);
        let trigger=shape3d("box",0);
        move3d(trigger,0.0,2.0,0.0); fixed3d(trigger); sensor3d(trigger,true);
        let ball=shape3d("sphere",0);
        move3d(ball,0.0,3.0,0.0); dynamic3d(ball);
        step(0.45);
        let passed=touching3d(trigger,ball);
        step(1.0);
        let y=position3d(ball)[1];
        passed && touching3d(floor,ball) && !touching3d(trigger,ball) && y>0.97 && y<1.02
        "#,
        );
    }
    #[test]
    fn teleport_resize_remove_and_ray() {
        check(
            r#"
        let box=shape3d("box",0); fixed3d(box);
        let first=raycast3d(0.0,3.0,0.0,0.0,-3.0,0.0);
        move3d(box,4.0,0.0,0.0);
        scale3d(box,1.0,1.0,5.0);
        rotate3d(box,0.0,1.570796327,0.0);
        let empty=raycast3d(0.0,3.0,0.0,0.0,-3.0,0.0);
        let moved=raycast3d(6.0,3.0,0.0,6.0,-3.0,0.0);
        remove3d(box);
        first==box && empty== -1 && moved==box && raycast3d(6.0,3.0,0.0,6.0,-3.0,0.0)== -1
        "#,
        );
    }
    #[test]
    fn force_and_density() {
        check(
            r#"
        let b=shape3d("box",0); dynamic3d(b); material3d(b,0.5,0.0,2.0);
        impulse3d(b,2.0,0.0,0.0);
        force3d(b,0.0,0.0,4.0);
        step(1.0);
        let p=position3d(b);
        p[0]>0.98 && p[0]<1.02 && p[2]>0.98 && p[2]<1.03
        "#,
        );
    }
    #[test]
    fn sensor_events_and_mesh() {
        check(
            r#"
        let plane=mesh3d([-5.0,0.0,-5.0,0.0,0.0,5.0,5.0,0.0,-5.0],0);
        fixed3d(plane);
        let b=shape3d("sphere",0); dynamic3d(b); sensor3d(b,true);
        step(0.02);
        let first=collisions3d();
        move3d(b,0.0,2.0,0.0);
        step(0.02);
        let second=collisions3d();
        step(0.02);
        first.len()==1 && first[0][2] && first[0][3] && second.len()==1 &&
        !second[0][2] && second[0][3] && collisions3d().len()==0
        "#,
        );
    }
    #[test]
    fn spherical_joint() {
        check(
            r#"
        gravity3d(0.0,-9.81,0.0);
        let hook=shape3d("cylinder",0); fixed3d(hook);
        let b=shape3d("cone",0); move3d(b,2.0,0.0,0.0); dynamic3d(b);
        joint3d(hook,b,0.0,0.0,0.0);
        step(0.6); let p=position3d(b);
        let r=p[0]*p[0]+p[1]*p[1]; p[1]< -0.5 && r>3.9 && r<4.1
        "#,
        );
    }
    #[test]
    fn impact_tap_moves_wall() -> anyhow::Result<()> {
        let root = std::path::Path::new("examples/impact");
        let (_, mut game) = crate::prepare_game(
            include_str!("../../examples/impact/main.rhai"),
            World::new(),
            crate::assets::project(root),
            root,
        )?;
        for _ in 0..30 {
            game.tick(1. / 60.)?;
        }
        game.sample(crate::game::Pointer {
            pressed: true,
            ..Default::default()
        });
        for _ in 0..45 {
            game.tick(1. / 60.)?;
        }
        assert_eq!(
            game.script.as_ref().unwrap().scope.get_value::<bool>("hit"),
            Some(true)
        );
        let mut w = game.world.lock().unwrap();
        let count = w
            .query::<(&Object, &Handles)>()
            .iter(&w)
            .filter(|(o, _)| o.pos.z < -1.5)
            .count();
        assert!(count > 0);
        Ok(())
    }
}
