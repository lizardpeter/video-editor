use image::{Rgba, RgbaImage};
use video_editor::{
    cuts::Style,
    effects::{self, Kind},
    Asset, Clip, Edit, MediaKind, Project, Rate,
};
fn sample() -> Project {
    let mut p = Project::new(320, 180, Rate { num: 30, den: 1 }, 720000);
    for (name, has_audio) in [("base", false), ("alt", true)] {
        p.assets.insert(
            name.into(),
            Asset {
                path: name.into(),
                kind: MediaKind::Video,
                duration: 720000,
                has_audio,
                generator: None,
            },
        );
    }
    for (i, id) in ["A", "B", "C"].into_iter().enumerate() {
        p.clips.push(Clip::new(
            id.into(),
            "base".into(),
            i as i64 * 240000,
            0,
            240000,
            1,
        ));
    }
    p.validate().unwrap();
    p
}
fn pair(left: &str, right: &str, style: Option<Style>, ticks: i64) -> Edit {
    Edit::CutTransition {
        left: left.into(),
        right: right.into(),
        style,
        ticks,
        strength: 0.8,
    }
}
fn swap(t: i64) -> Edit {
    Edit::ReplaceShot {
        id: "B".into(),
        asset: "alt".into(),
        source_in: t,
    }
}
#[test]
fn paired_edges_are_reversible_and_leave_manual_effects_and_clock_intact() {
    let mut p = sample();
    let manual = Edit::AddEffect {
        id: "B".into(),
        kind: Kind::Sparks,
    };
    p.apply(&[manual]).unwrap();
    let orig = serde_json::to_value(&p).unwrap();
    let update = pair("A", "B", Some(Style::Spin), 40000);
    p.apply(&[pair("A", "B", Some(Style::Flash), 24000), update])
        .unwrap();
    assert_eq!(p.version, 3);
    assert_eq!(p.clips[1].effects.len(), 2);
    let out = &p.clips[0].effects[0];
    let inc = &p.clips[1].effects[1];
    assert_eq!(out.kind, Kind::TurnRight);
    assert_eq!(inc.kind, Kind::TurnLeft);
    assert_eq!(out.amount.sample(200000), 0.);
    assert_eq!(inc.amount.sample(40000), 0.);
    assert!((out.amount.sample(220000) - inc.amount.sample(20000)).abs() < 1e-8);
    for c in &p.clips {
        for i in 0..30 {
            assert_eq!(c.visual_tick(i * 8000), i * 8000);
        }
    }
    p.apply(&[pair("A", "B", None, 0)]).unwrap();
    assert_eq!(serde_json::to_value(&p).unwrap(), orig);
}
#[test]
fn shot_swap_is_local_and_rejects_truncation_or_lost_sound() {
    let mut p = sample();
    p.apply(&[pair("A", "B", Some(Style::PushIn), 40000)])
        .unwrap();
    let mut expected = p.clone();
    expected.clips[1].asset = "alt".into();
    expected.clips[1].source_in = 480000;
    expected.clips[1].gain = 0.;
    p.apply(&[swap(480000)]).unwrap();
    assert_eq!(
        serde_json::to_value(&p).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
    assert!(p.apply(&[swap(480001)]).is_err());
    p.clips[1].gain = 1.;
    assert!(p.apply(&[swap(0)]).is_err());
    p.clips[1].gain = 0.;
    p.tracks.entry(1).or_default().locked = true;
    assert!(p.apply(&[swap(0)]).is_err());
}
#[test]
fn invalid_pairs_roll_back_whole_batch() {
    let mut p = sample();
    let before = serde_json::to_string(&p).unwrap();
    let style = Some(Style::WhipLeft);
    for edits in [
        vec![pair("A", "C", style, 64000)],
        vec![pair("A", "B", style, 8000)],
        vec![pair("A", "B", style, 180000), pair("B", "C", style, 80000)],
        vec![swap(40000), pair("A", "B", style, i64::MAX)],
    ] {
        assert!(p.apply(&edits).is_err());
        assert_eq!(serde_json::to_string(&p).unwrap(), before);
    }
    p.tracks.entry(1).or_default().locked = true;
    assert!(p.apply(&[pair("A", "B", style, 40000)]).is_err());
}
#[test]
fn split_retains_active_edge_and_drops_inactive_half() {
    let mut p = sample();
    p.apply(&[pair("A", "B", Some(Style::Rise), 40000)])
        .unwrap();
    let before = p.clips[0].effects[0].amount.sample(220000);
    p.apply(&[Edit::SplitClip {
        id: "A".into(),
        new_id: "tail".into(),
        tick: 160000,
    }])
    .unwrap();
    assert!(p.clips[0].effects.is_empty());
    assert_eq!(p.clips[1].effects[0].amount.sample(60000), before);
    p.apply(&[pair("tail", "B", None, 0)]).unwrap();
    assert_eq!(p.version, 1);
}
#[test]
fn shutter_preserves_alpha_and_constant_color_to_the_boundary() {
    use Style::*;
    for style in [
        WhipLeft, WhipRight, Rise, Fall, PushIn, PullOut, Spin, Flash, Prism, Ripple,
    ] {
        let mut p = sample();
        p.apply(&[pair("A", "B", Some(style), 48000)]).unwrap();
        for (c, t) in [(&p.clips[0], 232000), (&p.clips[1], 0)] {
            let src = RgbaImage::from_pixel(12, 20, Rgba([36, 101, 14, 129]));
            let dst = effects::process(src.clone(), &c.effects, t).unwrap();
            assert!(dst.pixels().all(|q| q[3] == 129));
            if style != Flash {
                assert_eq!(dst, src);
            }
        }
    }
}
