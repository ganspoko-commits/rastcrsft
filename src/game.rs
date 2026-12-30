//! The script owns its scope across fixed steps. Never hold the ECS lock during a callback.
use crate::scene::{self, Shared};
use anyhow::{anyhow, Result};
use rhai::{CallFnOptions, Dynamic, Engine, Scope, AST};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Default)]
pub struct Pointer {
    pub x: f64,
    pub y: f64,
    pub down: bool,
    pub pressed: bool,
}

pub struct Script {
    pub engine: Engine,
    pub ast: AST,
    pub scope: Scope<'static>,
    pub pointer: Arc<Mutex<Pointer>>,
}

pub struct Game {
    pub world: Shared,
    pub script: Option<Script>,
    pub input: Pointer,
}

pub static ACTIVE: Mutex<Option<Arc<Mutex<Game>>>> = Mutex::new(None);

pub fn publish(world: Shared, script: Option<Script>) {
    *ACTIVE.lock().unwrap() = Some(Arc::new(Mutex::new(Game {
        world,
        script,
        input: Pointer::default(),
    })));
}

pub fn bind(engine: &mut Engine) -> Arc<Mutex<Pointer>> {
    let pointer = Arc::new(Mutex::new(Pointer::default()));
    let p = pointer.clone();
    engine.register_fn("pointer_x", move || p.lock().unwrap().x);
    let p = pointer.clone();
    engine.register_fn("pointer_y", move || p.lock().unwrap().y);
    let p = pointer.clone();
    engine.register_fn("pointer_down", move || p.lock().unwrap().down);
    let p = pointer.clone();
    engine.register_fn("pointer_pressed", move || p.lock().unwrap().pressed);
    pointer
}

impl Game {
    pub fn sample(&mut self, mut input: Pointer) {
        input.pressed |= self.input.pressed;
        self.input = input;
    }

    pub fn tick(&mut self, dt: f64) -> Result<()> {
        if let Some(script) = &mut self.script {
            *script.pointer.lock().unwrap() = self.input;
            self.input.pressed = false;
            let _: Dynamic = script
                .engine
                .call_fn_with_options(
                    CallFnOptions::new().eval_ast(false),
                    &mut script.scope,
                    &script.ast,
                    "update",
                    (dt,),
                )
                .map_err(|e| anyhow!("update(dt) • {e}"))?;
        }
        scene::advance(&mut self.world.lock().unwrap(), dt);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::world::World;
    fn start(src: &str) -> Result<Game> {
        let temp = tempfile::tempdir()?;
        Ok(crate::prepare_game(
            src,
            World::new(),
            crate::assets::project(temp.path()),
            temp.path(),
        )?
        .1)
    }
    #[test]
    fn tap_drives_rapier_and_target_persists() -> Result<()> {
        let mut game = start(include_str!("../examples/control/main.rhai"))?;
        game.sample(Pointer {
            x: 4.,
            y: -2.,
            pressed: true,
            down: false,
        });
        game.sample(Pointer {
            x: 4.,
            y: -2.,
            ..Default::default()
        });
        for _ in 0..60 {
            game.tick(1. / 60.)?;
        }
        let mut w = game.world.lock().unwrap();
        let body = w.query::<&scene::Body>().single(&w).unwrap();
        assert!((body.x - 4.).abs() < 0.05 && (body.y + 2.).abs() < 0.05);
        Ok(())
    }
    #[test]
    fn one_press_multiple_steps() -> Result<()> {
        let mut game =
            start("let n=0; let t=0.0; fn update(dt){ if pointer_pressed(){ n+=1; } t+=dt; }")?;
        game.sample(Pointer {
            pressed: true,
            down: true,
            ..Default::default()
        });
        game.tick(0.125)?;
        game.tick(0.125)?;
        let scope = &game.script.as_ref().unwrap().scope;
        assert_eq!(scope.get_value::<i64>("n"), Some(1));
        assert_eq!(scope.get_value::<f64>("t"), Some(0.25));
        Ok(())
    }
    #[test]
    fn script_error_prevents_physics_step() -> Result<()> {
        let mut game = start("create_body(0.0,1.0); fn update(dt){ throw \"bad tick\"; }")?;
        assert!(game.tick(0.1).unwrap_err().to_string().contains("bad tick"));
        let mut w = game.world.lock().unwrap();
        assert_eq!(w.query::<&scene::Body>().single(&w).unwrap().x, 0.);
        Ok(())
    }
}
