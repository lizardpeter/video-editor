//! Scale only the render copy. Positions are in canvas pixels, while
//! source-space effects, mattes, scale factors and time remain unchanged.
use crate::{
    animation::{Curve, LayerMode},
    Project,
};
fn scale(c: &mut Curve, k: f64) {
    c.default *= k;
    for key in &mut c.keys {
        key.value *= k;
    }
    for l in &mut c.layers {
        if l.mode != LayerMode::Multiply {
            for key in &mut l.keys {
                key.value *= k;
            }
        }
    }
}

pub fn resize(p: &mut Project, width: u32, height: u32) {
    let (w, h) = (p.width, p.height);
    if (w, h) == (width, height) {
        return;
    }
    p.width = width;
    p.height = height;
    for c in &mut p.clips {
        scale(&mut c.x, width as f64 / w as f64);
        scale(&mut c.y, height as f64 / h as f64);
    }
}
/// A preview may filter at reduced source resolution. Use the original source
/// dimensions for placement. Exclude pixel-keying and fixed-size particles.
pub(crate) fn filtered(
    clip: &crate::Clip,
    image: image::RgbaImage,
    local: i64,
    divisor: u32,
) -> anyhow::Result<image::RgbaImage> {
    use crate::effects::Kind;
    let shrink = matches!(divisor, 2 | 4)
        && !clip
            .effects
            .iter()
            .any(|e| matches!(e.kind, Kind::KeyGreen | Kind::Sparks))
        && (clip.roto.is_some() || clip.effects.iter().any(|e| e.amount.sample(local) > 0.));
    let image = if shrink {
        reduce(image, divisor)
    } else {
        image
    };
    clip.filter_source(image, local)
}

// Average covered colors in premultiplied space. Partition the entire
// source so even a partial block at the right or bottom is represented.
fn reduce(src: image::RgbaImage, divisor: u32) -> image::RgbaImage {
    let (w, h) = src.dimensions();
    let (dw, dh) = (w.div_ceil(divisor), h.div_ceil(divisor));
    let mut out = image::RgbaImage::new(dw, dh);
    let bytes = src.as_raw();
    for (y, line) in out.as_mut().chunks_exact_mut(dw as usize * 4).enumerate() {
        let y = y as u32;
        let (top, bottom) = (y * h / dh, (y + 1) * h / dh);
        for (x, dst) in line.chunks_exact_mut(4).enumerate() {
            let x = x as u32;
            let (left, right) = (x * w / dw, (x + 1) * w / dw);
            let n = (bottom - top) * (right - left);
            let (mut r, mut g, mut b, mut a) = (0, 0, 0, 0);
            for row in top..bottom {
                let start = ((row * w + left) * 4) as usize;
                let end = start + ((right - left) * 4) as usize;
                for p in bytes[start..end].chunks_exact(4) {
                    let alpha = u32::from(p[3]);
                    r += u32::from(p[0]) * alpha;
                    g += u32::from(p[1]) * alpha;
                    b += u32::from(p[2]) * alpha;
                    a += alpha;
                }
            }
            if a != 0 {
                let color = |v: u32| ((v + a / 2) / a) as u8;
                dst.copy_from_slice(&[color(r), color(g), color(b), ((a + n / 2) / n) as u8]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    #[test]
    fn reduced_edges_do_not_pick_up_transparent_rgb() {
        let mut img = RgbaImage::from_pixel(5, 1, Rgba([255, 0, 0, 0]));
        img.put_pixel(4, 0, Rgba([0, 17, 255, 255]));
        let draft = reduce(img, 4);
        assert_eq!(draft.dimensions(), (2, 1));
        assert_eq!(draft.get_pixel(1, 0).0, [0, 17, 255, 85]);
        assert_eq!(draft.get_pixel(0, 0).0, [0; 4]);
    }
    #[test]
    fn draft_alpha_respects_original_source_clock() {
        use crate::roto::{encode, Frame, Matte};
        let mut clip = crate::Clip::new("c".into(), "a".into(), 0, 4000, 12000, 0);
        clip.roto = Some(Matte {
            width: 2,
            height: 1,
            invert: false,
            passthrough: false,
            frames: vec![Frame {
                start: 4000,
                end: 8000,
                alpha: encode(&[0, 255]).unwrap(),
            }],
        });
        let img = RgbaImage::from_pixel(8, 4, Rgba([255; 4]));
        let draft = filtered(&clip, img.clone(), 0, 4).unwrap();
        assert_eq!(draft.dimensions(), (2, 1));
        assert_eq!(draft.get_pixel(0, 0)[3], 0);
        assert_eq!(draft.get_pixel(1, 0)[3], 255);
        assert_eq!(
            filtered(&clip, img.clone(), 4000, 4)
                .unwrap()
                .get_pixel(1, 0)[3],
            0
        );
        assert_eq!(
            filtered(&clip, img.clone(), 0, 1).unwrap(),
            clip.filter_source(img, 0).unwrap()
        );
    }

    #[test]
    fn layered_offsets_scale_but_multipliers_stay_unitless() {
        use crate::animation::{CurveLayer, Keyframe};
        let mut curve = Curve::constant(28.);
        for (mode, value) in [
            (LayerMode::Add, 6.),
            (LayerMode::Multiply, 1.5),
            (LayerMode::Override, 12.),
        ] {
            curve.layers.push(CurveLayer {
                id: format!("{mode:?}"),
                priority: 0,
                mode,
                settings: Default::default(),
                keys: vec![Keyframe {
                    tick: 0,
                    value,
                    easing: Default::default(),
                }],
            });
        }
        scale(&mut curve, 0.5);
        assert_eq!(
            curve
                .layers
                .iter()
                .map(|l| l.keys[0].value)
                .collect::<Vec<_>>(),
            vec![3., 1.5, 6.]
        );
    }
    #[test]
    fn pixel_motion_scales() {
        let mut x = Curve::constant(99.);
        x.set_key(crate::animation::Keyframe {
            tick: 4000,
            value: 9.,
            easing: Default::default(),
        });
        scale(&mut x, 1. / 3.);
        assert_eq!(x.default, 33.);
        assert_eq!(x.sample(4000), 3.);
    }
}
