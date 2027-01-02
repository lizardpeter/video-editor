//! A portable Windows build carries its codec SDK and command line tools.
//! Windows loads the native bridge by absolute path after integrity checks.
use super::Api;
use anyhow::{ensure, Context, Result};
use libloading::os::windows::{
    Library, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use std::{path::PathBuf, sync::OnceLock};

include!(concat!(env!("VE_BUNDLE_DIR"), "/index.rs"));

static API: OnceLock<Api> = OnceLock::new();

pub(crate) fn root() -> Result<PathBuf> {
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("Missing LOCALAPPDATA")?);
    ensure!(base.is_absolute(), "Invalid LOCALAPPDATA");
    Ok(base.join("VideoEditor/runtime").join(BUNDLE_ID))
}

pub fn init_runtime() -> Result<()> {
    let dir = root()?;
    for &(name, hash, bytes) in FILES {
        super::cache::install(&dir.join(name), hash, bytes)
            .with_context(|| format!("Cannot prepare {name} in {}", dir.display()))?;
    }
    // Never search the working directory or PATH for dependencies of the bridge.
    let library = unsafe {
        Library::load_with_flags(
            dir.join("ve_media.dll"),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        )?
    };
    let _ = API.set(unsafe { Api::load(library)? });
    Ok(())
}

pub(super) fn api() -> &'static Api {
    API.get().expect("Media runtime must initialize before use")
}
