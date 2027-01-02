//! Only request visible source thumbnails, one at a time. Full resolution frames
//! never enter the cache. The same view and insertion logic serves both targets.
use super::{
    form::Form,
    source_frame,
    view::{texture, Texture, Wake},
    Clip, Edit, Editor, MediaKind, Receiver,
};
use std::collections::VecDeque;
type Key = (String, std::path::PathBuf, i64);
type Pending = (Key, Receiver<Result<image::RgbaImage, String>>);
#[derive(Default)]
pub(super) struct Bin {
    entries: VecDeque<(Key, Option<Texture>)>,
    pending: Option<Pending>,
}
impl Bin {
    pub(super) fn thumbnail(&self, id: &str) -> Option<Texture> {
        self.entries.iter().find(|(key, _)| key.0 == id)?.1.clone()
    }
    fn poll(&mut self, ctx: &Wake) {
        if let Some((key, rx)) = &self.pending {
            let result = match rx.try_recv() {
                Ok(v) => v.ok(),
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => None,
            };
            let texture = result.map(|img| texture(img, ctx));
            if self.entries.len() >= 96 {
                self.entries.pop_front();
            }
            self.entries.push_back((key.clone(), texture));
            self.pending = None;
        }
    }
    pub(super) fn invalidate(&mut self, id: &str) {
        self.entries.retain(|(key, _)| key.0 != id);
        if self.pending.as_ref().is_some_and(|(k, _)| k.0 == id) {
            self.pending = None;
        }
    }
}
impl Editor {
    pub(super) fn request_thumbnail(&mut self, ctx: &Wake, id: String) {
        if self.exporting || self.is_playing() || self.bin.pending.is_some() {
            return;
        }
        let Some(asset) = self.p.assets.get(&id) else {
            return;
        };
        let key = (id, asset.path.clone(), asset.duration);
        if self.bin.entries.iter().any(|(k, _)| *k == key) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        source_frame(ctx, self, &key.0, true, 0, tx);
        self.bin.pending = Some((key, rx));
    }
    pub(super) fn media_rows(&mut self, ui: &mut Form, idle: bool, ctx: &Wake) {
        self.bin.poll(ctx);
        let search = self.media_search.to_lowercase();
        let mut insert = None;
        let mut inspect = None;
        let queued = std::rc::Rc::new(std::cell::Cell::new(false));
        let mut relink = None;
        for (id, a) in &self.p.assets {
            let path = a.path.to_string_lossy();
            if !search.is_empty() && !path.to_lowercase().contains(&search) {
                continue;
            }
            let key = (id.clone(), a.path.clone(), a.duration);
            let found = self.bin.entries.iter().find(|(k, _)| *k == key);
            let missing = found.is_none()
                && self.bin.pending.is_none()
                && a.generator.is_none()
                && a.kind != MediaKind::Audio
                && !self.is_playing()
                && idle;
            let name = a
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let (add, replace, open) = ui.source(
                id,
                name,
                format!(
                    "{}   ·   {:.2} s",
                    match &a.generator {
                        Some(g) if g.title.is_some() => "Title",
                        Some(_) => "Shape",
                        None => match a.kind {
                            MediaKind::Audio => "Audio",
                            MediaKind::Video => "Video",
                            _ => "Image",
                        },
                    },
                    super::seconds(a.duration)
                ),
                a.generator.as_ref(),
                a.kind == MediaKind::Audio,
                found.and_then(|(_, t)| t.as_ref()),
                missing.then(|| queued.clone()),
            );
            if idle && open {
                inspect = Some(id.clone());
            }
            if idle && add {
                insert = Some((id.clone(), a.duration))
            }
            if idle && replace && a.generator.is_none() {
                relink = Some(id.clone())
            }
        }
        if let Some(id) = relink {
            self.pick_media(&ctx, Some(&id));
        }
        if let Some(id) = inspect {
            self.inspect_source(id);
        }
        if let Some((id, duration)) = insert {
            self.insert_source(id, 0, duration);
        }
    }
    pub(super) fn insert_source(&mut self, id: String, source_in: i64, duration: i64) {
        self.place_source(id, source_in, duration, None, crate::Streams::All)
    }
    pub(super) fn place_source(
        &mut self,
        id: String,
        source_in: i64,
        duration: i64,
        target: Option<(i32, crate::assembly::Placement)>,
        streams: crate::Streams,
    ) {
        let start = self.p.fps.frame_tick(self.frame).unwrap_or(0);
        let track = if let Some((track, _)) = target {
            track
        } else {
            let Some(next) = self
                .p
                .clips
                .iter()
                .map(|c| c.track)
                .chain(self.p.tracks.keys().copied())
                .max()
                .unwrap_or(-1)
                .checked_add(1)
            else {
                self.status = "No higher track available".into();
                return;
            };
            next
        };
        let mut clip = Clip::new(self.unique("clip"), id, start, source_in, duration, track);
        clip.streams = streams;
        let Some(end) = clip.end() else {
            self.status = "Clip end overflow".into();
            return;
        };
        let mut ops = Vec::new();
        if end > self.p.duration {
            ops.push(Edit::SetDuration { duration: end });
        }
        let selected = clip.id.clone();
        ops.push(match target {
            Some((_, mode)) => Edit::PlaceShot { clip, mode },
            None => Edit::AddClip { clip },
        });
        let rev = self.revision;
        self.edit(&ops);
        if rev != self.revision {
            self.selected = Some(selected);
        }
    }
}

pub(super) fn queue_visible(
    tile: gpui::Bounds<gpui::Pixels>,
    viewport: gpui::Bounds<gpui::Pixels>,
    queued: &std::cell::Cell<bool>,
) -> bool {
    tile.intersects(&viewport) && !queued.replace(true)
}
