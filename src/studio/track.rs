use super::*;
use video_editor::follow::{self, Guide, Guided, Output};

#[derive(clap::Args)]
pub struct Request {
    project: PathBuf,
    draft: PathBuf,
    edits: PathBuf,
    #[arg(long)]
    source: String,
    /// Normalized left,top,width,height in the full composition.
    #[arg(long, value_delimiter = ',', required = true)]
    rect: Vec<f64>,
    /// Absolute frame index, starting at zero.
    #[arg(long)]
    first: u64,
    #[arg(long)]
    frames: usize,
    /// Retry up to this many missing frames (0–12). Zero stops immediately.
    #[arg(long, default_value_t = 0)]
    recover: usize,
    /// JSON array of {frame, rect} corrections in increasing absolute frame order.
    #[arg(long)]
    guides: Option<PathBuf>,
    #[arg(long)]
    id: String,
    /// Follow the subject with an existing overlay instead of creating a matte.
    #[arg(long,conflicts_with_all=["track","cover","opacity","feather"])]
    attach: Option<String>,
    /// Destination for the new spotlight or cover.
    #[arg(long, required_unless_present = "attach")]
    track: Option<i32>,
    #[arg(long,conflicts_with_all=["opacity","feather"])]
    cover: bool,
    #[arg(long)]
    opacity: Option<f64>,
    #[arg(long)]
    feather: Option<f64>,
}
pub fn run(req: Request) -> Result<Value> {
    let p = Project::load(&req.project)?;
    ensure!(
        p.duration <= 900 * 240000 && (2..=follow::LIMIT).contains(&req.frames),
        "Track 2–600 frames in a project up to 15 minutes"
    );
    let rect = req
        .rect
        .try_into()
        .map_err(|_| anyhow::anyhow!("Expected --rect x,y,width,height"))?;
    let end = req
        .first
        .checked_add(req.frames as u64)
        .context("Frame overflow")?;
    let c = p
        .clips
        .iter()
        .find(|c| c.id == req.source)
        .context("Unknown source")?;
    ensure!(
        p.fps.frame_tick(req.first)? >= c.start && p.fps.frame_tick(end - 1)? < c.end().unwrap(),
        "Stay within the source clip"
    );
    let output = match (req.attach, req.track) {
        (Some(target), None) => Output::Attach { target },
        (None, Some(track)) if req.cover => Output::Cover { track },
        (None, Some(track)) => Output::Spotlight {
            track,
            opacity: req.opacity.unwrap_or(0.6),
            feather: req.feather.unwrap_or(0.025),
        },
        _ => anyhow::bail!("Choose --attach or --track"),
    };
    let guides: Vec<Guide> = match req.guides {
        Some(file) => serde_json::from_slice(&fs::read(file)?)?,
        None => vec![],
    };
    ensure!(req.recover <= 12, "Recovery must be 0–12 frames");
    let mut previous = req.first;
    for guide in &guides {
        ensure!(
            guide.frame > previous && guide.frame < end,
            "Order guides after the first frame inside this pass"
        );
        previous = guide.frame;
    }
    let draft = req.draft.canonicalize()?;
    let (hash, pts) = study::check_draft(&p, &draft)?;
    ensure!(end <= pts.len() as u64, "Draft too short");
    let (w, h) = follow::resolution(&p);
    let size = w * h * 3 * req.frames;
    let filter = format!(
        "trim=start_frame={}:end_frame={end},scale={w}:{h}:flags=area,format=rgb24",
        req.first
    );
    let data = study::raw(
        &draft,
        &[
            "-map",
            "0:v:0",
            "-an",
            "-vf",
            &filter,
            "-fps_mode",
            "passthrough",
            "-f",
            "rawvideo",
        ],
        size,
    )?;
    ensure!(
        data.len() == size && draft::digest(&draft)? == hash,
        "Decode mismatch or draft changed"
    );
    let mut images = data.chunks_exact(w * h * 3);
    let mut tracker = Guided::new(&p, req.first, rect, images.next().unwrap(), req.recover)?;
    let mut next = guides.into_iter().peekable();
    let mut active = true;
    for (i, frame) in images.enumerate() {
        if next
            .peek()
            .is_some_and(|g| g.frame == req.first + 1 + i as u64)
        {
            tracker.correct(&p, next.next().unwrap(), frame)?;
            active = true;
        } else if active {
            active = tracker.step(frame)?;
            if !active && next.peek().is_none() {
                break;
            }
        }
    }
    let path = &tracker.report;
    let count = path.path.points.len();
    ensure!(
        count > 1,
        "Lost subject on frame {}. Choose a more distinctive detail",
        req.first + 1
    );
    let ops = tracker.edits(&p, &req.source, &req.id, output)?;
    write_new(&req.edits, &ops)?;
    Ok(
        json!({"draft_sha256":hash,"requested":req.frames,"tracked":count-path.interpolated.len(),"covered":count,"first_unmatched":path.path.stop.as_ref().map(|_|req.first+count as u64),"path":path}),
    )
}
