use crate::soundcloud::SoundCloudProvider;
use crate::youtube::YouTubeMusicProvider;
use anyhow::{Context, Result};
use futures::StreamExt;
use lplay_core::{AudioQualityTier, DownloadState, PlaybackAsset, PlaybackAssetKind, Track};
use lplay_storage::{DatabaseManager, StorageManager};
use parking_lot::Mutex;
use reqwest::Client;
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

#[derive(Clone, Default)]
pub struct DownloadProgressStore {
    inner: Arc<Mutex<HashMap<String, f32>>>,
}

impl DownloadProgressStore {
    pub fn set(&self, track_id: &str, p: f32) {
        self.inner.lock().insert(track_id.to_string(), p.clamp(0.0, 1.0));
    }
    pub fn get(&self, track_id: &str) -> Option<f32> {
        self.inner.lock().get(track_id).copied()
    }
    pub fn remove(&self, track_id: &str) {
        self.inner.lock().remove(track_id);
    }
    pub fn snapshot(&self) -> HashMap<String, f32> {
        self.inner.lock().clone()
    }
}

#[derive(Clone)]
pub struct DownloadService {
    client: Client,
    pub progress: DownloadProgressStore,
}

impl DownloadService {
    pub fn new() -> Self {
        let client = crate::http_client::build_http_client(
            crate::http_client::BROWSER_USER_AGENT,
            Duration::from_secs(60),
        );
        Self {
            client,
            progress: DownloadProgressStore::default(),
        }
    }

    /// Download a remote track to `%LOCALAPPDATA%\lplay\Music\<uuid>.<ext>` with 512KB Range bypass on 403
    /// and unencrypted fMP4 HLS segment assembly.
    pub async fn download_track(
        &self,
        track: &Track,
        quality: AudioQualityTier,
        sc: &SoundCloudProvider,
        yt: &YouTubeMusicProvider,
        db: &DatabaseManager,
        storage: &StorageManager,
    ) -> Result<()> {
        db.update_track_download_state(&track.id, DownloadState::Downloading, None, None, None, None)?;
        self.progress.set(&track.id, 0.02);

        let asset = self.resolve_with_fallback(track, quality, sc, yt).await;
        let asset = match asset {
            Ok(a) => a,
            Err(err) => {
                self.progress.remove(&track.id);
                let _ = db.update_track_download_state(
                    &track.id,
                    DownloadState::Failed,
                    None,
                    None,
                    None,
                    Some(&err.to_string()),
                );
                return Err(err);
            }
        };

        let result = match asset.kind {
            PlaybackAssetKind::RemoteDirect { url, format, .. } => {
                self.download_direct(&track.id, &url, &format, storage).await
            }
            PlaybackAssetKind::RemoteHls { url, format, .. } => {
                self.download_hls(&track.id, &url, &format, storage).await
            }
            PlaybackAssetKind::LocalFile(_) => Err(anyhow::anyhow!("Уже локальный файл")),
        };

        match result {
            Ok((rel_path, ext, size)) => {
                // Also download artwork if missing
                if track.relative_artwork_path.is_none() {
                    if let Some(ref art_url) = track.artwork_remote_url {
                        if let Ok(resp) = self.client.get(art_url).send().await {
                            if let Ok(bytes) = resp.bytes().await {
                                let fname = StorageManager::artwork_filename_for_track(&track.id);
                                if let Ok(saved) = storage.save_downsampled_jpeg(&bytes, &fname, 500) {
                                    let _ = db.update_track_artwork(&track.id, &saved);
                                }
                            }
                        }
                    }
                }
                // Analyze loudness (Sound Check -15 dBFS gated RMS)
                let full_path = storage.audio_path(&rel_path);
                if let Ok(res) = tokio::task::spawn_blocking(move || lplay_audio::analyze_file(&full_path)).await {
                    if let Ok(lr) = res {
                        let _ = db.update_track_loudness(&track.id, lr.loudness_db, lr.peak_linear);
                    }
                }
                db.update_track_download_state(
                    &track.id,
                    DownloadState::Downloaded,
                    Some(&rel_path),
                    Some(&ext),
                    Some(size as i64),
                    None,
                )?;
                self.progress.remove(&track.id);
                Ok(())
            }
            Err(err) => {
                self.progress.remove(&track.id);
                let _ = db.update_track_download_state(
                    &track.id,
                    DownloadState::Failed,
                    None,
                    None,
                    None,
                    Some(&err.to_string()),
                );
                Err(err)
            }
        }
    }

