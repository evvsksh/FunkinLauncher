#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModInfo {
    pub id: u64,
    pub name: String,
    pub author: String,
    pub image_url: Option<String>,
    pub views: u64,
    pub likes: u64,
    pub downloads: Option<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct Installed {
    pub info: ModInfo,
    pub file_name: String,
    pub program: Option<String>,
    pub size: u64,
    pub installed_at: i64,
    pub last_played: Option<i64>,
}

impl Installed {
    pub fn dir(&self) -> std::path::PathBuf {
        crate::store::mods_dir().join(self.info.id.to_string())
    }
}
