use super::extract::{dir_size, extract};
use super::verify::{find_programs, md5_of};
use super::{DOWNLOADING, EXTRACTING, Progress, VERIFYING};
use crate::{
    api::{GameBananaClient, models::File as RemoteFile},
    store::{
        self,
        structs::{Installed, ModInfo},
    },
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
};

/// Downloads and installs a mod
pub async fn install(
    client: GameBananaClient,
    info: ModInfo,
    remote: RemoteFile,
    progress: Arc<Progress>,
) -> Result<Installed> {
    static ATTEMPT: AtomicU64 = AtomicU64::new(0);
    let attempt = ATTEMPT.fetch_add(1, Relaxed);
    let staging = store::mods_dir().join(format!(".staging-{}-{attempt}", info.id));
    let result = run(client, info, remote, progress, &staging).await;
    let _ = fs::remove_dir_all(&staging);
    result
}

/// Runs the install pipeline in a staging directory
async fn run(
    client: GameBananaClient,
    info: ModInfo,
    remote: RemoteFile,
    progress: Arc<Progress>,
    staging: &Path,
) -> Result<Installed> {
    // Download the archive
    progress.check()?;
    let url = remote
        .download_url
        .context("this file has no download link")?;
    let file_name = remote.name.unwrap_or_else(|| "mod".into());
    let download = staging.join("download.bin");
    progress.phase.store(DOWNLOADING, Relaxed);
    progress.total.store(remote.size.unwrap_or(0), Relaxed);
    let shared = progress.clone();
    client
        .download_file(&url, &download, move |done, total| {
            shared.done.store(done, Relaxed);
            if let Some(total) = total {
                shared.total.store(total, Relaxed);
            }
            !shared.cancelled.load(Relaxed)
        })
        .await?;

    // Verify, extract, and install the archive
    let staging = staging.to_owned();
    tokio::task::spawn_blocking(move || {
        if let Some(expected) = remote.md5 {
            progress.phase.store(VERIFYING, Relaxed);
            ensure!(
                md5_of(&download)?.eq_ignore_ascii_case(&expected),
                "the download is corrupted (checksum mismatch), try again"
            );
        }
        progress.check()?;
        progress.phase.store(EXTRACTING, Relaxed);
        let files = staging.join("files");
        extract(&download, &files, &file_name, progress.clone())?;
        progress.check()?;

        let dir = store::mods_dir().join(info.id.to_string());
        replace_dir(&files, &dir)?;
        let program = find_programs(&dir)
            .first()
            .map(|p| p.path.to_string_lossy().into_owned());
        Ok(Installed {
            size: dir_size(&dir),
            program,
            file_name,
            installed_at: store::now(),
            last_played: None,
            info,
        })
    })
    .await?
}

/// Replaces the installed mod directory with the extracted files
fn replace_dir(new: &Path, target: &Path) -> Result<()> {
    // Keep a backup until the new directory is in place
    let old = target.with_extension("old");
    let _ = fs::remove_dir_all(&old);
    if target.exists() {
        fs::rename(target, &old).context("close the game before reinstalling it")?;
    }
    if let Err(error) = fs::rename(new, target) {
        let _ = fs::rename(&old, target);
        return Err(error.into());
    }
    let _ = fs::remove_dir_all(old);
    Ok(())
}
