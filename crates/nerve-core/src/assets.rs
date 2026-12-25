//! Conversation asset files under `conversations/{id}/`, with their rows.

use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::store;
use nerve_contracts::{Asset, AssetCategory};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct NewAsset {
    pub conversation_id: String,
    pub tool_call_id: Option<String>,
    pub async_bash_id: Option<String>,
    pub category: AssetCategory,
    pub logical_path: String,
    pub media_type: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextPage {
    pub text: String,
    pub offset: u64,
    pub next_offset: u64,
    pub total_bytes: u64,
}

fn segment(value: &str) -> Result<()> {
    let valid = !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    if valid {
        Ok(())
    } else {
        Err(Error::invalid("Invalid asset owner ID"))
    }
}

/// The file of a logical path below `data_dir`.
pub fn resolve(data_dir: &Path, logical_path: &str) -> Result<PathBuf> {
    let bytes = logical_path.as_bytes();
    let drive = bytes.len() > 1 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    if logical_path.is_empty()
        || logical_path.contains('\\')
        || logical_path
            .split('/')
            .any(|part| matches!(part, ".." | "" | "."))
        || drive
    {
        return Err(Error::invalid("Invalid managed asset path"));
    }
    Ok(logical_path
        .split('/')
        .fold(data_dir.to_owned(), |path, part| path.join(part)))
}

fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    nerve_storage::files::set_mode(path, mode)
}

fn real_directory(path: &Path) -> Result<bool> {
    let info = fs::symlink_metadata(path)?;
    Ok(info.is_dir())
}

/// Creates the chain below `data_dir`, refusing symlinks and keeping it private.
fn ensure_directory(data_dir: &Path, path: &Path) -> Result<()> {
    fs::create_dir_all(data_dir)?;
    let relative = path
        .strip_prefix(data_dir)
        .map_err(|_| Error::invalid("Asset escapes data directory"))?;
    let mut current = data_dir.to_owned();
    for part in std::iter::once(None).chain(relative.components().map(Some)) {
        if let Some(part) = part {
            current.push(part);
            if let Err(error) = fs::create_dir(&current)
                && error.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(error.into());
            }
        }
        if !real_directory(&current)? {
            return Err(Error::internal(
                "Managed asset directory must not be a symlink",
            ));
        }
        set_mode(&current, 0o700)?;
    }
    Ok(())
}

fn assert_ownership(data_dir: &Path, input: &NewAsset) -> Result<PathBuf> {
    segment(&input.conversation_id)?;
    let owner = input
        .async_bash_id
        .as_ref()
        .or(input.tool_call_id.as_ref())
        .ok_or_else(|| Error::invalid("Asset requires a tool call or async bash owner"))?;
    segment(owner)?;
    let kind = if input.async_bash_id.is_some() {
        "bash"
    } else {
        "tool-calls"
    };
    let prefix = format!("conversations/{}/{kind}/{owner}/", input.conversation_id);
    if !input.logical_path.starts_with(&prefix) {
        return Err(Error::invalid("Asset path does not match its owner"));
    }
    resolve(data_dir, &input.logical_path)
}

fn parent(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}

fn measure(path: &Path) -> Result<(String, u64)> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut length = 0;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
        length += read as u64;
    }
    let digest = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok((digest, length))
}

impl Engine {
    pub fn asset_path(&self, logical_path: &str) -> Result<PathBuf> {
        resolve(self.data_dir(), logical_path)
    }

    /// The managed directory of a logical path, created.
    pub(crate) async fn asset_directory(&self, logical_path: &str) -> Result<PathBuf> {
        let path = self.asset_path(logical_path)?;
        let data_dir = self.data_dir().to_owned();
        self.blocking(move || ensure_directory(&data_dir, &path).map(|()| path))
            .await
    }

