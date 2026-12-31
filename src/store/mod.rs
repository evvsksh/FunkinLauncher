pub mod structs;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::path::PathBuf;
use structs::{Installed, ModInfo};

pub fn root() -> PathBuf {
    std::env::var_os("FUNKIN_LAUNCHER_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dirs::data_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join("FunkinLauncher")
        })
}

pub fn images_dir() -> PathBuf {
    root().join("cache").join("images")
}

pub fn crash_dir() -> PathBuf {
    root().join("crash")
}

pub fn mods_dir() -> PathBuf {
    root().join("mods")
}

pub fn logs_dir() -> PathBuf {
    root().join("logs")
}

pub fn pids_file() -> PathBuf { root().join("pids.txt") }

pub fn read_live_pids() -> Vec<(u64, u32)> {
    let path = pids_file();
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    let mut live = Vec::new();
    for line in content.lines() {
        let Some((id, pid)) = line.split_once(' ') else { continue };
        let (Ok(id), Ok(pid)) = (id.parse::<u64>(), pid.parse::<u32>()) else { continue };
        #[cfg(target_os = "linux")]
        let alive = PathBuf::from(format!("/proc/{pid}")).is_dir();
        #[cfg(not(target_os = "linux"))]
        let alive = false;
        if alive { live.push((id, pid)); }
    }
    let data = live.iter().map(|(id,pid)| format!("{id} {pid}\n")).collect::<String>();
    let _ = std::fs::write(path, data);
    live
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub struct Store(Connection);

impl Store {
    pub fn open() -> Result<Self> {
        // create all directories
        for dir in [images_dir(), mods_dir(), logs_dir(), crash_dir()] {
            std::fs::create_dir_all(&dir)
                .with_context(|| format!("could not create {}", dir.display()))?;
        }
        Self::with(Connection::open(root().join("launcher.db"))?)
    }

    /// Runs the initial queries
    fn with(db: Connection) -> Result<Self> {
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA cache_size = -512;
             CREATE TABLE IF NOT EXISTS installed (
                 mod_id INTEGER PRIMARY KEY,
                 name TEXT NOT NULL,
                 author TEXT NOT NULL,
                 image_url TEXT,
                 views INTEGER NOT NULL,
                 likes INTEGER NOT NULL,
                 downloads INTEGER,
                 file_name TEXT NOT NULL,
                 program TEXT,
                 size INTEGER NOT NULL,
                 installed_at INTEGER NOT NULL,
                 last_played INTEGER
             );
             CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )?;
        Ok(Self(db))
    }

    /// Saves a new installed query
    pub fn save(&self, m: &Installed) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO installed VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                m.info.id as i64,
                m.info.name,
                m.info.author,
                m.info.image_url,
                m.info.views as i64,
                m.info.likes as i64,
                m.info.downloads.map(|d| d as i64),
                m.file_name,
                m.program,
                m.size as i64,
                m.installed_at,
                m.last_played,
            ],
        )?;
        Ok(())
    }

    /// Returns the installed data if exists
    pub fn installed(&self) -> Result<Vec<Installed>> {
        fn read(r: &Row) -> rusqlite::Result<Installed> {
            Ok(Installed {
                info: ModInfo {
                    id: r.get::<_, i64>(0)? as u64,
                    name: r.get(1)?,
                    author: r.get(2)?,
                    image_url: r.get(3)?,
                    views: r.get::<_, i64>(4)? as u64,
                    likes: r.get::<_, i64>(5)? as u64,
                    downloads: r.get::<_, Option<i64>>(6)?.map(|d| d as u64),
                },
                file_name: r.get(7)?,
                program: r.get(8)?,
                size: r.get::<_, i64>(9)? as u64,
                installed_at: r.get(10)?,
                last_played: r.get(11)?,
            })
        }
        let mut statement = self.0.prepare("SELECT * FROM installed")?;
        let rows = statement.query_map([], read)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Removes a installed query from the table
    pub fn remove(&self, id: u64) -> Result<()> {
        self.0
            .execute("DELETE FROM installed WHERE mod_id = ?1", [id as i64])?;
        Ok(())
    }

    /// Gets the value of the requested setting
    pub fn setting(&self, key: &str) -> Option<String> {
        self.0
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
            .ok()
            .flatten()
    }

    /// Sets a setting
    pub fn set_setting(&self, key: &str, value: &str) {
        if let Err(error) = self.0.execute(
            "INSERT OR REPLACE INTO settings VALUES (?1, ?2)",
            [key, value],
        ) {
            tracing::warn!(%error, key, "could not save setting");
        }
    }
}

const THUMB: (u32, u32) = (480, 232);

/// Requests or uses a cached thumbnail image
pub async fn thumbnail(http: reqwest::Client, id: u64, url: String) -> Result<image::RgbaImage> {
    let path = images_dir().join(format!("{id}.jpg")); // jpeg is much smaller than png
    let cached = tokio::fs::read(&path).await.ok(); // returns true if already exists
    let fresh = cached.is_none();

    // fetches the image if needed
    let bytes = match cached {
        Some(bytes) => bytes,
        None => {
            let response = http.get(url).send().await?.error_for_status()?;
            anyhow::ensure!(
                response.content_length().unwrap_or(0) < 5000000, // 5MB
                "image is too large"
            );
            response.bytes().await?.to_vec()
        }
    };

    tokio::task::spawn_blocking(move || {
        let mut picture = image::load_from_memory(&bytes)?;

        // if not cached
        if fresh {
            picture = picture.resize_to_fill(THUMB.0, THUMB.1, image::imageops::Triangle);
            let mut jpeg = Vec::new();
            picture.to_rgb8().write_to(
                &mut std::io::Cursor::new(&mut jpeg),
                image::ImageFormat::Jpeg,
            )?;
            let part = path.with_extension("part");
            std::fs::write(&part, jpeg)?;
            std::fs::rename(part, &path)?;
        }

        let mut pixels = picture.into_rgba8();
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        Ok(pixels)
    })
    .await?
}
