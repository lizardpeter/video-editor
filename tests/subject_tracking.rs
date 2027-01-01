use video_editor::{
    follow::{Output, Path, Point, Tracker},
    Clip, Edit, Project, Rate,
};

fn project() -> Project {
    let mut p: Project = serde_json::from_str(include_str!("../examples/follow.json")).unwrap();
    p.fps = Rate {
        num: 30000,
        den: 1001,
    };
    p.validate().unwrap();
    p
}
fn image_at(left: usize, red: bool) -> Vec<u8> {
    let mut data = vec![80; 320 * 180 * 3];
    for y in 65..75 {
        for x in left..left + 10 {
            let j = (y * 320 + x) * 3;
            let color = if red { [240, 10, 10] } else { [240, 240, 240] };
            data[j..j + 3].copy_from_slice(&color);
        }
    }
    data
}
#[test]
fn translation_loss_and_ambiguity() {
    let p = project();
    for red in [false, true] {
        let rect = [0.25, 60. / 180., 20. / 320., 20. / 180.];
        let start = || Tracker::new(&p, 0, rect, &image_at(85, red)).unwrap();
        let mut t = start();
        for i in 1..=8 {
            assert!(t.step(&image_at(85 + 4 * i, red)).unwrap());
            assert!((t.path.points[i].x - (90. + 4. * i as f64) / 320.).abs() < 1e-6);
        }
        assert!(!t.step(&vec![80; 320 * 180 * 3]).unwrap());
        assert_eq!(t.path.points.len(), 9);
        assert!(t.step(&image_at(85, red)).is_err());
        let mut t = start();
        let mut two = image_at(72, red);
        let other = image_at(98, red);
        for y in 60..80 {
            let s = (y * 320 + 90) * 3;
            two[s..s + 90].copy_from_slice(&other[s..s + 90]);
        }
        assert!(!t.step(&two).unwrap());
        assert_eq!(
            t.path.stop.as_deref(),
            Some(if red {
                "Color area changed or left the frame"
            } else {
                "Ambiguous match"
            })
        );
    }
}
#[test]
fn rejects_low_detail_and_bad_input() {
    let p = project();
    let black = vec![0; 320 * 180 * 3];
    let rect = [0.25, 0.25, 0.2, 0.2];
    assert!(Tracker::new(&p, 0, rect, &black).is_err());
    assert!(Tracker::new(&p, 0, rect, &[42]).is_err());
    assert!(Tracker::new(&p, 0, [0.9, 0.25, 0.2, 0.2], &black).is_err());
}
fn path() -> Path {
    Path {
        first: 3,
        size: [0.2, 0.3],
        points: (0..5)
            .map(|i| Point {
                x: 0.3 + 0.05 * i as f64,
                y: 0.5,
                score: 1.,
            })
            .collect(),
        stop: Some("lost".into()),
    }
}
#[test]
fn fractional_clock_and_early_stop() {
    let mut p = project();
    let ops = path()
        .edits(
            &p,
            "dot",
            "key",
            Output::Spotlight {
                track: 2,
                opacity: 0.7,
                feather: 0.04,
            },
        )
        .unwrap();
    p.apply(&ops).unwrap();
    let c = &p.clips[2];
    assert_eq!(c.start, p.fps.frame_tick(3).unwrap());
    assert_eq!(c.end(), Some(p.fps.frame_tick(8).unwrap()));
    assert!(c.mask.invert);
    for i in 0..5 {
        let local = p.fps.frame_tick(3 + i).unwrap() - c.start;
        assert!((c.mask.left.sample(local) - (0.2 + 0.05 * i as f64)).abs() < 1e-9);
    }
    assert!(path()
        .edits(&p, "dot", "new", Output::Cover { track: 2 })
        .is_err());
    p.tracks.entry(3).or_default().locked = true;
    assert!(path()
        .edits(&p, "dot", "new", Output::Cover { track: 3 })
        .is_err());
    assert!(path()
        .edits(&p, "dot", "key", Output::Cover { track: 4 })
        .is_err());
}
#[test]
fn attach_is_additive_and_reversible() {
    let mut p = project();
    let mut tag = Clip::new("tag".into(), "subject".into(), 4000, 0, 300000, 2);
    tag.x.default = 40.;
    p.clips.push(tag);
    let ops = path()
        .edits(
            &p,
            "dot",
            "tag-follow",
            Output::Attach {
                target: "tag".into(),
            },
        )
        .unwrap();
    p.apply(&ops).unwrap();
    let t = p.fps.frame_tick(7).unwrap() - 4000;
    assert!((p.clips[2].x.sample(t) - 136.).abs() < 1e-9);
    assert_eq!(p.clips[2].x.sample(0), 40.);
    p.apply(&[Edit::RemoveMotionLayer {
        id: "tag".into(),
        layer_id: "tag-follow".into(),
    }])
    .unwrap();
    assert_eq!(p.clips[2].x.sample(t), 40.);
    p.clips[1].start = 1000;
    p.clips[1].duration -= 1000;
    assert!(p.apply(&ops).is_err());
    assert!(p.clips[2].x.layers.is_empty());
}