    pub(crate) async fn write_asset(&self, input: NewAsset, content: Vec<u8>) -> Result<Asset> {
        let path = assert_ownership(self.data_dir(), &input)?;
        let checked = input.clone();
        self.read_db(move |db| {
            let linked = store::assets::list(db, &checked.conversation_id)?
                .into_iter()
                .any(|asset| {
                    asset.logical_path == checked.logical_path && asset.event_id.is_some()
                });
            if linked {
                return Err(Error::conflict("Cannot overwrite an event-linked asset"));
            }
            Ok(())
        })
        .await?;
        let data_dir = self.data_dir().to_owned();
        let temp = PathBuf::from(format!("{}.{}.tmp", path.display(), self.new_id("asset")));
        self.blocking(move || {
            ensure_directory(&data_dir, parent(&path))?;
            let written = (|| {
                let mut options = fs::OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
                options.open(&temp)?.write_all(&content)?;
                fs::rename(&temp, &path)
            })();
            if written.is_err() {
                let _ = fs::remove_file(&temp);
            }
            Ok(written?)
        })
        .await?;
        self.register_asset(input).await
    }

    /// Records a file that is already there.
    pub(crate) async fn register_asset(&self, input: NewAsset) -> Result<Asset> {
        let path = assert_ownership(self.data_dir(), &input)?;
        let data_dir = self.data_dir().to_owned();
        let (digest, byte_length) = self
            .blocking(move || {
                ensure_directory(&data_dir, parent(&path))?;
                if !fs::symlink_metadata(&path)?.is_file() {
                    return Err(Error::invalid("Asset must be a regular file"));
                }
                set_mode(&path, 0o600)?;
                measure(&path)
            })
            .await?;
        let digest = (input.category != AssetCategory::BashOutput).then_some(digest);
        let id = self.new_id("asset");
        let now = self.now();
        self.unit(move |unit| {
            let existing = store::assets::list(unit.db, &input.conversation_id)?
                .into_iter()
                .find(|asset| asset.logical_path == input.logical_path);
            if let Some(mut existing) = existing {
                if existing.tool_call_id != input.tool_call_id
                    || (input.async_bash_id.is_some()
                        && existing.async_bash_id != input.async_bash_id)
                {
                    return Err(Error::conflict("Asset already belongs to another producer"));
                }
                if existing.event_id.is_none() && existing.async_bash_id.is_none() {
                    existing.digest = digest;
                    existing.byte_length = byte_length;
                    existing.category = input.category;
                    existing.media_type = input.media_type;
                    store::assets::update(unit.db, &existing)?;
                }
                return Ok(existing);
            }
            let asset = Asset {
                id,
                conversation_id: input.conversation_id,
                event_id: None,
                tool_call_id: input.tool_call_id,
                async_bash_id: input.async_bash_id,
                category: input.category,
                logical_path: input.logical_path,
                digest,
                byte_length,
                media_type: input.media_type,
                created_at: now,
            };
            store::assets::insert(unit.db, &asset)?;
            Ok(asset)
        })
        .await
    }

    /// The bytes of an asset, checked against the digest it was stored with.
    pub async fn read_asset(&self, asset_id: &str) -> Result<Vec<u8>> {
        let id = asset_id.to_owned();
        let asset = self
            .read_db(move |db| store::assets::get(db, &id))
            .await?
            .ok_or_else(|| Error::not_found("Asset not found."))?;
        let path = self.asset_path(&asset.logical_path)?;
        let data_dir = self.data_dir().to_owned();
        self.blocking(move || {
            if matches!(fs::symlink_metadata(&path), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
            {
                return Err(Error::not_found("Asset not found."));
            }
            check_chain(&data_dir, parent(&path))?;
            if !fs::symlink_metadata(&path)?.is_file() {
                return Err(Error::internal("Invalid asset file"));
            }
            // A background command keeps appending to its output file.
            if asset.category != AssetCategory::BashOutput
                && let Some(expected) = &asset.digest
                && &measure(&path)?.0 != expected
            {
                return Err(Error::internal("Asset digest mismatch"));
            }
            Ok(fs::read(&path)?)
        })
        .await
    }

    /// A bounded UTF-8 page of a text asset; a missing file is empty.
    pub async fn read_asset_page(
        &self,
        asset_id: &str,
        offset: Option<u64>,
        limit: u64,
    ) -> Result<TextPage> {
        let id = asset_id.to_owned();
        let asset = self
            .read_db(move |db| store::assets::get(db, &id))
            .await?
            .ok_or_else(|| Error::not_found("Asset not found"))?;
        if limit > 65536 {
            return Err(Error::invalid("Invalid log page"));
        }
        let path = self.asset_path(&asset.logical_path)?;
        let data_dir = self.data_dir().to_owned();
        self.blocking(move || {
            read_page(&data_dir, &path, offset, limit).or_else(|error| match error {
                ReadPage::Missing => Ok(TextPage::default()),
                ReadPage::Failed => Err(Error::internal("Unable to read log asset")),
            })
        })
        .await
    }

    pub(crate) async fn delete_conversation_files(&self, ids: &[String]) -> Result<()> {
        for id in ids {
            segment(id)?;
            let path = self.asset_path(&format!("conversations/{id}"))?;
            let data_dir = self.data_dir().to_owned();
            self.blocking(move || {
                ensure_directory(&data_dir, parent(&path))?;
                match fs::remove_dir_all(&path) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
                    _ => Ok(()),
                }
            })
            .await?;
        }
        Ok(())
    }

