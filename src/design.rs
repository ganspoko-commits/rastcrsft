//! Durable scene data and disposable ECS instances. Only explicit authoring commands write files.
use crate::{
    patch, physics,
    scene::{self, Body, Shared},
};
use anyhow::{anyhow, ensure, Result};
use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Node {
    id: i64,
    name: String,
    #[serde(default)]
    parent: i64,
    shape: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    #[serde(default)]
    angle: f64,
    #[serde(default)]
    vx: f64,
    #[serde(default)]
    vy: f64,
    color: u32,
    physics: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    #[serde(default)]
    last_id: i64,
    gravity: [f64; 2],
    nodes: Vec<Node>,
}

#[derive(Component)]
struct Key(i64);

fn valid(n: f64) -> bool {
    (n as f32).is_finite()
}
impl Document {
    fn build(&self) -> Result<World> {
        ensure!(self.version == 1, "Нужна версия сцены 1");
        ensure!(
            self.gravity.iter().copied().all(valid),
            "Некорректная гравитация"
        );
        let mut world = World::new();
        let mut ids = HashMap::new();
        for n in &self.nodes {
            ensure!(
                n.id > 0 && !ids.contains_key(&n.id),
                "ID должен быть положительным и уникальным"
            );
            ensure!(!n.name.trim().is_empty(), "Укажите имя");
            ensure!(
                matches!(n.shape.as_str(), "circle" | "rectangle")
                    && matches!(n.physics.as_str(), "none" | "fixed" | "dynamic"),
                "Неизвестный тип объекта или тела"
            );
            ensure!(
                [n.x, n.y, n.width, n.height, n.angle, n.vx, n.vy]
                    .into_iter()
                    .all(valid)
                    && (n.width as f32) * 0.5 > 0.
                    && (n.height as f32) * 0.5 > 0.
                    && n.color <= 0xffffff,
                "Проверьте размеры, координаты и RGB"
            );
            ensure!(
                n.shape != "circle" || n.width == n.height,
                "У круга ширина и высота должны совпадать"
            );
            ids.insert(
                n.id,
                world
                    .spawn((
                        Key(n.id),
                        Name::new(n.name.clone()),
                        Body {
                            x: n.x,
                            y: n.y,
                            vx: n.vx,
                            vy: n.vy,
                            radius: n.width / 2.,
                            half_height: n.height / 2.,
                            angle: n.angle,
                            box_shape: n.shape == "rectangle",
                            rgb: n.color,
                        },
                    ))
                    .id(),
            );
        }
        let mut parents = HashMap::new();
        for n in &self.nodes {
            ensure!(
                n.parent == 0 || ids.contains_key(&n.parent),
                "Не найден родитель {}",
                n.parent
            );
            parents.insert(n.id, n.parent);
        }
        let mut done = HashSet::new();
        for node in &self.nodes {
            let mut chain = Vec::new();
            let mut id = node.id;
            while id != 0 && !done.contains(&id) {
                ensure!(chain.len() < ids.len(), "Цикл в иерархии");
                chain.push(id);
                id = parents[&id];
            }
            for id in chain.into_iter().rev() {
                let parent = parents[&id];
                if parent != 0 {
                    let p = world.get::<Body>(ids[&parent]).unwrap();
                    let (px, py, a) = (p.x, p.y, p.angle);
                    let (s, c) = a.sin_cos();
                    let mut b = world.get_mut::<Body>(ids[&id]).unwrap();
                    (b.x, b.y) = (px + c * b.x - s * b.y, py + s * b.x + c * b.y);
                    b.angle += a;
                    ensure!(
                        [b.x, b.y, b.angle].into_iter().all(valid),
                        "Переполнение координат"
                    );
                    world.entity_mut(ids[&id]).insert(ChildOf(ids[&parent]));
                }
                done.insert(id);
            }
        }
        if self.nodes.iter().any(|n| n.physics != "none") {
            physics::scene_gravity(&mut world, self.gravity[0], self.gravity[1]);
            for n in &self.nodes {
                if n.physics != "none" {
                    physics::attach(
                        &mut world,
                        ids[&n.id].to_bits() as i64,
                        n.physics == "dynamic",
                    )
                    .map_err(|e| anyhow!("{e}"))?;
                }
            }
        }
        Ok(world)
    }
}