use video_editor::follow::{Guide, Guided};

fn region(left: usize, width: usize) -> [f64; 4] {
    [
        left as f64 / 320.,
        60. / 180.,
        width as f64 / 320.,
        20. / 180.,
    ]
}

#[test]
fn short_loss_recovers_only_after_a_new_match() {
    let p = project();
    let blank = vec![80; 320 * 180 * 3];
    for red in [false, true] {
        let mut t = Guided::new(&p, 3, region(80, 20), &image_at(85, red), 2).unwrap();
        assert!(t.step(&image_at(86, red)).unwrap());
        assert!(t.step(&blank).unwrap());
        assert!(t.step(&blank).unwrap());
        assert_eq!(t.report.path.points.len(), 2);
        assert!(t.report.path.stop.is_some());
        assert!(t.step(&image_at(89, red)).unwrap());
        assert_eq!(t.report.interpolated, [5, 6]);
        assert_eq!(t.report.recovered, [7]);
        assert_eq!(t.report.path.points[2].score, 0.);
        assert!((t.report.path.points[3].x * 320. - 93.).abs() < 1e-6);
        assert_eq!(t.report.path.stop, None);
        assert!(t
            .edits(&p, "dot", "blocked", Output::Cover { track: 2 })
            .is_err());
        assert!(t.step(&blank).unwrap());
        assert!(t.step(&blank).unwrap());
        assert!(!t.step(&blank).unwrap());
        assert!(!t.step(&image_at(93, red)).unwrap());
        assert_eq!(t.report.path.points.len(), 5);
        assert!(t.report.path.stop.is_some());
    }
}

#[test]
fn correction_resumes_after_loss_and_animates_size() {
    let mut p = project();
    let mut t = Guided::new(&p, 0, region(80, 20), &image_at(85, false), 0).unwrap();
    assert!(t.step(&image_at(87, false)).unwrap());
    assert!(!t.step(&vec![80; 320 * 180 * 3]).unwrap());
    let g = Guide {
        frame: 4,
        rect: region(105, 30),
    };
    assert!(t.correct(&p, g, &[]).is_err());
    assert_eq!(t.report.guides.len(), 1);
    t.correct(&p, g, &image_at(115, false)).unwrap();
    assert_eq!(t.report.interpolated, [2, 3]);
    assert!(t.correct(&p, g, &image_at(115, false)).is_err());
    assert!(t.step(&image_at(118, false)).unwrap());
    assert_eq!(t.report.sizes.len(), 6);
    assert_eq!(t.report.sizes[2][0], 25. / 320.);
    assert_eq!(t.report.sizes[5][0], 30. / 320.);
    let ops = t
        .edits(
            &p,
            "dot",
            "light",
            Output::Spotlight {
                track: 2,
                opacity: 0.5,
                feather: 0.03,
            },
        )
        .unwrap();
    p.apply(&ops).unwrap();
    let mask = &p.clips[2].mask;
    let tick = p.fps.frame_tick(2).unwrap();
    assert!((mask.right.sample(tick) - mask.left.sample(tick) - 25. / 320.).abs() < 1e-9);
    let mut tag = Clip::new("tag".into(), "subject".into(), 0, 0, 300000, 3);
    tag.scale_x.default = 0.4;
    p.clips.push(tag);
    let attach = t
        .edits(
            &p,
            "dot",
            "move",
            Output::Attach {
                target: "tag".into(),
            },
        )
        .unwrap();
    p.apply(&attach).unwrap();
    assert!((p.clips[3].scale_x.sample(tick) - 0.5).abs() < 1e-9);
    assert_eq!(p.clips[3].scale_y.sample(tick), 1.);
    assert_eq!(p.clips[3].scale_x.sample(p.fps.frame_tick(6).unwrap()), 0.4);
}

#[test]
fn guides_and_retry_bounds_are_checked() {
    let p = project();
    let rgb = image_at(85, true);
    let rect = region(80, 20);
    assert!(Guided::new(&p, 0, rect, &rgb, 13).is_err());
    let mut t = Guided::new(&p, 0, rect, &rgb, 0).unwrap();
    for frame in [0, 60, 600, u64::MAX] {
        assert!(t.correct(&p, Guide { frame, rect }, &rgb).is_err());
    }
    t.correct(&p, Guide { frame: 1, rect }, &rgb).unwrap();
    assert!(t.report.interpolated.is_empty());
    assert!(t
        .edits(&p, "dot", "cover", Output::Cover { track: 2 })
        .is_ok());
}
