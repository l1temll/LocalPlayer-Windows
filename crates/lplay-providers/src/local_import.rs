use anyhow::Result;
use lofty::prelude::*;
use lofty::probe::Probe;
use lplay_core::{now_unix, DownloadState, Track};
use lplay_storage::{DatabaseManager, StorageManager};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use walkdir::WalkDir;

const SUPPORTED_EXTS: [&str; 11] = [
    "m4a", "mp3", "flac", "wav", "aac", "alac", "aiff", "aif", "ogg", "opus", "mp4",
];

#[derive(Debug, Default, Clone)]
pub struct LocalImportSummary {
    pub imported: usize,
    pub duplicates: usize,
    pub failed: usize,
}

pub fn import_paths(
    paths: &[PathBuf],
    db: &DatabaseManager,
    storage: &StorageManager,
) -> LocalImportSummary {
    let mut summary = LocalImportSummary::default();
    let mut files = Vec::new();
    for p in paths {
        if p.is_dir() {
            for entry in WalkDir::new(p).into_iter().filter_map(|e| e.ok()) {
                let ep = entry.path();
                if ep.is_file() && is_supported_audio(ep) {
                    files.push(ep.to_path_buf());
                }
            }
        } else if p.is_file() && is_supported_audio(p) {
            files.push(p.clone());
        }
    }

    for f in files {
        match import_single_file(&f, db, storage) {
            Ok(true) => summary.imported += 1,
            Ok(false) => summary.duplicates += 1,
            Err(err) => {
                tracing::warn!("Local import failed for {:?}: {err}", f);
                summary.failed += 1;
            }
        }
    }
    summary
}

pub fn is_supported_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| SUPPORTED_EXTS.contains(&ext.to_lowercase().as_str()))
        .unwrap_or(false)
}

fn import_single_file(
    src: &Path,
    db: &DatabaseManager,
    storage: &StorageManager,
) -> Result<bool> {
    let hash = StorageManager::sha256_file(src)?;
    if let Some(existing) = db.find_track_by_hash(&hash)? {
        if let Some(ref rel) = existing.relative_audio_path {
            if storage.audio_path(rel).exists() {
                return Ok(false); // duplicate already present
            }
        }
    }

    let ext = StorageManager::validate_audio_header(src).unwrap_or_else(|_| {
        src.extension()
            .and_then(|e| e.to_str())
            .unwrap_or("mp3")
            .to_lowercase()
    });
    let file_size = std::fs::metadata(src)?.len() as i64;
    let rel_audio = format!("{}.{ext}", Uuid::new_v4());
    let dest = storage.audio_path(&rel_audio);
    std::fs::copy(src, &dest)?;

    let fallback_title = src
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Без названия")
        .to_string();

    let mut title = fallback_title.clone();
    let mut artist = "Локальный файл".to_string();
    let mut album = String::new();
    let mut genre = String::new();
    let mut duration = 0.0f64;
    let mut art_bytes: Option<Vec<u8>> = None;

    if let Ok(tagged) = Probe::open(&dest).and_then(|p| p.read()) {
        duration = tagged.properties().duration().as_secs_f64();
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            if let Some(t) = tag.title() {
                if !t.trim().is_empty() {
                    title = t.to_string();
                }
            }
            if let Some(a) = tag.artist() {
                if !a.trim().is_empty() {
                    artist = a.to_string();
                }
            }
            if let Some(al) = tag.album() {
                album = al.to_string();
            }
            if let Some(g) = tag.genre() {
                genre = g.to_string();
            }
            if let Some(pic) = tag.pictures().first() {
                art_bytes = Some(pic.data().to_vec());
            }
        }
    }

    if artist == "Локальный файл" {
        if let Some((a, t)) = title.split_once(" - ") {
            artist = a.trim().to_string();
            title = t.trim().to_string();
        }
    }

    let id = Uuid::new_v4().to_string();
    let rel_artwork = if let Some(bytes) = art_bytes {
        let fname = StorageManager::artwork_filename_for_track(&id);
        storage.save_downsampled_jpeg(&bytes, &fname, 500).ok()
    } else {
        None
    };

    let resolved = lplay_core::artist_resolver::resolve(&title, &artist, None);
    let track = Track {
        id,
        title,
        artist,
        album,
        duration,
        genre,
        tags: String::new(),
        source_id: "local".into(),
        remote_id: hash.clone(),
        remote_url: None,
        artwork_remote_url: None,
        relative_artwork_path: rel_artwork,
        relative_audio_path: Some(rel_audio),
        hls_bookmark_data: None,
        hls_relative_path: None,
        content_hash: Some(hash),
        format: ext,
        file_size,
        download_state: DownloadState::Downloaded,
        download_error: None,
        date_added: now_unix(),
        is_discovery: false,
        canonical_artist: (!resolved.canonical_artist.is_empty()).then_some(resolved.canonical_artist),
        clean_title: (!resolved.clean_title.is_empty()).then_some(resolved.clean_title),
        artist_key: (!resolved.artist_key.is_empty()).then_some(resolved.artist_key),
        featured_artist_keys: resolved.featured_artist_keys,
        version_tag: resolved.version_tag,
        loudness_db: None,
        peak_linear: None,
        is_favorite: false,
        favorited_at: None,
    };

    db.upsert_track(&track)?;
    Ok(true)
}
