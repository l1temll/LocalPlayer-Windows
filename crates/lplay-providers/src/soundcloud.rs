use anyhow::{Context, Result};
use lplay_core::{AudioQualityTier, PlaybackAsset, PlaybackAssetKind, RemotePlaylist, RemoteSearchPage, RemoteTrack};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use regex::Regex;
use reqwest::Client;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

const API_BASE: &str = "https://api-v2.soundcloud.com";
const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

static JS_ASSET_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"https://a-v2\.sndcdn\.com/assets/[A-Za-z0-9\-_]+\.js"#).unwrap());
static CLIENT_ID_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"client_id[:=]["']([a-zA-Z0-9]{32})["']"#).unwrap());

#[derive(Clone)]
pub struct SoundCloudProvider {
    client: Client,
    client_id: Arc<Mutex<Option<String>>>,
}

impl SoundCloudProvider {
    pub fn new(override_client_id: Option<String>) -> Self {
        let client = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_default();
        Self {
            client,
            client_id: Arc::new(Mutex::new(
                override_client_id.filter(|s| !s.trim().is_empty()),
            )),
        }
    }

    pub fn can_handle(url: &str) -> bool {
        let lower = url.to_lowercase();
        lower.contains("soundcloud.com") || lower.contains("snd.sc")
    }

    pub fn set_override_client_id(&self, cid: Option<String>) {
        *self.client_id.lock() = cid.filter(|s| !s.trim().is_empty());
    }

    pub async fn ensure_client_id(&self, force_refresh: bool) -> Result<String> {
        if !force_refresh {
            if let Some(cid) = self.client_id.lock().clone() {
                return Ok(cid);
            }
        }
        let html = self
            .client
            .get("https://soundcloud.com")
            .send()
            .await
            .context("fetch soundcloud.com")?
            .text()
            .await?;

        let mut js_urls: Vec<String> = JS_ASSET_RE
            .find_iter(&html)
            .map(|m| m.as_str().to_string())
            .collect();
        js_urls.reverse();

        for js_url in js_urls.into_iter().take(12) {
            if let Ok(resp) = self.client.get(&js_url).send().await {
                if let Ok(body) = resp.text().await {
                    if let Some(caps) = CLIENT_ID_RE.captures(&body) {
                        let cid = caps[1].to_string();
                        *self.client_id.lock() = Some(cid.clone());
                        return Ok(cid);
                    }
                }
            }
        }
        anyhow::bail!("Не удалось автоматически получить SoundCloud client_id")
    }

    async fn authorized_get(&self, path_or_url: &str) -> Result<Value> {
        let mut last_err = anyhow::anyhow!("SoundCloud request failed");
        for attempt in 0..3 {
            let cid = self.ensure_client_id(attempt > 0).await?;
            let sep = if path_or_url.contains('?') { '&' } else { '?' };
            let url = if path_or_url.starts_with("http") {
                if path_or_url.contains("client_id=") {
                    path_or_url.to_string()
                } else {
                    format!("{path_or_url}{sep}client_id={cid}")
                }
            } else {
                format!("{API_BASE}{path_or_url}{sep}client_id={cid}")
            };

            let resp = match self.client.get(&url).send().await {
                Ok(r) => r,
                Err(e) => {
                    last_err = e.into();
                    tokio::time::sleep(Duration::from_millis(400 * (attempt as u64 + 1))).await;
                    continue;
                }
            };
            let status = resp.status().as_u16();
            if status == 401 {
                *self.client_id.lock() = None;
                last_err = anyhow::anyhow!("SoundCloud HTTP 401");
                continue;
            }
            if status == 403 {
                last_err = anyhow::anyhow!("SoundCloud HTTP 403");
                tokio::time::sleep(Duration::from_millis(350)).await;
                continue;
            }
            if status == 429 {
                tokio::time::sleep(Duration::from_secs(1 + attempt as u64)).await;
                continue;
            }
            if !resp.status().is_success() {
                last_err = anyhow::anyhow!("SoundCloud HTTP {status}");
                tokio::time::sleep(Duration::from_millis(500)).await;
                continue;
            }
            return Ok(resp.json::<Value>().await?);
        }
        Err(last_err)
    }

