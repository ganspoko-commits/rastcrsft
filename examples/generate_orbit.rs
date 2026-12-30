// Rebuild the original sprite sheet with cargo run --example generate_orbit.
use image::{Rgba, RgbaImage};
use std::f64::consts::TAU;

fn main() {
    let sheet = RgbaImage::from_fn(512, 256, |i, j| {
        let t = (i / 128 + 4 * (j / 128)) as f64 * TAU / 8.;
        let x = (i % 128) as f64 - 63.5;
        let y = (j % 128) as f64 - 63.5;
        let r = x.hypot(y);
        let a = y.atan2(x);
        let mut c = [0, 0, 0, 0];
        let mut paint = |d: f64, rgb: [u8; 3]| {
            if d < 0.5 {
                c = [rgb[0], rgb[1], rgb[2], ((0.5 - d).min(1.) * 255.) as u8];
            }
        };
        paint(r - 62., [12, 34, 58]);
        paint(r - 60., [74, 246, 225]);
        paint(r - 58., [16, 60, 78]);
        paint(r - 52., [6, 20, 44]);
        let sector = (a - t).rem_euclid(TAU / 3.);
        if sector < 1.6 {
            paint((r - 44.).abs() - 3., [43, 168, 190]);
        }
        for n in 0..3 {
            let b = t + n as f64 * TAU / 3.;
            let d = (x - 44. * b.cos()).hypot(y - 44. * b.sin());
            paint(d - 7., [255, 133, 56]);
            paint(d - 4., [255, 236, 163]);
        }
        let diamond = x.abs() + y.abs() * 0.76;
        paint(diamond - 24., [28, 175, 207]);
        paint(
            diamond - 19.,
            if x > 0. {
                [77, 252, 238]
            } else {
                [209, 255, 255]
            },
        );
        paint(diamond - 10. - 3. * t.cos(), [7, 33, 66]);
        Rgba(c)
    });
    sheet.save("examples/orbit/assets/orbit.png").unwrap();
}
