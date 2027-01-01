//! Low-resolution media and rendered drafts are derived data. Never persist proxy links in a project.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
};
use tempfile::NamedTempFile;
use video_editor::{
    animation::{Curve, LayerMode},
    compositor::Acceleration,
    native_render,
};

pub fn digest(path: &Path) -> Result<String> {
    let mut f = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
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
fn resize(p: &mut Project, edge: u32) -> Result<()> {
    ensure!(
        (64..=4096).contains(&edge),
        "Draft short edge must be 64–4096 pixels"
    );
    let f = (edge as f64 / p.width.min(p.height) as f64).min(1.);
    let (w, h) = (p.width, p.height);
    let dim = |v| ((f * v as f64 / 2.).round() as u32).max(1) * 2;
    p.width = dim(w);
    p.height = dim(h);
    for c in &mut p.clips {
        scale(&mut c.x, p.width as f64 / w as f64);
        scale(&mut c.y, p.height as f64 / h as f64);
    }
    p.validate()
}
fn cached(file: &Path) -> Result<bool> {
    if !file.is_file() {
        return Ok(false);
    }
    let stamp = fs::read_to_string(file.with_extension("sha256"))
        .context("Incomplete draft cache. Choose a new cache folder.")?;
    ensure!(
        digest(file)? == stamp,
        "Damaged cache entry {}. Choose a new cache folder.",
        file.display()
    );
    Ok(true)
}
fn publish(stage: &Path, target: &Path) -> Result<()> {
    // Only publish fully encoded outputs. Concurrent writers never replace a good entry.
    let sum = digest(stage)?;
    let mut stamp = NamedTempFile::new_in(project_root(target))?;
    stamp.write_all(sum.as_bytes())?;
    fs::hard_link(stage, target)?;
    stamp
        .persist_noclobber(target.with_extension("sha256"))
        .map_err(|e| e.error)?;
    Ok(())
}
fn proxy(source: &Path, dst: &Path, edge: u32) -> Result<()> {
    let tmp = tempfile::tempdir_in(project_root(dst))?;
    let out = tmp.path().join("proxy.mp4");
    let filter = format!(
        "scale=w='if(gt(iw,ih),-2,min(iw,{edge}))':h='if(gt(iw,ih),min(ih,{edge}),-2)':flags=area"
    );
    let status = video_editor::media::command("ffmpeg")?
        .args([
            "-v",
            "error",
            "-nostdin",
            "-n",
            "-protocol_whitelist",
            "file",
            "-noautorotate",
            "-i",
        ])
        .arg(source)
        .args([
            "-map",
            "0:v:0",
            "-map",
            "0:a:0?",
            "-vf",
            &filter,
            "-fps_mode",
            "passthrough",
            "-c:v",
            "libx264",
            "-crf",
            "17",
            "-g",
            "12",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "copy",
        ])
        .arg(&out)
        .status()?;
    ensure!(status.success(), "Proxy encoder failed");
    let encoded = video_editor::native_media::probe(&out)?;
    let original = video_editor::native_media::probe(source)?;
    ensure!(
        encoded.audio == original.audio
            && encoded.video
            && encoded
                .duration_us
                .zip(original.duration_us)
                .is_some_and(|(a, b)| a.abs_diff(b) <= 2000),
        "Proxy changed duration or streams"
    );
    publish(&out, dst)
}
fn eligible(path: &Path, edge: u32) -> Result<bool> {
    let o = video_editor::media::command("ffprobe")?
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-show_streams",
            "-of",
            "json",
        ])
        .arg(path)
        .output()?;
    ensure!(o.status.success(), "Cannot inspect proxy input");
    let probe: Value = serde_json::from_slice(&o.stdout)?;
    let streams = probe["streams"].as_array().context("No streams")?;
    let Some(v) = streams.iter().find(|s| s["codec_type"] == "video") else {
        return Ok(false);
    };
    Ok(matches!(
        v["pix_fmt"].as_str(),
        Some("yuv420p" | "yuvj420p" | "yuv422p" | "yuv444p")
    ) && v["avg_frame_rate"] == v["r_frame_rate"]
        && v["start_time"].as_str().and_then(|s| s.parse::<f64>().ok()) == Some(0.)
        && v["width"]
            .as_u64()
            .unwrap_or(0)
            .min(v["height"].as_u64().unwrap_or(0))
            > edge as u64
        && v["side_data_list"]
            .as_array()
            .is_none_or(|xs| xs.iter().all(|x| x["side_data_type"] == "ICC Profile"))
        && streams
            .iter()
            .all(|s| s["codec_type"] != "audio" || s["codec_name"] == "aac"))
}