    pub async fn search_page(&self, query: &str, cursor: Option<&str>, limit: usize) -> Result<RemoteSearchPage> {
        let json = if let Some(next) = cursor {
            if !next.contains("api-v2.soundcloud.com") {
                return Ok(RemoteSearchPage {
                    tracks: Vec::new(),
                    next_cursor: None,
                });
            }
            self.authorized_get(next).await?
        } else {
            let encoded = urlencoding(query);
            self.authorized_get(&format!(
                "/search/tracks?q={encoded}&limit={}&linked_partitioning=1",
                limit.clamp(1, 50)
            ))
            .await?
        };
        let next_cursor = json
            .get("next_href")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let mut tracks = Vec::new();
        if let Some(col) = json.get("collection").and_then(|v| v.as_array()) {
            for item in col {
                if let Some(rt) = parse_track(item) {
                    tracks.push(rt);
                }
            }
        }
        Ok(RemoteSearchPage {
            tracks,
            next_cursor,
        })
    }

    pub async fn related_tracks(&self, remote_id: &str, limit: usize) -> Result<Vec<RemoteTrack>> {
        let json = self
            .authorized_get(&format!("/tracks/{remote_id}/related?limit={}", limit.clamp(1, 30)))
            .await?;
        let mut out = Vec::new();
        if let Some(col) = json.get("collection").and_then(|v| v.as_array()) {
            for item in col {
                if let Some(rt) = parse_track(item) {
                    out.push(rt);
                }
            }
        }
        Ok(out)
    }

    pub async fn search_artist_avatar(&self, artist_name: &str) -> Result<Option<(String, String, bool)>> {
        let enc = urlencoding(artist_name);
        let json = self
            .authorized_get(&format!("/search/users?q={enc}&limit=6"))
            .await?;
        let target_key = lplay_core::artist_resolver::artist_key(artist_name);
        let mut best: Option<(i32, String, String, bool)> = None;
        if let Some(col) = json.get("collection").and_then(|v| v.as_array()) {
            for u in col {
                let username = u.get("username").and_then(|v| v.as_str()).unwrap_or("");
                let u_key = lplay_core::artist_resolver::artist_key(username);
                let permalink = u.get("permalink").and_then(|v| v.as_str()).unwrap_or("");
                let verified = u.get("verified").and_then(|v| v.as_bool()).unwrap_or(false);
                let followers = u.get("followers_count").and_then(|v| v.as_u64()).unwrap_or(0);
                let avatar = u
                    .get("avatar_url")
                    .and_then(|v| v.as_str())
                    .map(upgrade_artwork);
                let Some(av) = avatar else { continue };
                if av.contains("default_avatar") {
                    continue;
                }
                let mut score = ((followers as f64 + 1.0).log10() * 40.0) as i32;
                if u_key == target_key {
                    score += 1000;
                } else if permalink.to_lowercase() == target_key.replace(' ', "") {
                    score += 800;
                } else if u_key.contains(&target_key) || target_key.contains(&u_key) {
                    score += 250;
                } else {
                    continue;
                }
                if verified {
                    score += 500;
                }
                let uid = u
                    .get("id")
                    .and_then(|v| v.as_i64())
                    .map(|i| i.to_string())
                    .unwrap_or_default();
                if best.as_ref().map(|b| score > b.0).unwrap_or(true) {
                    best = Some((score, av, uid, verified));
                }
            }
        }
        Ok(best.map(|(_, av, uid, ver)| (av, uid, ver)))
    }