pub fn bind(engine: &mut rhai::Engine, world: &Shared) {
    let w = world.clone();
    engine.register_fn(
        "scene_entity",
        move |id: i64| -> Result<i64, Box<rhai::EvalAltResult>> {
            let mut w = w.lock().unwrap();
            let result = w
                .query::<(Entity, &Key)>()
                .iter(&w)
                .find(|(_, k)| k.0 == id)
                .map(|(e, _)| e.to_bits() as i64);
            result.ok_or_else(|| "Нет объекта сцены с этим ID".into())
        },
    );
}

fn file(root: &Path, manifest: &serde_json::Value) -> Result<PathBuf> {
    let name = manifest["scene"]
        .as_str()
        .ok_or_else(|| anyhow!("В base.json нет поля scene. Создайте проект через «+ Сцена»"))?;
    ensure!(
        name != "base.json" && name.ends_with(".json"),
        "Нужен отдельный файл сцены .json"
    );
    patch::path(root, name)
}
pub fn load(root: &Path, manifest: &serde_json::Value) -> Result<World> {
    if manifest.get("scene").is_none() {
        return Ok(World::new());
    }
    file(root, manifest)?;
    let name = manifest["scene"]
        .as_str()
        .ok_or_else(|| anyhow!("Проверьте поле scene"))?;
    crate::assets::project(root).json::<Document>(name)?.build()
}

