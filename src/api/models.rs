use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Author {
    #[serde(rename = "_idRow")]
    pub id: Option<u64>,
    #[serde(rename = "_sName", default)]
    pub name: Option<String>,
    #[serde(rename = "_sProfileUrl", default)]
    pub profile_url: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Category {
    #[serde(rename = "_idRow")]
    pub id: Option<u64>,
    #[serde(rename = "_sName", default)]
    pub name: Option<String>,
    #[serde(rename = "_sModelName", default)]
    pub model_name: Option<String>,
    #[serde(rename = "_sUrl", default)]
    pub url: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct File {
    #[serde(rename = "_idRow")]
    pub id: Option<u64>,
    #[serde(rename = "_sFile", default)]
    pub name: Option<String>,
    #[serde(rename = "_nFilesize", default)]
    pub size: Option<u64>,
    #[serde(rename = "_sDownloadUrl", default)]
    pub download_url: Option<String>,
    #[serde(rename = "_tsDateAdded", default)]
    pub date_added: Option<i64>,
    #[serde(rename = "_sMd5Checksum", default)]
    pub md5: Option<String>,
    #[serde(rename = "_nDownloadCount", default)]
    pub downloads: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PreviewMedia {
    #[serde(rename = "_aImages", default)]
    pub images: Vec<Image>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Image {
    #[serde(rename = "_sType", default)]
    pub kind: Option<String>,
    #[serde(rename = "_sBaseUrl", default)]
    pub base_url: Option<String>,
    #[serde(rename = "_sFile", default)]
    pub file: Option<String>,
    #[serde(rename = "_sFile530", default)]
    pub file_530: Option<String>,
    #[serde(rename = "_sCaption", default)]
    pub caption: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Mod {
    #[serde(rename = "_idRow")]
    pub id: u64,
    #[serde(rename = "_sName", default)]
    pub name: String,
    #[serde(rename = "_sProfileUrl", default)]
    pub profile_url: Option<String>,
    #[serde(rename = "_sDescription", default)]
    pub description: Option<String>,
    #[serde(rename = "_aSubmitter", default)]
    pub author: Option<Author>,
    #[serde(rename = "_aCategory", default)]
    pub category: Option<Category>,
    #[serde(rename = "_aFiles", default)]
    pub files: Vec<File>,
    #[serde(rename = "_nDownloadCount", default)]
    pub downloads: Option<u64>,
    #[serde(rename = "_aPreviewMedia", default)]
    pub preview_media: Option<PreviewMedia>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SearchRecord {
    #[serde(rename = "_idRow")]
    pub id: u64,
    #[serde(rename = "_sModelName", default)]
    pub model_name: String,
    #[serde(rename = "_sName", default)]
    pub name: String,
    #[serde(rename = "_sProfileUrl", default)]
    pub profile_url: Option<String>,
    #[serde(rename = "_bHasFiles", default)]
    pub has_files: bool,
    #[serde(rename = "_nLikeCount", default)]
    pub likes: u64,
    #[serde(rename = "_nViewCount", default)]
    pub views: u64,
    #[serde(rename = "_aSubmitter", default)]
    pub author: Option<Author>,
    #[serde(rename = "_sInitialVisibility", default)]
    pub visibility: Option<String>,
    #[serde(rename = "_aPreviewMedia", default)]
    pub preview_media: Option<PreviewMedia>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Pagination {
    #[serde(rename = "_nRecordCount", default)]
    pub record_count: u64,
    #[serde(rename = "_nPerpage", default)]
    pub per_page: u32,
    #[serde(rename = "_bIsComplete", default)]
    pub complete: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SearchResponse {
    #[serde(rename = "_aMetadata")]
    pub metadata: Pagination,
    #[serde(rename = "_aRecords", default)]
    pub records: Vec<SearchRecord>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Post {
    #[serde(rename = "_idRow")]
    pub id: Option<u64>,
    #[serde(rename = "_sText", default)]
    pub text: Option<String>,
    #[serde(rename = "_tsDateAdded", default)]
    pub date_added: Option<i64>,
    #[serde(rename = "_aSubmitter", default)]
    pub author: Option<Author>,
}

impl PreviewMedia {
    pub fn thumbnail_url(&self) -> Option<String> {
        let image = self.images.first()?;
        let file = image.file_530.as_ref().or(image.file.as_ref())?;
        Some(format!("{}/{file}", image.base_url.as_ref()?))
    }
}