    pub async fn resolve_with_fallback(
        &self,
        track: &Track,
        quality: AudioQualityTier,
        sc: &SoundCloudProvider,
        yt: &YouTubeMusicProvider,
    ) -> Result<PlaybackAsset> {
        if track.source_id == "soundcloud" {
            sc.resolve_playback_asset(&track.remote_id, quality).await
        } else if track.source_id == "youtube" {
            match yt.resolve_playback_asset(&track.remote_id, quality).await {
                Ok(a) => Ok(a),
                Err(_) => {
                    // Fallback to SoundCloud match!
                    let q = format!("{} {}", track.display_artist(), track.display_title());
                    let page = sc.search_page(&q, None, 5).await?;
                    let first = page
                        .tracks
                        .first()
                        .context("Fallback на SoundCloud не дал результатов")?;
                    sc.resolve_playback_asset(&first.remote_id, quality).await
                }
            }
        } else {
            anyhow::bail!("Локальный трек")
        }
    }

    /// Download a direct audio URL (for streaming cache or offline download).
    pub async fn download_to_temp(&self, url: &str, format: &str, storage: &StorageManager) -> Result<std::path::PathBuf> {
        let tmp = storage.temp_dir.join(format!("stream_{}.{format}", Uuid::new_v4()));
        self.fetch_url_to_file(None, url, &tmp).await?;
        Ok(tmp)
    }

    async fn download_direct(
        &self,
        track_id: &str,
        url: &str,
        format: &str,
        storage: &StorageManager,
    ) -> Result<(String, String, u64)> {
        let rel = format!("{}.{format}", Uuid::new_v4());
        let dest = storage.audio_path(&rel);
        self.fetch_url_to_file(Some(track_id), url, &dest).await?;
        let detected_ext = StorageManager::validate_audio_header(&dest).unwrap_or_else(|_| format.to_string());
        let size = std::fs::metadata(&dest)?.len();
        Ok((rel, detected_ext, size))
    }

    async fn fetch_url_to_file(
        &self,
        track_id: Option<&str>,
        url: &str,
        dest: &Path,
    ) -> Result<()> {
        let resp = self.client.get(url).send().await?;
        if resp.status().as_u16() == 403 {
            // Chunked 512 KB Range bypass (mirroring iOS DownloadManager!)
            return self.fetch_chunked_range(track_id, url, dest).await;
        }
        if !resp.status().is_success() {
            anyhow::bail!("HTTP {}", resp.status().as_u16());
        }
        let total = resp.content_length().unwrap_or(0);
        let mut file = std::fs::File::create(dest)?;
        let mut stream = resp.bytes_stream();
        let mut got = 0u64;
        while let Some(chunk) = stream.next().await {
            let bytes = chunk?;
            file.write_all(&bytes)?;
            got += bytes.len() as u64;
            if let (Some(tid), true) = (track_id, total > 0) {
                self.progress.set(tid, (got as f32 / total as f32).clamp(0.02, 0.99));
            }
        }
        file.flush()?;
        Ok(())
    }

    async fn fetch_chunked_range(
        &self,
        track_id: Option<&str>,
        url: &str,
        dest: &Path,
    ) -> Result<()> {
        const CHUNK: u64 = 524_288;
        let mut file = std::fs::File::create(dest)?;
        let mut offset = 0u64;
        let mut total: Option<u64> = None;
        loop {
            let end = offset + CHUNK - 1;
            let resp = self
                .client
                .get(url)
                .header("Range", format!("bytes={offset}-{end}"))
                .send()
                .await?;
            if !resp.status().is_success() && resp.status().as_u16() != 206 {
                anyhow::bail!("Range HTTP {}", resp.status().as_u16());
            }
            if total.is_none() {
                if let Some(cr) = resp.headers().get("content-range").and_then(|v| v.to_str().ok()) {
                    if let Some((_, tot)) = cr.rsplit_once('/') {
                        total = tot.parse::<u64>().ok();
                    }
                }
            }
            let bytes = resp.bytes().await?;
            if bytes.is_empty() {
                break;
            }
            file.write_all(&bytes)?;
            offset += bytes.len() as u64;
            if let (Some(tid), Some(t)) = (track_id, total) {
                if t > 0 {
                    self.progress.set(tid, (offset as f32 / t as f32).clamp(0.02, 0.99));
                }
            }
            if let Some(t) = total {
                if offset >= t {
                    break;
                }
            } else if (bytes.len() as u64) < CHUNK {
                break;
            }
        }
        file.flush()?;
        Ok(())
    }

