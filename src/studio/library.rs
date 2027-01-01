//! Append-only local library. A record points to an immutable file snapshot.
use super::*;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub kind: String,
    pub tags: Vec<String>,
    pub notes: String,
    pub source: PathBuf,
    pub sha256: String,
    pub saved_ns: u64,
    pub object: String,
}
fn check_key(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control)
}
fn entries(root: &Path) -> Result<Vec<Entry>> {
    let mut items = vec![];
    for f in fs::read_dir(root.join("records"))? {
        let f = f?;
        if !f.file_type()?.is_file() || f.path().extension().is_none_or(|x| x != "json") {
            continue;
        }
        let e: Entry = serde_json::from_slice(&fs::read(f.path())?)?;
        ensure!(
            e.sha256.len() == 64
                && e.sha256.bytes().all(|b| b.is_ascii_hexdigit())
                && e.object.starts_with(&e.sha256)
                && e.object
                    .bytes()
                    .all(|b| b == b'.' || b.is_ascii_alphanumeric()),
            "Invalid object reference"
        );
        items.push(e);
    }
    items.sort_by_key(|e| std::cmp::Reverse(e.saved_ns));
    Ok(items)
}
fn copy(file: &Path, dest: &Path, sha: &str) -> Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(project_root(dest))?;
    std::io::copy(&mut fs::File::open(file)?, &mut temp)?;
    ensure!(
        draft::digest(temp.path())? == sha,
        "Changed source or damaged object"
    );
    temp.persist_noclobber(dest).map_err(|e| e.error)?;
    Ok(())
}
pub fn save(
    root: &Path,
    source: &Path,
    name: String,
    kind: String,
    tags: Vec<String>,
    notes: String,
) -> Result<Value> {
    ensure!(
        check_key(&name)
            && check_key(&kind)
            && tags.iter().all(|t| check_key(t))
            && notes.len() <= 4096,
        "Invalid library metadata"
    );
    let source = source.canonicalize()?;
    ensure!(source.is_file(), "Expected a source file");
    if kind == "project" {
        Project::load(&source)?;
    }
    if kind == "edits" {
        let _: Vec<Edit> = serde_json::from_slice(&fs::read(&source)?)?;
    }
    let sha256 = draft::digest(&source)?;
    let suffix = source
        .extension()
        .and_then(|x| x.to_str())
        .filter(|s| s.len() <= 15 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or("bin");
    let object = format!("{sha256}.{suffix}");
    fs::create_dir_all(root.join("objects"))?;
    fs::create_dir_all(root.join("records"))?;
    let dst = root.join("objects").join(&object);
    if dst.exists() {
        ensure!(draft::digest(&dst)? == sha256, "Damaged library object");
    } else {
        copy(&source, &dst, &sha256)?;
    }
    let saved_ns = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos())?;
    let e = Entry {
        name,
        kind,
        tags,
        notes,
        source,
        sha256,
        saved_ns,
        object,
    };
    write_new(&root.join("records").join(format!("{saved_ns}.json")), &e)?;
    Ok(serde_json::to_value(e)?)
}
pub fn search(
    root: &Path,
    q: &str,
    kind: Option<String>,
    restore: Option<PathBuf>,
) -> Result<Value> {
    let q = q.to_lowercase();
    let results: Vec<_> = entries(root)?
        .into_iter()
        .filter(|e| {
            kind.as_ref().is_none_or(|k| *k == e.kind)
                && q.split_whitespace().all(|v| {
                    format!(
                        "{} {} {} {} {}",
                        e.name,
                        e.kind,
                        e.tags.join(" "),
                        e.notes,
                        e.sha256
                    )
                    .to_lowercase()
                    .contains(v)
                })
        })
        .collect();
    if let Some(path) = restore {
        ensure!(
            results.len() == 1,
            "Select one record to restore. Include more search terms or the hash."
        );
        let e = &results[0];
        copy(&root.join("objects").join(&e.object), &path, &e.sha256)?;
    }
    Ok(serde_json::to_value(results)?)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshots_survive_revisions() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let input = root.join("test.json");
        let out = root.join("copy.json");
        for (v, s) in [
            ("first", "[]"),
            ("second", "[{\"op\":\"set_duration\",\"duration\":100}]"),
        ] {
            fs::write(&input, s)?;
            save(
                root,
                &input,
                "Opening".into(),
                "edits".into(),
                vec!["motion".into()],
                v.into(),
            )?;
        }
        assert!(search(root, "opening", None, Some(out.clone())).is_err());
        search(root, "Motion first", None, Some(out.clone()))?;
        assert_eq!(fs::read_to_string(&out)?, "[]");
        assert!(search(root, "second", None, Some(out)).is_err());
        Ok(())
    }
}
