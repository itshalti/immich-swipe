use rand::seq::SliceRandom;
use reqwest::{
    Url,
    blocking::{Client, Response},
    header::{HeaderMap, HeaderValue},
    redirect::Policy,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    io::{Read, Write},
    time::Duration,
};
use tempfile::NamedTempFile;

/// Errors are stable catalog keys. Translate them only when presenting to the user.
pub type Result<T> = std::result::Result<T, &'static str>;
pub const BLOCKED: &str = "blocked";
const NETWORK: &str = "network";
const INVALID: &str = "invalid";
const KEY: &str = "key";
const URL: &str = "url";
const MEDIA: &str = "load_error";
#[derive(Clone)]
pub struct Server {
    client: Client,
    base: String,
    delete: bool,
    download: bool,
    album_access: bool,
    user_access: bool,
    key_id: Option<String>,
}
#[derive(Clone, Deserialize, Debug)]
pub struct Album {
    pub id: String,
    #[serde(rename = "albumName")]
    pub name: String,
}
#[derive(Clone, Deserialize, Debug)]
pub struct Exif {
    #[serde(rename = "fileSizeInByte")]
    pub bytes: Option<u64>,
}
#[derive(Clone, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub id: String,
    pub original_file_name: String,
    #[serde(rename = "type")]
    kind: String,
    visibility: String,
    is_trashed: bool,
    is_offline: bool,
    pub file_created_at: Option<String>,
    pub is_favorite: Option<bool>,
    pub exif_info: Option<Exif>,
}
impl Asset {
    pub fn sample(number: usize, title: &str) -> Self {
        Self {
            id: format!("demo-{number}"),
            original_file_name: title.into(),
            kind: "IMAGE".into(),
            visibility: "timeline".into(),
            is_trashed: false,
            is_offline: false,
            file_created_at: Some(format!("2026-0{}-01T12:00:00Z", number + 1)),
            is_favorite: Some(number == 1),
            exif_info: Some(Exif {
                bytes: Some((number as u64 + 1) << 20),
            }),
        }
    }
    pub fn video(&self) -> bool {
        self.kind == "VIDEO"
    }
    pub fn bytes(&self) -> Option<u64> {
        self.exif_info.as_ref()?.bytes
    }
    fn visible(&self) -> bool {
        !self.is_trashed
            && !self.is_offline
            && self.visibility == "timeline"
            && matches!(self.kind.as_str(), "IMAGE" | "VIDEO")
            && !self.id.is_empty()
            && self.id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
    }
}
fn base(raw: &str) -> Result<String> {
    let url = Url::parse(raw.trim()).map_err(|_| URL)?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(URL);
    }
    let root = url.as_str().trim_end_matches('/');
    Ok(format!("{}/api", root.strip_suffix("/api").unwrap_or(root)))
}
fn checked(r: reqwest::Result<Response>) -> Result<Response> {
    let r = r.map_err(|_| NETWORK)?;
    match r.status().as_u16() {
        200..=299 => Ok(r),
        401 | 403 => Err(KEY),
        _ => Err(INVALID),
    }
}
fn data(r: reqwest::Result<Response>) -> Result<Value> {
    checked(r)?.json().map_err(|_| INVALID)
}
impl Server {
    pub fn connect(address: &str, key: &str) -> Result<Self> {
        Self::open(address, key, true)
    }
    pub fn read_only(address: &str, key: &str) -> Result<Self> {
        Self::open(address, key, false)
    }
    fn open(address: &str, key: &str, allow_changes: bool) -> Result<Self> {
        let base = base(address)?;
        let mut headers = HeaderMap::new();
        if key.trim().is_empty() {
            return Err(KEY);
        }
        let mut token = HeaderValue::from_str(key.trim()).map_err(|_| KEY)?;
        token.set_sensitive(true);
        headers.insert("x-api-key", token);
        let client = Client::builder()
            .default_headers(headers)
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(25))
            .build()
            .map_err(|_| NETWORK)?;
        let mut api = Self {
            client,
            base,
            delete: false,
            download: false,
            album_access: false,
            user_access: false,
            key_id: None,
        };
        let v = api.get("/server/version")?;
        if v["major"].as_u64() != Some(4)
            || v["minor"].as_u64() != Some(0)
            || v["patch"].as_u64().is_none()
            || v.get("prerelease") != Some(&Value::Null)
        {
            return Err("version");
        }
        let key = api.get("/api-keys/me")?;
        let permissions = key["permissions"].as_array().ok_or(KEY)?;
        let can = |p: &str| permissions.iter().any(|s| s == p || s == "all");
        if !can("asset.read") || !can("asset.view") {
            return Err("asset_access");
        }
        api.delete = allow_changes && can("asset.delete");
        api.download = can("asset.download");
        api.album_access = can("album.read");
        api.user_access = can("user.read");
        api.key_id = key["id"].as_str().map(str::to_owned);
        Ok(api)
    }
    fn get(&self, path: &str) -> Result<Value> {
        data(self.client.get(format!("{}{path}", self.base)).send())
    }
    pub fn safe(&self) -> bool {
        self.delete
            && self
                .get("/server/features")
                .is_ok_and(|f| f["trash"] == true)
    }
    pub fn list(&self) -> Result<Vec<Asset>> {
        self.selection(None)
    }
    pub fn profile(&self) -> Result<String> {
        let scope = if self.user_access {
            let user = self.get("/users/me")?;
            format!(
                "user:{}",
                user["id"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or(INVALID)?
            )
        } else {
            format!(
                "key:{}",
                self.key_id
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .ok_or(INVALID)?
            )
        };
        Ok(format!("{}\n{}", self.base, scope))
    }
    pub fn albums(&self) -> Result<Vec<Album>> {
        if !self.album_access {
            return Err("album_access");
        }
        let mut albums: Vec<Album> =
            serde_json::from_value(self.get("/albums")?).map_err(|_| INVALID)?;
        albums.sort_by_cached_key(|a| a.name.to_lowercase());
        Ok(albums)
    }
    pub fn selection(&self, album: Option<&str>) -> Result<Vec<Asset>> {
        let mut body =
            json!({"size":500,"withExif":true,"filter":{"visibility":{"eq":"timeline"}}});
        if let Some(id) = album {
            if !self.album_access {
                return Err("album_access");
            }
            body["filter"]["albumIds"] = json!({"any":[id]});
        }
        let mut items = vec![];
        let mut seen = HashSet::new();
        let mut cursors = HashSet::new();
        loop {
            let page = data(
                self.client
                    .post(format!("{}/search/metadata", self.base))
                    .json(&body)
                    .send(),
            )?;
            let assets = &page["assets"];
            for value in assets["items"].as_array().ok_or(INVALID)? {
                let asset: Asset = serde_json::from_value(value.clone()).map_err(|_| INVALID)?;
                if asset.visible() && seen.insert(asset.id.clone()) {
                    items.push(asset)
                }
            }
            match &assets["nextCursor"] {
                Value::Null => break,
                Value::String(c) if !c.is_empty() && cursors.insert(c.clone()) => {
                    body["cursor"] = json!(c)
                }
                _ => return Err(INVALID),
            }
        }
        items.shuffle(&mut rand::rng());
        Ok(items)
    }
    pub fn download(&self, a: &Asset) -> Result<NamedTempFile> {
        self.download_with_progress(a, |_, _| true)
    }
    /// Return false from the callback to stop at a chunk boundary.
    pub fn download_with_progress(
        &self,
        a: &Asset,
        progress: impl FnMut(u64, Option<u64>) -> bool,
    ) -> Result<NamedTempFile> {
        let path = if a.video() {
            "video/playback"
        } else {
            "thumbnail?size=preview"
        };
        let limit = if a.video() { 2_u64 << 30 } else { 64_u64 << 20 };
        let mut file = NamedTempFile::new().map_err(|_| MEDIA)?;
        self.transfer(&a.id, path, limit, &mut file, progress)?;
        Ok(file)
    }
    pub fn can_download(&self) -> bool {
        self.download
    }
    pub fn original_photo(&self, id: &str, file: &mut NamedTempFile) -> Result<()> {
        if !self.download
            || id.is_empty()
            || !id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
        {
            return Err(KEY);
        }
        self.transfer(id, "original", 2_u64 << 30, file, |_, _| true)
    }
    fn transfer(
        &self,
        id: &str,
        path: &str,
        limit: u64,
        file: &mut NamedTempFile,
        mut progress: impl FnMut(u64, Option<u64>) -> bool,
    ) -> Result<()> {
        let mut response = checked(
            self.client
                .get(format!("{}/assets/{id}/{path}", self.base))
                .timeout(Duration::from_secs(180))
                .send(),
        )?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(MEDIA);
        }
        let total = response.content_length();
        if total.is_some_and(|s| s > limit) {
            return Err(MEDIA);
        }
        let mut buf = vec![0; 64 * 1024];
        let mut size = 0;
        loop {
            if !progress(size, total) {
                return Err("cancelled");
            }
            let n = response.read(&mut buf).map_err(|_| MEDIA)?;
            if n == 0 {
                break;
            }
            size += n as u64;
            if size > limit {
                return Err(MEDIA);
            }
            file.write_all(&buf[..n]).map_err(|_| MEDIA)?;
        }
        if size == 0 || total.is_some_and(|expected| size != expected) {
            return Err(MEDIA);
        }
        Ok(())
    }
    fn trash_state(&self, a: &Asset) -> Option<bool> {
        let current = self.get(&format!("/assets/{}", a.id)).ok()?;
        if current["id"].as_str() != Some(&a.id) {
            return None;
        }
        current["isTrashed"].as_bool()
    }
    pub fn trash(&self, a: &Asset) -> Result<()> {
        self.trash_filtered(a, false)
    }
    pub fn trash_filtered(&self, a: &Asset, exclude_favorites: bool) -> Result<()> {
        if !self.delete {
            return Err(BLOCKED);
        }
        if exclude_favorites {
            let current = self.get(&format!("/assets/{}", a.id))?;
            if current["id"] != a.id || current["isFavorite"] != false {
                return Err("favorite");
            }
        }
        if !self.safe() {
            return Err(BLOCKED);
        }
        let response = self
            .client
            .delete(format!("{}/assets", self.base))
            .json(&json!({"ids":[a.id],"force":false}))
            .send();
        // Never replay a mutation after an uncertain response. Reconcile by ID.
        match response {
            Ok(r) if r.status() == 204 => Ok(()),
            Ok(r) if r.status().is_client_error() => Err("refused"),
            _ if self.trash_state(a) == Some(true) => Ok(()),
            _ => Err("uncertain"),
        }
    }
    pub fn restore(&self, a: &Asset) -> Result<()> {
        if !self.delete {
            return Err(BLOCKED);
        }
        let response = self
            .client
            .post(format!("{}/trash/restore/assets", self.base))
            .json(&json!({"ids":[a.id]}))
            .send();
        if response
            .as_ref()
            .is_ok_and(|r| r.status().is_client_error())
        {
            return Err("restore_refused");
        }
        // Immich may report the number of requested IDs even when none changed.
        if self.trash_state(a) == Some(false) {
            Ok(())
        } else {
            Err("restore_uncertain")
        }
    }
}
#[cfg(test)]
mod tests;
