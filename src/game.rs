use crate::{
    installer::{Kind, kind_of, tail},
    store,
};
use anyhow::{Context, Result};
use std::{
    path::{Path, PathBuf},
    process::{ExitStatus, Stdio},
    time::SystemTime,
};
use tokio::{process::Command, sync::oneshot};

#[derive(Clone, Debug)]
pub struct CrashReport {
    pub title: String,
    pub summary: String,
    pub details: String,
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl CrashReport {
    pub fn new(title: String, summary: String, extra: &str) -> Self {
        let details = redact(&format!(
            "{title}\n{summary}\nFunkin Launcher {} on {} {}\n\n{extra}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
        ));
        Self {
            title,
            summary: redact(&summary),
            details,
        }
    }
}

fn redact(text: &str) -> String {
    match dirs::home_dir() {
        Some(home) if home.components().count() > 1 => {
            let home = home.to_string_lossy();
            text.replace(home.as_ref(), "~")
                .replace(&home.replace('\\', "/"), "~")
        }
        _ => text.to_owned(),
    }
}

/// Finds wine if exists
pub fn wine_path(custom: Option<&str>) -> Option<PathBuf> {
    let configured = custom
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("FUNKIN_WINE").map(PathBuf::from));
    if let Some(configured) = configured {
        return find_executable(&configured);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .flat_map(|dir| [dir.join("wine"), dir.join("wine64")])
        .find(|candidate| is_executable(candidate))
}

/// Finds all executable files
fn find_executable(path: &Path) -> Option<PathBuf> {
    if path.components().count() > 1 || path.is_absolute() {
        return is_executable(path).then(|| path.to_owned());
    }
    let search = std::env::var_os("PATH")?;
    std::env::split_paths(&search)
        .map(|dir| dir.join(path))
        .find(|candidate| is_executable(candidate))
}

fn is_executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        return std::fs::metadata(path)
            .is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0);
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Builds the command used to launch a mod program
fn command_for(program: &Path, custom_wine: Option<&str>) -> Result<Command> {
    let kind = kind_of(program).context("the program is missing or is not executable")?;
    let dir = program.parent().context("the program has no folder")?;
    // Run Windows programs through Wine on other platforms
    let mut command = if kind == Kind::Pe && !cfg!(windows) {
        let wine = wine_path(custom_wine)
            .context("this mod is for Windows only. Install Wine to play it")?;
        let mut command = Command::new(wine);
        command.arg(program);
        command
    } else {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755))?;
        }
        Command::new(program)
    };
    command.current_dir(dir);
    // Let Linux platforms find libraries shipped with the mod
    if cfg!(target_os = "linux") {
        let mut libraries = dir.as_os_str().to_owned();
        if let Some(existing) = std::env::var_os("LD_LIBRARY_PATH") {
            libraries.push(":");
            libraries.push(existing);
        }
        command.env("LD_LIBRARY_PATH", libraries);
    }
    Ok(command)
}

/// Runs the mod
pub async fn run(
    id: u64,
    title: String,
    program: PathBuf,
    custom_wine: Option<String>,
    stop: oneshot::Receiver<()>,
) -> Option<CrashReport> {
    let log = store::logs_dir().join(format!("{id}.log"));
    let started = SystemTime::now(); //timestamp
    let spawned = (|| -> Result<_> {
        let out = std::fs::File::create(&log)?;
        Ok(command_for(&program, custom_wine.as_deref())?
            .stdin(Stdio::null())
            .stdout(out.try_clone()?)
            .stderr(out)
            .spawn()?)
    })();

    // crash handling
    let failed = |summary: String| {
        Some(CrashReport::new(
            format!("{title} stopped unexpectedly"),
            summary,
            &format!(
                "Program: {}\n\nLast output:\n{}",
                program.display(),
                tail(&log, 12000) // last 12k lines
            ),
        ))
    };
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => return failed(format!("Could not start the game: {error:#}")),
    };
    let status = tokio::select! {
        status = child.wait() => status,
        Ok(()) = stop => {
            let _ = child.kill().await;
            return None;
        }
    };
    let engine_log = program
        .parent()
        .and_then(|dir| newest_crash_log(dir, started));
    let summary = match status {
        Ok(status) if status.success() && engine_log.is_none() => return None,
        Ok(status) => describe(status),
        Err(error) => format!("Lost track of the game: {error}"),
    };
    let mut report = failed(summary)?;
    if let Some(path) = engine_log {
        report.details += &redact(&format!("\n\nGame crash log:\n{}", tail(&path, 12_000)));
    }
    Some(report)
}

/// Finds the newest crash log in the crash directory
fn newest_crash_log(dir: &Path, since: SystemTime) -> Option<PathBuf> {
    std::fs::read_dir(dir.join("crash"))
        .ok()?
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .filter(|(modified, _)| *modified >= since)
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, path)| path)
}

fn describe(status: ExitStatus) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            let name = match signal {
                4 => "illegal instruction",
                6 => "aborted",
                8 => "arithmetic error",
                9 => "killed, possibly out of memory",
                11 => "segmentation fault",
                15 => "terminated",
                _ => "signal",
            };
            return format!("The game was ended by signal {signal} ({name}).");
        }
    }
    let code = status.code().unwrap_or(-1);
    let hint = match code as u32 {
        0 => return "The game wrote a crash log.".into(),
        0xC000_0005 => " (access violation)",
        0xC000_001D => " (illegal instruction)",
        0xC000_00FD => " (stack overflow)",
        0xC000_0135 => " (a required DLL is missing)",
        0xC000_0409 => " (stack buffer overrun)",
        127 => " (a required library or command was not found)",
        _ => "",
    };
    if code < 0 {
        format!("The game exited with code 0x{:08X}{hint}.", code as u32)
    } else {
        format!("The game exited with code {code}{hint}.")
    }
}

/// Creates a crash report text file in the logs directory when program panics.
pub fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let report = format!("{info}\n\n{}", std::backtrace::Backtrace::force_capture());
        let _ = std::fs::create_dir_all(store::logs_dir()); // ensure logs dir exists
        let _ = std::fs::write(
            store::logs_dir().join(format!(
                "crash-report-{}.txt",
                now() // unix timestamp
            )),
            report,
        );
        default(info);
    }));
}

/// Takes the last launcher crash report
pub fn take_launcher_crash() -> Option<CrashReport> {
    let path = std::fs::read_dir(store::logs_dir())
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with("crash-report-") || !name.ends_with(".txt") {
                return None;
            }
            Some((entry.metadata().ok()?.modified().ok()?, entry.path()))
        })
        .max_by_key(|(modified, _)| *modified)?
        .1;
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(path);
    Some(CrashReport::new(
        "Funkin Launcher hit an error".into(),
        "This happened the last time the launcher was open.".into(),
        &text,
    ))
}
