//! Optional Rapier simulation, owned by a single ECS world.
use crate::scene::{Body, Shared};
use bevy_ecs::prelude::{Component, Entity, Resource, World};
use rapier2d::prelude::*;

type Script<T> = Result<T, Box<rhai::EvalAltResult>>;

#[derive(Resource, Default)]
struct Physics {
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

#[derive(Component, Copy, Clone)]
pub struct Physical(RigidBodyHandle, ColliderHandle);

fn entity(id: i64) -> Script<Entity> {
    Entity::try_from_bits(id as u64).map_err(|_| "Неверный ID".into())
}
fn handles(w: &World, id: i64) -> Script<Physical> {
    w.get::<Physical>(entity(id)?)
        .copied()
        .ok_or_else(|| "Сначала вызовите dynamic_body или fixed_body".into())
}
fn vector(x: f64, y: f64) -> Script<Vector<f32>> {
    if !(x as f32).is_finite() || !(y as f32).is_finite() {
        return Err("Нужны конечные числа".into());
    }
    Ok(vector![x as f32, y as f32])
}

pub(crate) fn attach(w: &mut World, id: i64, dynamic: bool) -> Script<()> {
    let e = entity(id)?;
    if w.get::<Physical>(e).is_some() {
        return Err("Физика уже включена".into());
    }
    let b = w.get::<Body>(e).ok_or("Нет объекта")?;
    let position = vector(b.x, b.y)?;
    let size = vector(b.radius, b.half_height)?;
    if size.x <= 0. || size.y <= 0. {
        return Err("Нулевой размер коллайдера".into());
    }
    let rb = if dynamic {
        RigidBodyBuilder::dynamic()
            .linvel(vector(b.vx, b.vy)?)
            .ccd_enabled(true)
    } else {
        RigidBodyBuilder::fixed()
    };
    let shape = if b.box_shape {
        ColliderBuilder::cuboid(size.x, size.y)
    } else {
        ColliderBuilder::ball(size.x)
    };
    let angle = b.angle as f32;
    w.init_resource::<Physics>();
    let mut res = w.resource_mut::<Physics>();
    let p = &mut *res;
    let body = p.bodies.insert(rb.translation(position).rotation(angle));
    let collider = p
        .shapes
        .insert_with_parent(shape.user_data(id as u128), body, &mut p.bodies);
    p.dirty = true;
    w.entity_mut(e).insert(Physical(body, collider));
    Ok(())
}

pub fn advance(w: &mut World, dt: f64) {
    if !w.contains_resource::<Physics>() || dt <= 0. {
        return;
    }
    w.resource_scope(|w, mut state: bevy_ecs::prelude::Mut<Physics>| {
        let p = &mut *state;
        let mut left = dt;
        let epsilon = (dt * f64::EPSILON * 16.).min(1e-10);
        let mut params = IntegrationParameters::default();
        while left > epsilon && !crate::STOP.load(std::sync::atomic::Ordering::Relaxed) {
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
                &(),
            );
            p.dirty = true;
            left -= delta;
        }
        for (mut b, h) in w.query::<(&mut Body, &Physical)>().iter_mut(w) {
            let rb = &p.bodies[h.0];
            b.x = rb.translation().x as f64;
            b.y = rb.translation().y as f64;
            b.angle = rb.rotation().angle() as f64;
            b.vx = rb.linvel().x as f64;
            b.vy = rb.linvel().y as f64;
        }
    });
}