pub fn run(
    path: &Path,
    out: &Path,
    edge: u32,
    frame: Option<u64>,
    cache: Option<PathBuf>,
    mode: Acceleration,
) -> Result<Value> {
    ensure!(!out.exists(), "Output exists");
    let mut p = Project::load(path)?;
    let ext = if frame.is_some() { "png" } else { "mp4" };
    ensure!(
        out.extension().is_some_and(|v| v == ext),
        "Expected .{ext} output"
    );
    let cache = cache.unwrap_or_else(|| path.with_extension("render-cache"));
    fs::create_dir_all(&cache)?;
    let cache = cache.canonicalize()?;
    let mut hits = 0;
    let mut created = 0;
    let mut fallback = vec![];
    let mut ids = std::collections::BTreeMap::new();
    let mut key = Sha256::new();
    key.update(b"draft-v1");
    key.update(digest(&std::env::current_exe()?)?);
    key.update(digest(&video_editor::media::executable("ffmpeg")?)?);
    key.update(serde_json::to_vec(&p)?);
    key.update(format!(
        "/{edge}/{frame:?}/{mode:?}/{}",
        video_editor::native_media::version()
    ));
    resize(&mut p, edge)?;
    for (id, a) in &mut p.assets {
        if a.generator.is_some() || !p.clips.iter().any(|c| &c.asset == id) {
            continue;
        }
        let source = project_root(path).join(&a.path).canonicalize()?;
        let hash = if let Some(s) = ids.get(&source) {
            String::clone(s)
        } else {
            let s = digest(&source)?;
            ids.insert(source.clone(), s.clone());
            s
        };
        key.update(&hash);
        a.path = source.clone();
        if a.kind != MediaKind::Video {
            continue;
        }
        let f = cache.join(format!("source-v1-{hash}-{edge}.mp4"));
        if cached(&f)? {
            hits += 1;
        } else if eligible(&source, edge)? {
            if let Err(err) = proxy(&source, &f, edge) {
                fallback.push(format!("{id}: {err}"));
                continue;
            }
            created += 1;
        } else {
            fallback.push(format!("{id}: original used"));
            continue;
        }
        a.path = f;
        key.update(b"proxy");
    }
    // Fonts can also be installed outside the project. Hash actual files used by caption rasters.
    let lib = video_editor::fonts::Library::portable()?;
    for c in &p.captions {
        let id = if let Some(id) = &c.font_id {
            id.clone()
        } else {
            lib.default_id()?
        };
        key.update(lib.load(&id)?);
    }
    let cached_out = cache.join(format!("view-{:x}.{ext}", key.finalize()));
    let reused = cached(&cached_out)?;
    if !reused {
        let stage = tempfile::tempdir_in(&cache)?;
        let item = stage.path().join(format!("render.{ext}"));
        if let Some(n) = frame {
            native_render::preview(&p, path, &item, n, mode)?
        } else {
            native_render::render(&p, path, &item, mode)?
        }
        publish(&item, &cached_out)?;
    }
    let mut tmp = NamedTempFile::new_in(project_root(out))?;
    std::io::copy(&mut File::open(&cached_out)?, &mut tmp)?;
    tmp.persist_noclobber(out).map_err(|e| e.error)?;
    Ok(
        json!({"width":p.width,"height":p.height,"preview_only":true,"frame":frame,"proxy_hits":hits,"proxies_created":created,"render_hit":reused,"originals":fallback,"cache":cache}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pixel_motion_scales() {
        let mut x = Curve::constant(99.);
        x.set_key(video_editor::animation::Keyframe {
            tick: 4000,
            value: 9.,
            easing: Default::default(),
        });
        scale(&mut x, 1. / 3.);
        assert_eq!(x.default, 33.);
        assert_eq!(x.sample(4000), 3.);
    }
    #[test]
    fn reject_damaged_cache() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let a = dir.path().join("a");
        let b = dir.path().join("b.mp4");
        fs::write(&a, b"first")?;
        publish(&a, &b)?;
        assert!(cached(&b)?);
        fs::write(&b, b"second")?;
        assert!(cached(&b).is_err());
        Ok(())
    }
}