    pub async fn resolve_playlist(&self, input_url: &str) -> Result<RemotePlaylist> {
        let mut norm = input_url.trim().to_string();
        if norm.contains("on.soundcloud.com") || norm.contains("snd.sc") {
            if let Ok(resp) = self.client.get(&norm).send().await {
                norm = resp.url().to_string();
            }
        }
        let enc = urlencoding(&norm);
        let obj = self.authorized_get(&format!("/resolve?url={enc}")).await?;
        let kind = obj.get("kind").and_then(|v| v.as_str()).unwrap_or("");

        if kind == "track" {
            let rt = parse_track(&obj).context("Не удалось распарсить трек SoundCloud")?;
            return Ok(RemotePlaylist {
                source_id: "soundcloud".into(),
                title: rt.title.clone(),
                source_url: norm,
                artwork_url: rt.artwork_url.clone(),
                tracks: vec![rt],
            });
        }

        if kind == "user" {
            let uid = obj.get("id").and_then(|v| v.as_i64()).context("no user id")?;
            let uname = obj.get("username").and_then(|v| v.as_str()).unwrap_or("SoundCloud");
            let mut next = Some(format!("/users/{uid}/track_likes?limit=100&linked_partitioning=1"));
            let mut tracks = Vec::new();
            for _ in 0..40 {
                let Some(url) = next.take() else { break };
                let page = self.authorized_get(&url).await?;
                if let Some(col) = page.get("collection").and_then(|v| v.as_array()) {
                    for entry in col {
                        if let Some(tr) = entry.get("track") {
                            if let Some(rt) = parse_track(tr) {
                                tracks.push(rt);
                            }
                        }
                    }
                }
                next = page
                    .get("next_href")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            return Ok(RemotePlaylist {
                source_id: "soundcloud".into(),
                title: format!("{uname} — Лайки"),
                source_url: norm,
                artwork_url: tracks.first().and_then(|t| t.artwork_url.clone()),
                tracks,
            });
        }

        // Playlist / album (batch fetch incomplete tracks in chunks of 50!)
        let title = obj
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Плейлист SoundCloud")
            .to_string();
        let art = obj
            .get("artwork_url")
            .and_then(|v| v.as_str())
            .map(upgrade_artwork);
        let pl_id = obj.get("id").and_then(|v| v.as_i64());
        let secret_token = obj.get("secret_token").and_then(|v| v.as_str());

        let mut tracks = Vec::new();
        let mut missing_ids = Vec::new();
        if let Some(arr) = obj.get("tracks").and_then(|v| v.as_array()) {
            for item in arr {
                if item.get("title").and_then(|v| v.as_str()).is_some() {
                    if let Some(rt) = parse_track(item) {
                        tracks.push(rt);
                    }
                } else if let Some(id) = item.get("id").and_then(|v| v.as_i64()) {
                    missing_ids.push(id.to_string());
                }
            }
        }

        for chunk in missing_ids.chunks(50) {
            let ids = chunk.join(",");
            let mut path = format!("/tracks?ids={ids}");
            if let Some(pid) = pl_id {
                path.push_str(&format!("&playlistId={pid}"));
            }
            if let Some(st) = secret_token {
                path.push_str(&format!("&playlistSecretToken={st}"));
            }
            if let Ok(Value::Array(arr)) = self.authorized_get(&path).await {
                for item in arr {
                    if let Some(rt) = parse_track(&item) {
                        tracks.push(rt);
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
        }

        Ok(RemotePlaylist {
            source_id: "soundcloud".into(),
            title,
            source_url: norm,
            artwork_url: art.or_else(|| tracks.first().and_then(|t| t.artwork_url.clone())),
            tracks,
        })
    }

    pub async fn resolve_playback_asset(
        &self,
        remote_id: &str,
        quality: AudioQualityTier,
    ) -> Result<PlaybackAsset> {
        let obj = self.authorized_get(&format!("/tracks/{remote_id}")).await?;
        let auth = obj
            .get("track_authorization")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let transcodings = obj
            .get("media")
            .and_then(|m| m.get("transcodings"))
            .and_then(|v| v.as_array())
            .context("Нет транскодингов SoundCloud")?;

        let mut candidates: Vec<(i32, String, bool, String, u32)> = Vec::new();
        for t in transcodings {
            if t.get("snipped").and_then(|v| v.as_bool()).unwrap_or(false) {
                continue;
            }
            let Some(url) = t.get("url").and_then(|v| v.as_str()) else {
                continue;
            };
            let proto = t
                .get("format")
                .and_then(|f| f.get("protocol"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if proto.contains("encrypted") {
                continue;
            }
            let mime = t
                .get("format")
                .and_then(|f| f.get("mime_type"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let preset = t.get("preset").and_then(|v| v.as_str()).unwrap_or("");
            let is_prog = proto == "progressive";
            let is_hls = proto == "hls";
            if !is_prog && !is_hls {
                continue;
            }
            let (base_score, fmt, kbps) = score_transcoding(preset, mime, quality);
            if base_score < 0 {
                continue;
            }
            let score = base_score + if is_prog { 250 } else { 0 };
            candidates.push((score, url.to_string(), is_hls, fmt.to_string(), kbps));
        }

        candidates.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, t_url, is_hls, fmt, kbps) in candidates {
            let cid = self.ensure_client_id(false).await?;
            let sep = if t_url.contains('?') { '&' } else { '?' };
            let full = if auth.is_empty() {
                format!("{t_url}{sep}client_id={cid}")
            } else {
                format!("{t_url}{sep}client_id={cid}&track_authorization={auth}")
            };
            if let Ok(resp) = self.client.get(&full).send().await {
                if let Ok(val) = resp.json::<Value>().await {
                    if let Some(stream_url) = val.get("url").and_then(|v| v.as_str()) {
                        let headers = HashMap::new();
                        let kind = if is_hls {
                            PlaybackAssetKind::RemoteHls {
                                url: stream_url.to_string(),
                                headers,
                                format: fmt,
                            }
                        } else {
                            PlaybackAssetKind::RemoteDirect {
                                url: stream_url.to_string(),
                                headers,
                                format: fmt,
                            }
                        };
                        return Ok(PlaybackAsset {
                            kind,
                            bitrate_kbps: Some(kbps),
                        });
                    }
                }
            }
        }
        anyhow::bail!("Подходящий поток SoundCloud не найден (возможно DRM/preview)")
    }
}

fn score_transcoding(preset: &str, mime: &str, q: AudioQualityTier) -> (i32, &'static str, u32) {
    let p = preset.to_lowercase();
    let m = mime.to_lowercase();
    let is_opus = p.contains("opus") || m.contains("ogg") || m.contains("opus");
    let is_aac = p.contains("aac") || m.contains("mp4");
    let is_mp3 = p.contains("mp3") || m.contains("mpeg");
    let (fmt, est_kbps) = if is_opus {
        ("opus", 160u32)
    } else if p.contains("256") {
        ("m4a", 256)
    } else if p.contains("160") {
        ("m4a", 160)
    } else if is_aac {
        ("m4a", 128)
    } else if is_mp3 && p.contains("lq") {
        ("mp3", 96)
    } else {
        ("mp3", 128)
    };

    let score = match q {
        AudioQualityTier::Maximum => {
            if p.contains("aac_256") { 10000 }
            else if p.contains("aac_160") { 8500 }
            else if is_opus { 7500 } // Windows supports Opus natively!
            else if is_mp3 && !p.contains("lq") { 6000 }
            else if is_mp3 { 5000 }
            else { 4000 }
        }
        AudioQualityTier::High => {
            if p.contains("aac_160") { 10000 }
            else if is_mp3 && !p.contains("lq") { 9000 }
            else if is_opus { 8000 }
            else if p.contains("aac_256") { 6000 }
            else { 4000 }
        }
        AudioQualityTier::Standard => {
            if p.contains("lq") || p.contains("96") { 10000 }
            else if is_mp3 { 7000 }
            else { 5000 }
        }
    };
    (score, fmt, est_kbps)
}

fn parse_track(item: &Value) -> Option<RemoteTrack> {
    if item.get("policy").and_then(|v| v.as_str()) == Some("BLOCK") {
        return None;
    }
    let id = item.get("id").and_then(|v| v.as_i64())?;
    let title = item.get("title").and_then(|v| v.as_str())?.trim();
    if title.is_empty() {
        return None;
    }
    let dur_ms = item
        .get("full_duration")
        .or_else(|| item.get("duration"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let user = item.get("user");
    let artist = user
        .and_then(|u| u.get("username"))
        .and_then(|v| v.as_str())
        .unwrap_or("SoundCloud")
        .to_string();
    let publisher_artist = item
        .get("publisher_metadata")
        .and_then(|p| p.get("artist"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let uploader_avatar = user
        .and_then(|u| u.get("avatar_url"))
        .and_then(|v| v.as_str())
        .map(upgrade_artwork);
    let uploader_uid = user
        .and_then(|u| u.get("id"))
        .and_then(|v| v.as_i64())
        .map(|i| i.to_string());
    let uploader_verified = user
        .and_then(|u| u.get("verified"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let artwork = item
        .get("artwork_url")
        .and_then(|v| v.as_str())
        .or_else(|| uploader_avatar.as_deref())
        .map(upgrade_artwork);
    let genre = item
        .get("genre")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let tags = item
        .get("tag_list")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let permalink_url = item
        .get("permalink_url")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    Some(RemoteTrack {
        source_id: "soundcloud".into(),
        remote_id: id.to_string(),
        title: title.to_string(),
        artist,
        album: String::new(),
        duration: dur_ms / 1000.0,
        genre,
        tags,
        remote_url: permalink_url,
        artwork_url: artwork,
        publisher_artist,
        uploader_avatar_url: uploader_avatar,
        uploader_user_id: uploader_uid,
        uploader_verified,
    })
}

pub fn upgrade_artwork(url: &str) -> String {
    url.replace("-large.", "-t500x500.")
        .replace("-large?", "-t500x500?")
}

pub fn urlencoding(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}