pub fn bind(engine: &mut rhai::Engine, world: &Shared) {
    let w = world.clone();
    engine.register_fn(
        "hinge",
        move |a: i64, b: i64, x: f64, y: f64| -> Script<()> {
            if a == b {
                return Err("Нужны два разных тела".into());
            }
            let mut w = w.lock().unwrap();
            let a = handles(&w, a)?.0;
            let b = handles(&w, b)?.0;
            let anchor = Point::from(vector(x, y)?);
            let mut p = w.resource_mut::<Physics>();
            let joint = RevoluteJointBuilder::new()
                .local_anchor1(p.bodies[a].position().inverse_transform_point(&anchor))
                .local_anchor2(p.bodies[b].position().inverse_transform_point(&anchor))
                .contacts_enabled(false);
            p.joints.insert(a, b, joint, true);
            Ok(())
        },
    );
    let w = world.clone();
    engine.register_fn(
        "raycast",
        move |x: f64, y: f64, end_x: f64, end_y: f64| -> Script<i64> {
            let origin = Point::from(vector(x, y)?);
            let delta = vector(end_x - x, end_y - y)?;
            if delta.norm_squared() == 0. {
                return Err("Нужен ненулевой отрезок".into());
            }
            let mut w = w.lock().unwrap();
            let Some(mut resource) = w.get_resource_mut::<Physics>() else {
                return Ok(-1);
            };
            let p = &mut *resource;
            if p.dirty {
                p.queries.update(&p.shapes);
                p.dirty = false;
            }
            let hit = p.queries.cast_ray(
                &p.bodies,
                &p.shapes,
                &Ray::new(origin, delta),
                1.,
                true,
                QueryFilter::default(),
            );
            Ok(hit.map(|(h, _)| p.shapes[h].user_data as i64).unwrap_or(-1))
        },
    );
    for (name, dynamic) in [("dynamic_body", true), ("fixed_body", false)] {
        let w = world.clone();
        engine.register_fn(name, move |id: i64| {
            attach(&mut w.lock().unwrap(), id, dynamic)
        });
    }
    let w = world.clone();
    engine.register_fn("gravity", move |x: f64, y: f64| -> Script<()> {
        let v = vector(x, y)?;
        let mut w = w.lock().unwrap();
        w.init_resource::<Physics>();
        let mut p = w.resource_mut::<Physics>();
        p.gravity = v;
        for (_, b) in p.bodies.iter_mut() {
            b.wake_up(true)
        }
        Ok(())
    });
    let w = world.clone();
    engine.register_fn(
        "material",
        move |id: i64, friction: f64, bounce: f64| -> Script<()> {
            if !(friction as f32).is_finite() || friction < 0. || !(0.0..=1.0).contains(&bounce) {
                return Err("Проверьте трение и упругость".into());
            }
            let mut w = w.lock().unwrap();
            let h = handles(&w, id)?;
            let mut p = w.resource_mut::<Physics>();
            let c = &mut p.shapes[h.1];
            c.set_friction(friction as f32);
            c.set_restitution(bounce as f32);
            Ok(())
        },
    );
    let w = world.clone();
    engine.register_fn("sensor", move |id: i64, on: bool| -> Script<()> {
        let mut w = w.lock().unwrap();
        let h = handles(&w, id)?;
        w.resource_mut::<Physics>().shapes[h.1].set_sensor(on);
        Ok(())
    });
    for name in ["impulse", "force", "velocity"] {
        let w = world.clone();
        engine.register_fn(name, move |id: i64, x: f64, y: f64| -> Script<()> {
            let mut w = w.lock().unwrap();
            let h = handles(&w, id)?;
            let v = vector(x, y)?;
            let mut p = w.resource_mut::<Physics>();
            let b = &mut p.bodies[h.0];
            if !b.is_dynamic() {
                return Err("Нужно динамическое тело".into());
            }
            match name {
                "impulse" => b.apply_impulse(v, true),
                "force" => {
                    b.reset_forces(true);
                    b.add_force(v, true)
                }
                _ => b.set_linvel(v, true),
            }
            Ok(())
        });
    }
    let w = world.clone();
    engine.register_fn("touching", move |a: i64, b: i64| -> Script<bool> {
        let w = w.lock().unwrap();
        let a = handles(&w, a)?.1;
        let b = handles(&w, b)?.1;
        let n = &w.resource::<Physics>().narrow;
        Ok(n.intersection_pair(a, b).unwrap_or(false)
            || n.contact_pair(a, b)
                .is_some_and(|p| p.has_any_active_contact))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn evaluate(code: &str) -> bool {
        let w = Arc::new(Mutex::new(World::new()));
        let mut engine = rhai::Engine::new();
        crate::scene::bind(&mut engine, &w);
        engine.eval::<bool>(code).unwrap()
    }

    #[test]
    fn hinge_and_raycast() {
        assert!(evaluate(
            r#"
          gravity(0.0,-9.8);
          let pivot=circle(0.0,0.0,0.0,0.0,0.1,0);
          fixed_body(pivot);
          let ball=circle(2.0,0.0,0.0,0.0,0.25,0);
          dynamic_body(ball);
          hinge(pivot,ball,0.0,0.0);
          let hit=raycast(2.0,3.0,2.0,-3.0);
          step(0.6);
          let x=position(ball);
          let y=position_y(ball);
          hit==ball && raycast(2.0,3.0,2.0,-3.0)==-1 && y < -0.5 && (x*x+y*y-4.0).abs()<0.1
        "#
        ))
    }
    #[test]
    fn falling_body_stops_on_floor() {
        assert!(evaluate(
            r#"
          gravity(0.0,-9.81);
          let floor=rectangle(0.0,-0.5,20.0,1.0,0.0,0);
          fixed_body(floor);
          let ball=circle(0.0,3.0,0.0,0.0,0.5,0);
          dynamic_body(ball);
          step(2.0);
          touching(ball,floor) && (position_y(ball)-0.5).abs()<0.03 && position_y(floor)==-0.5
        "#
        ))
    }

    #[test]
    fn sensor_allows_passage() {
        assert!(evaluate(
            r#"
          let gate=rectangle(0.0,0.0,0.5,4.0,0.0,0);
          fixed_body(gate);
          sensor(gate,true);
          let ball=circle(-2.0,0.0,2.0,0.0,0.2,0);
          dynamic_body(ball);
          step(1.0);
          let crossed=touching(gate,ball);
          step(1.0);
          crossed && !touching(gate,ball) && position(ball)>1.9
        "#
        ))
    }

    #[test]
    fn impulse_force_and_camera() {
        let world = Arc::new(Mutex::new(World::new()));
        let mut engine = rhai::Engine::new();
        crate::scene::bind(&mut engine, &world);
        engine.run("let b=rectangle(20.0,0.0,1.0,1.0,0.0,0);dynamic_body(b);impulse(b,1.0,0.0);force(b,0.0,2.0);step(1.0);").unwrap();
        let mut w = world.lock().unwrap();
        let mut list = vec![];
        crate::scene::extract(&mut w, 1., 10., [0., 0.], &mut list, &mut vec![]);
        assert!(list.is_empty());
        crate::scene::extract(&mut w, 1., 10., [21., 1.], &mut list, &mut vec![]);
        assert_eq!(list.len(), 1);
        assert!(list[0][0].abs() < 0.01 && list[0][1].abs() < 0.01);
    }

    #[test]
    fn project_runs_without_mutating_sources() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("lab");
        std::fs::create_dir(&root).unwrap();
        let code = include_str!("../examples/physics/main.rhai");
        std::fs::write(
            root.join("base.json"),
            include_str!("../examples/physics/base.json"),
        )
        .unwrap();
        std::fs::write(root.join("main.rhai"), code).unwrap();
        for _ in 0..2 {
            let result = crate::execute(tmp.path(), "lab", "run", "main.rhai", "").unwrap();
            assert!(result.contains("Каскад"));
            assert_eq!(
                std::fs::read_to_string(root.join("main.rhai")).unwrap(),
                code
            );
        }
    }
}

pub(crate) fn scene_gravity(world: &mut World, x: f64, y: f64) {
    world.init_resource::<Physics>();
    world.resource_mut::<Physics>().gravity = vector![x as f32, y as f32];
}
