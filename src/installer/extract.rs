use super::Progress;
use super::verify::kind_of;
use crate::store;
use anyhow::{Context, Result, bail};
use std::{
    fs::{self, File},
    path::Path,
    sync::{Arc, atomic::Ordering::Relaxed},
};

/// Extracts an archive into a directory
pub(super) fn extract(
    archive: &Path,
    into: &Path,
    file_name: &str,
    progress: Arc<Progress>,
) -> Result<()> {
    fs::create_dir_all(into)?;
    progress.done.store(0, Relaxed);

    // Set extraction limits
    let cancel = hivepack::extract::Cancel::new();
    let mut options = hivepack::extract::Options::default();
    options.limits.max_entries = u64::MAX;
    options.limits.max_entry_size = u64::MAX;
    options.limits.max_total_size = u64::MAX;
    options.limits.max_ratio = u64::MAX;
    options.limits.ratio_threshold = u64::MAX;
    options.names = hivepack::extract::Names::Sanitize;
    options.links = hivepack::extract::Links::Any;
    options.on_refused = hivepack::extract::OnRefused::Skip;
    options.permissions = hivepack::extract::Permissions::Preserve;
    options.overwrite = true;
    options.backslash_separator = true;
    options.cancel = Some(cancel.clone());
    let callback_progress = progress.clone();
    options.progress = Some(Arc::new(move |current| {
        callback_progress.done.store(current.entries, Relaxed);
        callback_progress
            .total
            .store(current.total_entries, Relaxed);
        if callback_progress.cancelled.load(Relaxed) {
            cancel.cancel();
        }
    }));

    // Detect the archive format before choosing an extractor
    let mut opener = hivepack::open::Opener::new(|| File::open(archive)).name(file_name);
    let opened = opener.open()?;
    let container = opened.container();
    let layers = opened.layers().to_vec();
    drop(opened);

    progress.check()?;
    // Extract supported archives or copy a standalone program
    match container {
        hivepack::open::Container::Tar => {
            hivepack::extract::extract_tar(|| Ok(opener.open()?), into, &options)?;
        }
        hivepack::open::Container::Zip if layers.is_empty() => {
            let zip = hivepack::zip::Archive::open(
                hivepack::zip::Volumes::open(archive)?,
                hivepack::zip::OpenFlags(0),
            )?;
            hivepack::extract::extract_zip(&zip, into, &options)?;
        }
        hivepack::open::Container::SevenZip if layers.is_empty() => {
            let mut seven = hivepack::sevenz::Archive::open(File::open(archive)?)?;
            hivepack::extract::extract_7z(&mut seven, into, &options)?;
        }
        hivepack::open::Container::Rar if layers.is_empty() => {
            hivepack::extract::extract_rar(
                |_| {
                    let file = File::open(archive).map_err(hivepack::rar::Error::Io)?;
                    hivepack::rar::Archive::open(file, false)
                },
                into,
                &options,
            )?;
        }
        hivepack::open::Container::Data if kind_of(archive).is_some() => {
            let name = Path::new(file_name).file_name().context("bad file name")?;
            fs::copy(archive, into.join(name))?;
        }
        _ => bail!("unsupported file type (expected zip, 7z, rar, tar.gz or a program)"),
    }
    progress.check()?;
    Ok(())
}

/// Removes leftover staging and backup directories
pub fn clean_leftovers() {
    let Ok(entries) = fs::read_dir(store::mods_dir()) else {
        return;
    };
    // Remove abandoned staging directories and recover old installs
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(".staging-") {
            let _ = fs::remove_dir_all(entry.path());
        } else if name.ends_with(".old") {
            let current = entry.path().with_extension("");
            if current.exists() {
                let _ = fs::remove_dir_all(entry.path());
            } else {
                let _ = fs::rename(entry.path(), current);
            }
        }
    }
}

/// Returns the total size of a directory
pub(super) fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(meta) if meta.is_dir() => dir_size(&entry.path()),
            Ok(meta) => meta.len(),
            Err(_) => 0,
        })
        .sum()
}
