//! Sprite sheets share decoded pixels within one project run.
use crate::{
    assets::Assets,
    scene::{Body, Shared},
};
use bevy_ecs::prelude::*;
use image::RgbaImage;
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
};

type Script<T> = Result<T, Box<rhai::EvalAltResult>>;
#[derive(Resource, Default)]
struct Sheets(HashMap<String, Weak<RgbaImage>>);

#[derive(Component)]
pub struct Sprite {
    pub image: Arc<RgbaImage>,
    cols: u32,
    rows: u32,
    first: u32,
    count: u32,
    fps: f64,
    phase: f64,
    pub layer: i64,
}

impl Sprite {
    pub fn frame(&self) -> u32 {
        self.first + self.phase.floor() as u32 % self.count
    }
    pub fn uv(&self) -> [f32; 4] {
        let n = self.frame();
        let dx = 1. / self.cols as f32;
        let dy = 1. / self.rows as f32;
        [
            (n % self.cols) as f32 * dx,
            (n / self.cols) as f32 * dy,
            dx,
            dy,
        ]
    }
}

pub fn advance(world: &mut World, dt: f64) {
    if !world.contains_resource::<Sheets>() {
        return;
    }
    for mut s in world.query::<&mut Sprite>().iter_mut(world) {
        if s.fps > 0. {
            s.phase = (s.phase + dt * s.fps) % s.count as f64;
        }
    }
}

fn entity(id: i64) -> Script<Entity> {
    Entity::try_from_bits(id as u64).map_err(|_| "Неверный ID".into())
}

fn attach(world: &Shared, id: i64, path: &str) -> Script<()> {
    let e = entity(id)?;
    let (existing, assets) = {
        let mut w = world.lock().unwrap();
        if w.get::<Body>(e).is_none() {
            return Err("Нет тела".into());
        }
        let cached = w
            .get_resource_or_insert_with(Sheets::default)
            .0
            .get(path)
            .and_then(Weak::upgrade);
        (cached, w.get_resource::<Assets>().cloned())
    };
    let image = if let Some(img) = existing {
        img
    } else {
        let data = assets
            .ok_or("Нет ресурсов проекта")?
            .load(path)
            .map_err(|e| e.to_string())?;
        let reader = image::ImageReader::new(std::io::Cursor::new(data.as_slice()))
            .with_guessed_format()
            .map_err(|e| e.to_string())?;
        Arc::new(
            reader
                .decode()
                .map_err(|e| format!("{path}: {e}"))?
                .into_rgba8(),
        )
    };
    let mut w = world.lock().unwrap();
    w.resource_mut::<Sheets>()
        .0
        .insert(path.into(), Arc::downgrade(&image));
    let layer = w.get::<Sprite>(e).map_or(0, |s| s.layer);
    w.entity_mut(e).insert(Sprite {
        image,
        cols: 1,
        rows: 1,
        first: 0,
        count: 1,
        fps: 0.,
        phase: 0.,
        layer,
    });
    Ok(())
}

