use glam::DVec3;
use godot::prelude::Vector3;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug)]
pub struct Geometry {
    pub normals: Vec<Vector3>,
    pub min: Vector3,
    pub max: Vector3,
    pub area: f64,
    pub triangles: usize,
    pub degenerate: usize,
}

fn wide(v: Vector3) -> DVec3 {
    DVec3::new(v.x as f64, v.y as f64, v.z as f64)
}
fn narrow(v: DVec3) -> Vector3 {
    Vector3::new(v.x as f32, v.y as f32, v.z as f32)
}

pub fn analyze(
    vertices: &[Vector3],
    indices: &[i32],
    cancel: &AtomicBool,
) -> Result<Geometry, String> {
    let check = || {
        if cancel.load(Ordering::Relaxed) {
            Err("Cancelled")
        } else {
            Ok(())
        }
    };
    check()?;
    if vertices.is_empty() || indices.is_empty() || indices.len() % 3 != 0 {
        return Err("Expected vertices and indexed triangles".into());
    }
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = -min;
    for (i, &v) in vertices.iter().enumerate() {
        check()?;
        let p = wide(v);
        if !p.is_finite() {
            return Err(format!("vertices[{i}] is not finite"));
        }
        min = min.min(p);
        max = max.max(p);
    }
    let mut sums = vec![DVec3::ZERO; vertices.len()];
    let mut area = 0.0;
    let mut degenerate = 0;
    for (i, tri) in indices.chunks_exact(3).enumerate() {
        check()?;
        let ids = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        for (j, id) in ids.iter().enumerate() {
            if *id >= vertices.len() {
                return Err(format!("indices[{}] = {} out of range", 3 * i + j, tri[j]));
            }
        }
        let [a, b, c] = ids.map(|id| wide(vertices[id]));
        // Godot front faces are clockwise. Cross magnitude gives twice the area.
        let normal = (c - a).cross(b - a);
        if normal == DVec3::ZERO {
            degenerate += 1;
            continue;
        }
        area += normal.length() * 0.5;
        for id in ids {
            sums[id] += normal;
        }
    }
    let mut normals = Vec::with_capacity(vertices.len());
    for n in sums {
        check()?;
        normals.push(narrow(n.normalize_or_zero()));
    }
    Ok(Geometry {
        normals,
        min: narrow(min),
        max: narrow(max),
        area,
        triangles: indices.len() / 3,
        degenerate,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const V: [Vector3; 4] = [Vector3::ZERO, Vector3::UP, Vector3::RIGHT, Vector3::BACK];
    #[test]
    fn clockwise_and_weighted() {
        let mut points = V;
        points[3].z = 2.;
        let g = analyze(
            &points,
            &[0, 1, 2, 0, 2, 3, 1, 1, 1],
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(g.area, 1.5);
        assert_eq!(g.degenerate, 1);
        assert_eq!(g.normals[1], Vector3::BACK);
        assert!((g.normals[0].y - 2. * g.normals[0].z).abs() < 1e-6);
        assert_eq!(g.max, Vector3::new(1., 1., 2.));
    }
    #[test]
    fn malformed_and_cancelled() {
        let flag = AtomicBool::new(false);
        for ids in [&[0, 1][..], &[0, 1, -1], &[4, 0, 0], &[]] {
            assert!(analyze(&V, ids, &flag).is_err());
        }
        let mut bad = V;
        bad[1].y = f32::NAN;
        assert!(analyze(&bad, &[0, 1, 2], &flag).is_err());
        assert!(analyze(&V, &[0, 1, 2], &AtomicBool::new(true)).is_err());
    }
    #[test]
    fn extreme_scale_and_unused_vertex() {
        let mut points = V;
        points[1].y = f32::MAX;
        points[2].x = f32::MAX;
        let g = analyze(&points, &[0, 1, 2], &AtomicBool::new(false)).unwrap();
        assert!(g.area.is_finite());
        assert_eq!(g.normals[0], Vector3::BACK);
        assert_eq!(g.normals[3], Vector3::ZERO);
    }
}