struct Session {
    world: Shared,
    path: PathBuf,
    source: String,
    undo: Vec<String>,
    redo: Vec<String>,
}
static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn publish(world: World) -> Shared {
    let shared = Arc::new(Mutex::new(world));
    *scene::ACTIVE.lock().unwrap() = Some(shared.clone());
    shared
}
pub fn action(root: &Path, cmd: &str, data: &str) -> Result<String> {
    let manifest = serde_json::from_str(&fs::read_to_string(root.join("base.json"))?)?;
    let path = file(root, &manifest)?;
    if cmd == "edit.close" {
        let mut session = SESSION.lock().unwrap();
        if session.as_ref().is_some_and(|s| s.path == path) {
            *session = None;
        }
        return Ok(String::new());
    }
    let source = fs::read_to_string(&path)?;
    let mut doc: Document = serde_json::from_str(&source)?;
    let mut lock = SESSION.lock().unwrap();
    if cmd == "edit.start" {
        crate::STOP.store(false, std::sync::atomic::Ordering::Relaxed);
        let world = publish(doc.build()?);
        *lock = Some(Session {
            world,
            path,
            source,
            undo: vec![],
            redo: vec![],
        });
        return Ok(manifest["scene"].as_str().unwrap().into());
    }
    let session = lock
        .as_mut()
        .ok_or_else(|| anyhow!("Откройте редактор заново"))?;
    ensure!(
        session.path == path && session.source == source,
        "Сцена изменена извне. Откройте её заново"
    );
    match cmd {
        "edit.tree" => {
            return Ok(serde_json::to_string(
                &doc.nodes
                    .iter()
                    .map(|n| json!([n.id, n.parent, n.name]))
                    .collect::<Vec<_>>(),
            )?)
        }
        "edit.pick" | "edit.get" => {
            let selected = if cmd == "edit.get" {
                data.parse::<i64>()?
            } else {
                let [x, y]: [f64; 2] = serde_json::from_str(data)?;
                let mut w = session.world.lock().unwrap();
                let mut hit = 0;
                for (key, b) in w.query::<(&Key, &Body)>().iter(&w) {
                    let (s, c) = b.angle.sin_cos();
                    let (dx, dy) = (x - b.x, y - b.y);
                    let inside = if b.box_shape {
                        (c * dx + s * dy).abs() <= b.radius
                            && (c * dy - s * dx).abs() <= b.half_height
                    } else {
                        dx.hypot(dy) <= b.radius
                    };
                    if inside {
                        hit = key.0
                    }
                }
                hit
            };
            return Ok(serde_json::to_string(
                &doc.nodes.iter().find(|n| n.id == selected),
            )?);
        }
        "edit.reset" => {
            session.world = publish(doc.build()?);
            return Ok("Исходная сцена".into());
        }
        "edit.gravity" if data.is_empty() => return Ok(serde_json::to_string(&doc.gravity)?),
        "edit.gravity" => doc.gravity = serde_json::from_str(data)?,
        "edit.move" => {
            let (id, dx, dy): (i64, f64, f64) = serde_json::from_str(data)?;
            let n = doc
                .nodes
                .iter_mut()
                .find(|n| n.id == id)
                .ok_or_else(|| anyhow!("Объект не найден"))?;
            let mut world = session.world.lock().unwrap();
            let a = world
                .query::<(&Key, &Body)>()
                .iter(&world)
                .find(|(k, _)| k.0 == n.parent)
                .map(|(_, b)| b.angle)
                .unwrap_or(0.);
            let (s, c) = a.sin_cos();
            n.x += c * dx + s * dy;
            n.y += c * dy - s * dx;
        }
        "edit.put" => {
            let mut node: Node = serde_json::from_str(data)?;
            if node.id == 0 {
                node.id = doc
                    .nodes
                    .iter()
                    .map(|n| n.id)
                    .max()
                    .unwrap_or(0)
                    .max(doc.last_id)
                    .checked_add(1)
                    .ok_or_else(|| anyhow!("Нет свободного ID"))?;
                doc.last_id = node.id;
                doc.nodes.push(node);
            } else {
                let old = doc
                    .nodes
                    .iter_mut()
                    .find(|n| n.id == node.id)
                    .ok_or_else(|| anyhow!("Нет объекта"))?;
                *old = node;
            }
        }
        "edit.delete" => {
            let id = data.parse::<i64>()?;
            ensure!(
                !doc.nodes.iter().any(|n| n.parent == id),
                "Сначала переназначьте дочерние объекты"
            );
            let index = doc
                .nodes
                .iter()
                .position(|n| n.id == id)
                .ok_or_else(|| anyhow!("Нет объекта"))?;
            doc.last_id = doc.last_id.max(id);
            doc.nodes.remove(index);
        }
        "edit.undo" | "edit.redo" => {}
        _ => anyhow::bail!("Неизвестная операция сцены"),
    }
    let next = match cmd {
        "edit.undo" => session
            .undo
            .last()
            .ok_or_else(|| anyhow!("Нет изменений для отмены"))?
            .clone(),
        "edit.redo" => session
            .redo
            .last()
            .ok_or_else(|| anyhow!("Нет изменений для повтора"))?
            .clone(),
        _ => serde_json::to_string_pretty(&doc)?,
    };
    let world = serde_json::from_str::<Document>(&next)?.build()?;
    patch::write(&path, &next)?;
    match cmd {
        "edit.undo" => {
            session.undo.pop();
            session.redo.push(source);
        }
        "edit.redo" => {
            session.redo.pop();
            session.undo.push(source);
        }
        _ => {
            session.undo.push(source);
            session.redo.clear();
        }
    }
    session.source = next;
    session.world = publish(world);
    Ok("Сцена сохранена".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editor_round_trip() -> Result<()> {
        let d = tempfile::tempdir()?;
        let cmd = |op: &str, data: &str| crate::execute(d.path(), "demo", op, "main.rhai", data);
        cmd("visual", "")?;
        assert!(cmd("visual", "").is_err());
        cmd("edit.start", "")?;
        let mut n = json!({"name":"Опора","id":0,"shape":"rectangle","x":1,"y":0,"angle":std::f64::consts::FRAC_PI_2,"width":2,"height":1,"physics":"fixed","color":0});
        cmd("edit.put", &n.to_string())?;
        let mut child = json!({"name":"Мяч","id":0,"parent":1,"shape":"circle","x":3,"y":0,"width":1,"height":1,"physics":"dynamic","color":255});
        cmd("edit.put", &child.to_string())?;
        assert!(cmd("edit.pick", "[1,3]")?.contains("Мяч"));
        cmd("edit.move", "[2,2,0]")?;
        assert!(cmd("edit.pick", "[3,3]")?.contains("Мяч"));
        assert!(cmd("edit.delete", "1").is_err());
        n["id"] = json!(1);
        n["parent"] = json!(2);
        assert!(cmd("edit.put", &n.to_string()).is_err());
        child["id"] = json!(2);
        child["width"] = json!(-1);
        assert!(cmd("edit.put", &child.to_string()).is_err());
        cmd("edit.undo", "")?;
        assert!(cmd("edit.pick", "[1,3]")?.contains("Мяч"));
        cmd("edit.redo", "")?;
        let p = d.path().join("demo/scene.json");
        let before = fs::read(&p)?;
        cmd(
            "save",
            "let id=scene_entity(2);step(0.2);print(position_y(id)<3.0);",
        )?;
        assert_eq!(cmd("run", "")?, "true\n");
        assert_eq!(before, fs::read(&p)?);
        cmd("edit.reset", "")?;
        assert!(cmd("edit.pick", "[3,3]")?.contains("Мяч"));
        cmd("edit.delete", "2")?;
        assert_eq!(cmd("edit.get", "2")?, "null");
        fs::write(&p, &before)?;
        assert!(cmd("edit.undo", "").is_err());
        assert_eq!(before, fs::read(&p)?);
        Ok(())
    }
}
