use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

fn valid(path: &Path, hash: &str) -> bool {
    let mut digest = Sha256::new();
    fs::File::open(path)
        .and_then(|mut f| io::copy(&mut f, &mut digest))
        .is_ok()
        && format!("{:x}", digest.finalize()) == hash
}

pub(super) fn install(path: &Path, hash: &str, bytes: &[u8]) -> Result<()> {
    if valid(path, hash) {
        return Ok(());
    }
    let dir = path.parent().context("Invalid runtime path")?;
    fs::create_dir_all(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    io::copy(&mut flate2::read::ZlibDecoder::new(bytes), &mut temp)?;
    ensure!(valid(temp.path(), hash), "Embedded file checksum mismatch");
    // Two simultaneous first launches can race, including with an already loaded DLL.
    if let Err(err) = temp.persist(path) {
        if !valid(path, hash) {
            return Err(err.error.into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repairs_corruption_without_installing_bad_payloads() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("folder with spaces/tool");
        let hash = format!("{:x}", Sha256::digest(b"test"));
        let mut data = Vec::new();
        io::copy(
            &mut flate2::read::ZlibEncoder::new(&b"test"[..], Default::default()),
            &mut data,
        )
        .unwrap();
        install(&path, &hash, &data).unwrap();
        install(&path, &hash, b"unused").unwrap();
        fs::write(&path, b"bad").unwrap();
        assert!(install(&path, "wrong", &data).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"bad");
        install(&path, &hash, &data).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"test");
    }
}
