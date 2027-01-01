use editor_core::{
    frame_plan, roto, templates::Recipe, Asset, Clip, MediaKind, Project, Rate,
    TICKS_PER_SECOND as SEC,
};

fn example() -> Recipe {
    serde_json::from_str(include_str!("../../../examples/subject-switch.json")).unwrap()
}

fn fixture() -> Project {
    let mut p = Project::new(640, 360, Rate { num: 30, den: 1 }, 5 * SEC);
    p.version = 4;
    for (id, t, d) in [("person", 0, 3 * SEC), ("game", 3 * SEC, 2 * SEC)] {
        p.assets.insert(
            id.into(),
            Asset {
                path: format!("{id}.mp4").into(),
                kind: MediaKind::Video,
                duration: 10 * SEC,
                has_audio: true,
                generator: None,
            },
        );
        p.clips.push(Clip::new(id.into(), id.into(), t, SEC, d, 0));
    }
    p.clips[0].roto = Some(roto::Matte {
        width: 2,
        height: 1,
        invert: false,
        passthrough: true,
        frames: vec![roto::Frame {
            start: SEC,
            end: 4 * SEC,
            alpha: roto::encode(&[0, 255]).unwrap(),
        }],
    });
    p
}

#[test]
fn composite_preserves_source_clock_and_unwinds_as_one_edit() {
    let mut p = fixture();
    let original = serde_json::to_vec(&p).unwrap();
    let plan = example().plan(&p).unwrap();
    assert_eq!(plan.start, 5 * SEC);
    assert_eq!(plan.end, 10 * SEC - 256000);
    let undo = p.apply_with_history(&plan.edits).unwrap();
    assert_eq!(original, serde_json::to_vec(&undo).unwrap());
    assert_eq!(p.clips.len(), 7);
    assert!(p.clips[..2].iter().all(|c| c.gain == 1.));
    assert!(p.clips[2..]
        .iter()
        .all(|c| c.gain == 0. || p.assets[&c.asset].generator.is_some()));
    let layers = frame_plan::samples_at(&p, plan.start + SEC).unwrap();
    assert_eq!(
        layers.iter().map(|c| c.clip.as_str()).collect::<Vec<_>>(),
        [
            "switch-1-plate",
            "switch-1-headline",
            "switch-1-accent",
            "switch-1-subject"
        ]
    );
    assert_eq!(layers[0].source_tick, 2 * SEC);
    assert_eq!(layers[3].source_tick, layers[0].source_tick);
    assert!(p.clips[3].roto.is_none());
    assert!(p.clips[6].roto.is_some());
    assert_eq!(
        p.clips[3].effects[0].amount.sample(plan.peak - plan.start),
        0.85
    );
    let late = frame_plan::samples_at(&p, plan.peak + 64000).unwrap();
    assert_eq!(late[0].opacity, 255);
    assert_eq!(late[1].opacity, 0);
    assert!((1..255).contains(&late[2].opacity));
    let restored: Project = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored.duration, plan.end);
}

#[test]
fn reusable_bindings_and_exact_peak() {
    let mut p = fixture();
    let Recipe::SubjectSwitch(mut t) = example();
    t.peak_tick = Some(4 * SEC + 37);
    let first = t.plan(&p).unwrap();
    assert_eq!(first.peak, 4 * SEC + 37);
    p.apply(&first.edits).unwrap();
    t.peak_tick = None;
    t.accent = "THREE".into();
    t.incoming = "switch-1-incoming".into();
    let next = t.plan(&p).unwrap();
    assert_eq!(next.start, first.end);
    p.apply(&next.edits).unwrap();
    let title = |id: &str| {
        &p.assets[id]
            .generator
            .as_ref()
            .unwrap()
            .title
            .as_ref()
            .unwrap()
            .text
    };
    assert_eq!(title("switch-1-accent"), "TWO");
    assert_eq!(title("switch-2-accent"), "THREE");
}

#[test]
fn incomplete_masks_bad_timing_and_unknown_fields_fail_closed() {
    let mut p = fixture();
    let Recipe::SubjectSwitch(mut t) = example();
    t.peak_tick = Some(1);
    assert!(t.plan(&p).is_err());
    t.peak_tick = None;
    t.overlap_ticks = i64::MAX;
    assert!(t.plan(&p).is_err());
    let frames = &mut p.clips[0].roto.as_mut().unwrap().frames;
    frames.push(roto::Frame {
        start: 2 * SEC + 1,
        ..frames[0].clone()
    });
    frames[0].end = 2 * SEC;
    assert!(example()
        .plan(&p)
        .err()
        .unwrap()
        .to_string()
        .contains("without gaps"));
    p.clips[0].roto = None;
    assert!(example().plan(&p).is_err());
    let mut spec = serde_json::to_value(example()).unwrap();
    spec["unknown"] = true.into();
    assert!(serde_json::from_value::<Recipe>(spec).is_err());
}
