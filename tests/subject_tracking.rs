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