    /// Simple in-process assembler for unencrypted fMP4/AAC HLS playlists (SoundCloud AAC HLS).
    async fn download_hls(
        &self,
        track_id: &str,
        m3u8_url: &str,
        format: &str,
        storage: &StorageManager,
    ) -> Result<(String, String, u64)> {
        let mut current_url = m3u8_url.to_string();
        let mut text = self.client.get(&current_url).send().await?.text().await?;

        // Follow master playlist to highest variant
        if text.contains("#EXT-X-STREAM-INF") {
            let mut next_variant: Option<String> = None;
            let mut best_bw = 0u64;
            let lines: Vec<&str> = text.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                if line.starts_with("#EXT-X-STREAM-INF") {
                    let bw = line
                        .split("BANDWIDTH=")
                        .nth(1)
                        .and_then(|s| s.split(',').next())
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(0);
                    if let Some(uri) = lines.get(i + 1) {
                        if !uri.starts_with('#') && bw >= best_bw {
                            best_bw = bw;
                            next_variant = Some(resolve_relative_url(&current_url, uri.trim()));
                        }
                    }
                }
            }
            if let Some(nv) = next_variant {
                current_url = nv;
                text = self.client.get(&current_url).send().await?.text().await?;
            }
        }

        if text.contains("#EXT-X-KEY") && !text.contains("METHOD=NONE") {
            anyhow::bail!("HLS поток зашифрован (DRM)");
        }

        let mut seg_urls: Vec<String> = Vec::new();
        for line in text.lines() {
            let l = line.trim();
            if l.starts_with("#EXT-X-MAP:") {
                if let Some(uri) = l.split("URI=\"").nth(1).and_then(|s| s.split('"').next()) {
                    seg_urls.push(resolve_relative_url(&current_url, uri));
                }
            } else if !l.is_empty() && !l.starts_with('#') {
                seg_urls.push(resolve_relative_url(&current_url, l));
            }
        }
        if seg_urls.is_empty() {
            anyhow::bail!("В HLS плейлисте нет сегментов");
        }

        let ext = if format == "opus" { "opus" } else { "m4a" };
        let rel = format!("{}.{ext}", Uuid::new_v4());
        let dest = storage.audio_path(&rel);
        let mut file = std::fs::File::create(&dest)?;
        let total = seg_urls.len() as f32;
        for (idx, su) in seg_urls.iter().enumerate() {
            let bytes = self.client.get(su).send().await?.bytes().await?;
            file.write_all(&bytes)?;
            self.progress.set(track_id, ((idx + 1) as f32 / total).clamp(0.02, 0.99));
        }
        file.flush()?;
        let size = std::fs::metadata(&dest)?.len();
        Ok((rel, ext.to_string(), size))
    }
}

fn resolve_relative_url(base: &str, rel: &str) -> String {
    if rel.starts_with("http://") || rel.starts_with("https://") {
        return rel.to_string();
    }
    url::Url::parse(base)
        .and_then(|b| b.join(rel))
        .map(|u| u.to_string())
        .unwrap_or_else(|_| rel.to_string())
}

/// Checks real internet availability across multiple fast endpoints (VPN & proxy friendly).
pub async fn check_online_connectivity() -> bool {
    let client = crate::http_client::build_http_client(
        crate::http_client::BROWSER_USER_AGENT,
        Duration::from_millis(3500),
    );
    for url in [
        "https://connectivitycheck.gstatic.com/generate_204",
        "https://www.apple.com/library/test/success.html",
        "https://open.spotify.com/robots.txt",
        "https://api.github.com",
    ] {
        if let Ok(r) = client.get(url).send().await {
            if r.status().as_u16() < 500 {
                return true;
            }
        }
    }
    false
}