    /// Folders left by a crash between a fork's file copy and its commit.
    pub(crate) async fn remove_unowned_conversation_directories(&self) -> Result<()> {
        let root = self.asset_path("conversations")?;
        let known: std::collections::HashSet<String> = self
            .read_db(|db| {
                Ok(store::conversations::identities(db)?
                    .into_iter()
                    .map(|(id, _)| id)
                    .collect())
            })
            .await?;
        self.blocking(move || {
            let entries = match fs::read_dir(&root) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                entries => entries?,
            };
            for entry in entries {
                let entry = entry?;
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                let well_formed = name.strip_prefix("conv_").is_some_and(|rest| {
                    rest.len() == 26 && rest.bytes().all(|byte| byte.is_ascii_alphanumeric())
                });
                if well_formed && !known.contains(name) && entry.file_type()?.is_dir() {
                    fs::remove_dir_all(entry.path())?;
                }
            }
            Ok(())
        })
        .await
    }
}

/// Every directory from `data_dir` down is a directory and not a link.
fn check_chain(data_dir: &Path, path: &Path) -> Result<()> {
    let relative = path
        .strip_prefix(data_dir)
        .map_err(|_| Error::invalid("Asset escapes data directory"))?;
    let mut current = data_dir.to_owned();
    for part in std::iter::once(None).chain(relative.components().map(Some)) {
        if let Some(part) = part {
            current.push(part);
        }
        if !real_directory(&current)? {
            return Err(Error::internal("Invalid asset directory"));
        }
    }
    Ok(())
}

enum ReadPage {
    Missing,
    Failed,
}

impl From<std::io::Error> for ReadPage {
    fn from(error: std::io::Error) -> Self {
        if error.kind() == std::io::ErrorKind::NotFound {
            ReadPage::Missing
        } else {
            ReadPage::Failed
        }
    }
}

fn read_page(
    data_dir: &Path,
    path: &Path,
    offset: Option<u64>,
    limit: u64,
) -> std::result::Result<TextPage, ReadPage> {
    let mut current = data_dir.to_owned();
    let relative = parent(path)
        .strip_prefix(data_dir)
        .map_err(|_| ReadPage::Failed)?;
    for part in std::iter::once(None).chain(relative.components().map(Some)) {
        if let Some(part) = part {
            current.push(part);
        }
        if !fs::symlink_metadata(&current)?.is_dir() {
            return Err(ReadPage::Failed);
        }
    }
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(ReadPage::Failed);
    }
    let mut file = fs::File::open(path)?;
    let total_bytes = file.metadata()?.len();
    let start = offset
        .unwrap_or_else(|| total_bytes.saturating_sub(limit))
        .min(total_bytes);
    file.seek(SeekFrom::Start(start))?;
    let mut buffer = Vec::new();
    file.take(limit.min(total_bytes - start))
        .read_to_end(&mut buffer)?;
    // Trim to whole characters: a partial end is left for the next page.
    let continuation = |byte: u8| byte & 0xc0 == 0x80;
    let from = buffer
        .iter()
        .take_while(|byte| continuation(**byte))
        .count();
    let mut end = buffer.len();
    if end > from {
        let mut lead = end - 1;
        while lead > from && continuation(buffer[lead]) {
            lead -= 1;
        }
        let width = match buffer[lead] {
            0xf0.. => 4,
            0xe0.. => 3,
            0xc0.. => 2,
            _ => 1,
        };
        if end - lead < width {
            end = lead;
        }
    }
    Ok(TextPage {
        text: nerve_compat::text::decode_utf8(&buffer[from..end]).into_owned(),
        offset: start + from as u64,
        next_offset: start + end as u64,
        total_bytes,
    })
}