pub fn bind(engine: &mut rhai::Engine, world: &Shared) {
    let w = world.clone();
    engine.register_fn("sprite", move |id: i64, path: &str| attach(&w, id, path));
    let w = world.clone();
    engine.register_fn(
        "animate",
        move |id: i64, cols: i64, rows: i64, first: i64, count: i64, fps: f64| -> Script<()> {
            let mut w = w.lock().unwrap();
            let mut s = w
                .get_mut::<Sprite>(entity(id)?)
                .ok_or("Сначала вызовите sprite")?;
            let (width, height) = s.image.dimensions();
            if cols < 1
                || rows < 1
                || cols > width as i64
                || rows > height as i64
                || width % cols as u32 != 0
                || height % rows as u32 != 0
                || first < 0
                || count < 1
                || first > cols * rows - count
                || !fps.is_finite()
                || fps < 0.
            {
                return Err("Проверьте сетку, диапазон кадров и частоту".into());
            }
            s.cols = cols as u32;
            s.rows = rows as u32;
            s.first = first as u32;
            s.count = count as u32;
            s.fps = fps;
            s.phase = 0.;
            Ok(())
        },
    );
    let w = world.clone();
    engine.register_fn("sprite_frame", move |id: i64| -> Script<i64> {
        Ok(w.lock()
            .unwrap()
            .get::<Sprite>(entity(id)?)
            .ok_or("Нет спрайта")?
            .frame() as i64)
    });
    let w = world.clone();
    engine.register_fn("sprite_layer", move |id: i64, layer: i64| -> Script<()> {
        w.lock()
            .unwrap()
            .get_mut::<Sprite>(entity(id)?)
            .ok_or("Нет спрайта")?
            .layer = layer;
        Ok(())
    });
    let w = world.clone();
    engine.register_fn("clear_sprite", move |id: i64| -> Script<()> {
        w.lock()
            .unwrap()
            .get_entity_mut(entity(id)?)
            .map_err(|_| "Нет сущности")?
            .remove::<Sprite>();
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{assets, prepare_game, scene};
    use std::path::Path;
    #[test]
    fn orbit_sheet_animation_and_batches() -> anyhow::Result<()> {
        let root = Path::new("examples/orbit");
        let (_, mut game) = prepare_game(
            include_str!("../examples/orbit/main.rhai"),
            World::new(),
            assets::project(root),
            root,
        )?;
        for _ in 0..5 {
            game.tick(1. / 60.)?;
        }
        let mut world = game.world.lock().unwrap();
        let mut instances = vec![];
        let mut batches = vec![];
        scene::extract(&mut world, 1., 24., [0., 0.], &mut instances, &mut batches);
        assert_eq!(instances.len(), 6);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].range, 0..6);
        assert_eq!(&instances[5][10..], &[0.25, 0., 0.25, 0.5]);
        assert_eq!(&instances[0][10..], &[0., 0., 0.25, 0.5]);
        assert_eq!(batches[0].image.as_ref().unwrap().get_pixel(0, 0)[3], 0);
        drop(world);
        for _ in 0..35 {
            game.tick(1. / 60.)?;
        }
        let mut world = game.world.lock().unwrap();
        let pilot = world
            .query::<&Sprite>()
            .iter(&world)
            .find(|s| s.layer == 2)
            .unwrap();
        assert_eq!(pilot.frame(), 0);
        Ok(())
    }

    #[test]
    fn formats_and_errors() -> anyhow::Result<()> {
        use image::ImageFormat;
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        for (ext, fmt) in [
            ("png", ImageFormat::Png),
            ("jpg", ImageFormat::Jpeg),
            ("webp", ImageFormat::WebP),
        ] {
            image::RgbImage::new(8, 4).save_with_format(root.join(format!("a.{ext}")), fmt)?;
            let src = format!(
                r#"let b=rectangle(0.0,0.0,2.0,1.0,0.0,0); sprite(b,"a.{ext}"); animate(b,2,2,2,1,0.0); sprite_frame(b)"#
            );
            let (out, _) = prepare_game(&src, World::new(), assets::project(root), root)?;
            assert_eq!(out, "2");
        }
        for call in [
            r#"sprite(b,"../escape.png")"#,
            r#"sprite(b,"bad.png")"#,
            "animate(b,3,2,0,1,4.0)",
            "animate(b,2,2,3,2,4.0)",
            "animate(b,2,2,0,0,4.0)",
            "clear_sprite(b); sprite_frame(b)",
        ] {
            std::fs::write(root.join("bad.png"), b"broken")?;
            let src = format!(r#"let b=create_body(0.0,0.0); sprite(b,"a.png"); {call}"#);
            assert!(
                prepare_game(&src, World::new(), assets::project(root), root).is_err(),
                "{call}"
            );
        }
        Ok(())
    }
}
