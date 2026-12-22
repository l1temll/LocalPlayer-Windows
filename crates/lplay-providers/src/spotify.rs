use crate::soundcloud::SoundCloudProvider;
use crate::youtube::YouTubeMusicProvider;
use anyhow::{Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use lplay_core::RemoteTrack;
use once_cell::sync::Lazy;
use regex::Regex;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::Duration;

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const DEFAULT_PATHFINDER_HASH: &str =
    "9d10e82a075b6d371a5a8161fc8b1b802ca55971d52bb79d127a0251a432c57e";
const MAX_SPOTIFY_TRACKS: usize = 2000;

static NEXT_DATA_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?is)<script[^>]*id=["']__NEXT_DATA__["'][^>]*>(.*?)</script>"#).unwrap()
});
static WEB_PLAYER_JS_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"https://open\.spotifycdn\.com/cdn/build/web-player/web-player\.[A-Za-z0-9_-]+\.js"#)
        .unwrap()
});
static PATHFINDER_HASH_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#""(?:fetchPlaylistContents|fetchPlaylist)","query","([a-f0-9]{64})""#).unwrap()
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpotifyMatchSource {
    SoundCloud,
    YouTube,
    Auto,
}

#[derive(Debug, Clone)]
pub struct SpotifyTrackItem {
    pub spotify_id: Option<String>,
    pub title: String,
    pub artist: String,
    pub duration_ms: i64,
}

#[derive(Debug, Clone)]
pub struct SpotifyPlaylistMeta {
    pub title: String,
    pub artwork_url: Option<String>,
    pub items: Vec<SpotifyTrackItem>,
}

pub struct SpotifyImportService {
    client: Client,
}

impl SpotifyImportService {
    pub fn new() -> Self {
        Self {
            client: crate::http_client::build_http_client(USER_AGENT, Duration::from_secs(20)),
        }
    }

    pub fn can_handle(url: &str) -> bool {
        let l = url.trim().to_lowercase();
        l.contains("spotify.com")
            || l.contains("spotify.link")
            || l.contains("spoti.fi")
            || l.contains("spotify.app.link")
            || l.starts_with("spotify:")
    }

    /// 3-level cascade matching iOS LocalPlayer:
    /// 1. Official Web API (Client Credentials)
    /// 2. Web Access Token via `sp_dc` cookie
    /// 3. Embed HTML `__NEXT_DATA__` + Pathfinder v2 GraphQL (up to 2000 tracks, zero keys!)
    pub async fn fetch_playlist(
        &self,
        input_url: &str,
        client_id: Option<&str>,
        client_secret: Option<&str>,
        sp_dc: Option<&str>,
    ) -> Result<SpotifyPlaylistMeta> {
        let mut normalized = input_url.trim().to_string();
        if normalized.contains("spotify.link")
            || normalized.contains("spoti.fi")
            || normalized.contains("spotify.app.link")
        {
            if let Ok(resp) = self.client.get(&normalized).send().await {
                normalized = resp.url().to_string();
            }
        }

        let (kind, id) =
            parse_spotify_ref(&normalized).context("Некорректная ссылка Spotify")?;

        // Level 1: Official Client Credentials
        if let (Some(cid), Some(csec)) = (
            client_id.filter(|s| !s.trim().is_empty()),
            client_secret.filter(|s| !s.trim().is_empty()),
        ) {
            if let Ok(token) = self.fetch_client_token(cid, csec).await {
                if let Ok(meta) = self.fetch_via_web_api(&kind, &id, &token).await {
                    if !meta.items.is_empty() {
                        return Ok(meta);
                    }
                }
            }
        }

        // Level 2: sp_dc cookie
        if let Some(dc) = sp_dc.filter(|s| !s.trim().is_empty()) {
            if let Ok(resp) = self
                .client
                .get("https://open.spotify.com/get_access_token?reason=transport&productType=web_player")
                .header("Cookie", format!("sp_dc={dc}"))
                .send()
                .await
            {
                if let Ok(v) = resp.json::<Value>().await {
                    if let Some(tok) = v.get("accessToken").and_then(|x| x.as_str()) {
                        if let Ok(meta) = self.fetch_via_web_api(&kind, &id, tok).await {
                            if !meta.items.is_empty() {
                                return Ok(meta);
                            }
                        }
                    }
                }
            }
        }

        // Level 3: Embed HTML __NEXT_DATA__ + Pathfinder v2 GraphQL full pagination
        let (embed_meta, anon_token) = self.fetch_via_embed(&kind, &id).await?;
        if kind == "playlist" {
            if let Some(ref token) = anon_token {
                if !token.is_empty() {
                    if let Ok(full) = self
                        .fetch_playlist_via_pathfinder(&id, &embed_meta, token)
                        .await
                    {
                        if full.items.len() >= embed_meta.items.len() && !full.items.is_empty() {
                            return Ok(full);
                        }
                    }
                    if embed_meta.items.len() >= 90 {
                        if let Ok(full_api) = self.fetch_via_web_api(&kind, &id, token).await {
                            if full_api.items.len() > embed_meta.items.len() {
                                return Ok(full_api);
                            }
                        }
                    }
                }
            }
        }

        if embed_meta.items.is_empty() {
            anyhow::bail!("В плейлисте Spotify не найдено треков. Убедитесь, что он открытый (Public).");
        }
        Ok(embed_meta)
    }

    async fn fetch_client_token(&self, cid: &str, secret: &str) -> Result<String> {
        let basic = STANDARD.encode(format!("{cid}:{secret}"));
        let v: Value = self
            .client
            .post("https://accounts.spotify.com/api/token")
            .header("Authorization", format!("Basic {basic}"))
            .form(&[("grant_type", "client_credentials")])
            .send()
            .await?
            .json()
            .await?;
        v.get("access_token")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string())
            .context("no spotify token")
    }

    async fn fetch_via_web_api(
        &self,
        kind: &str,
        id: &str,
        token: &str,
    ) -> Result<SpotifyPlaylistMeta> {
        let url = format!("https://api.spotify.com/v1/{kind}s/{id}");
        let v: Value = self
            .client
            .get(&url)
            .bearer_auth(token)
            .send()
            .await?
            .json()
            .await?;
        let title = v
            .get("name")
            .and_then(|x| x.as_str())
            .unwrap_or("Плейлист Spotify")
            .to_string();
        let art = v
            .pointer("/images/0/url")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string());
        let mut items = Vec::new();
        if kind == "track" {
            if let Some(it) = parse_api_track(&v) {
                items.push(it);
            }
        } else {
            let mut next = v.get("tracks").and_then(|t| {
                if let Some(arr) = t.get("items").and_then(|a| a.as_array()) {
                    for item in arr {
                        let tr = item.get("track").unwrap_or(item);
                        if let Some(it) = parse_api_track(tr) {
                            items.push(it);
                        }
                    }
                }
                t.get("next").and_then(|x| x.as_str()).map(|s| s.to_string())
            });
            for _ in 0..20 {
                let Some(nu) = next.take() else { break };
                if items.len() >= MAX_SPOTIFY_TRACKS {
                    break;
                }
                let page: Value = self
                    .client
                    .get(&nu)
                    .bearer_auth(token)
                    .send()
                    .await?
                    .json()
                    .await?;
                if let Some(arr) = page.get("items").and_then(|a| a.as_array()) {
                    for item in arr {
                        let tr = item.get("track").unwrap_or(item);
                        if let Some(it) = parse_api_track(tr) {
                            items.push(it);
                        }
                    }
                }
                next = page
                    .get("next")
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string());
            }
        }
        Ok(SpotifyPlaylistMeta {
            title,
            artwork_url: art,
            items,
        })
    }

    async fn fetch_via_embed(
        &self,
        kind: &str,
        id: &str,
    ) -> Result<(SpotifyPlaylistMeta, Option<String>)> {
        let html = self
            .client
            .get(format!("https://open.spotify.com/embed/{kind}/{id}"))
            .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
            .header("Accept-Language", "ru-RU,ru;q=0.9,en-US;q=0.8,en;q=0.7")
            .send()
            .await
            .context("Не удалось загрузить страницу Spotify Embed")?
            .text()
            .await?;

        let caps = NEXT_DATA_RE
            .captures(&html)
            .context("Spotify embed __NEXT_DATA__ не найден (возможно блокировка/VPN)")?;
        let json_text = caps[1].trim();
        let root: Value =
            serde_json::from_str(json_text).context("Ошибка разбора JSON Spotify Embed")?;

        let anon_token = root
            .pointer("/props/pageProps/state/settings/session/accessToken")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let entity = root
            .pointer("/props/pageProps/state/data/entity")
            .or_else(|| root.pointer("/props/pageProps/state/data/defaultAudioFileObject"))
            .with_context(|| {
                let pp = root.pointer("/props/pageProps");
                format!(
                    "Spotify Embed без entity (kind={kind}, id={id}, pageProps={})",
                    pp.map(|v| {
                        let s = v.to_string();
                        s.chars().take(600).collect::<String>()
                    })
                    .unwrap_or_default()
                )
            })?;

        let title = entity
            .get("name")
            .or_else(|| entity.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("Плейлист Spotify")
            .to_string();

        let artwork_url = entity
            .pointer("/coverArt/sources/0/url")
            .or_else(|| entity.pointer("/visualIdentity/image/0/url"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let mut items = Vec::new();
        if let Some(list) = entity.get("trackList").and_then(|v| v.as_array()) {
            for t in list {
                let tname = t.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
                let artist = t
                    .get("subtitle")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .replace('\u{00A0}', " ")
                    .trim()
                    .to_string();
                let dur = t.get("duration").and_then(|v| v.as_i64()).unwrap_or(0);
                let sid = t
                    .get("uri")
                    .and_then(|v| v.as_str())
                    .and_then(extract_spotify_id);
                if !tname.is_empty() {
                    items.push(SpotifyTrackItem {
                        spotify_id: sid,
                        title: tname.to_string(),
                        artist,
                        duration_ms: dur,
                    });
                }
            }
        } else if kind == "track" {
            let dur = entity.get("duration").and_then(|v| v.as_i64()).unwrap_or(0);
            let artist = entity
                .get("subtitle")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .replace('\u{00A0}', " ")
                .trim()
                .to_string();
            items.push(SpotifyTrackItem {
                spotify_id: Some(id.to_string()),
                title: title.clone(),
                artist,
                duration_ms: dur,
            });
        }

        Ok((
            SpotifyPlaylistMeta {
                title,
                artwork_url,
                items,
            },
            anon_token,
        ))
    }

    async fn fetch_playlist_via_pathfinder(
        &self,
        entity_id: &str,
        embed_meta: &SpotifyPlaylistMeta,
        token: &str,
    ) -> Result<SpotifyPlaylistMeta> {
        let mut hash = DEFAULT_PATHFINDER_HASH.to_string();
        let mut refreshed = false;
        let mut items = Vec::new();
        let mut seen = HashSet::new();
        let mut offset = 0usize;
        let mut expected_total = usize::MAX;

        for _ in 0..25 {
            if items.len() >= MAX_SPOTIFY_TRACKS || offset >= expected_total {
                break;
            }
            let payload = json!({
                "variables": {
                    "uri": format!("spotify:playlist:{entity_id}"),
                    "offset": offset,
                    "limit": 100,
                    "enableWatchFeedEntrypoint": false
                },
                "operationName": "fetchPlaylistContents",
                "extensions": {
                    "persistedQuery": {
                        "version": 1,
                        "sha256Hash": hash
                    }
                }
            });
            let resp = self
                .client
                .post("https://api-partner.spotify.com/pathfinder/v2/query")
                .bearer_auth(token)
                .header("app-platform", "WebPlayer")
                .json(&payload)
                .send()
                .await?;
            let val: Value = resp.json().await?;
            if let Some(errs) = val.get("errors").and_then(|e| e.as_array()) {
                let not_found = errs.iter().any(|e| {
                    e.get("message")
                        .and_then(|m| m.as_str())
                        .map(|m| m.to_lowercase().contains("persistedquerynotfound"))
                        .unwrap_or(false)
                });
                if not_found && !refreshed {
                    if let Ok(fresh) = self.refresh_pathfinder_hash(entity_id).await {
                        hash = fresh;
                        refreshed = true;
                        continue;
                    }
                }
                break;
            }
            let Some(content) = val.pointer("/data/playlistV2/content") else {
                break;
            };
            if let Some(tc) = content.get("totalCount").and_then(|x| x.as_u64()) {
                expected_total = (tc as usize).min(MAX_SPOTIFY_TRACKS);
            }
            let Some(arr) = content.get("items").and_then(|x| x.as_array()) else {
                break;
            };
            let raw_count = arr.len();
            let mut added = 0usize;
            for entry in arr {
                if let Some(item) = parse_pathfinder_item(entry) {
                    let key = item
                        .spotify_id
                        .clone()
                        .unwrap_or_else(|| format!("{}|{}", item.artist.to_lowercase(), item.title.to_lowercase()));
                    if seen.insert(key) {
                        items.push(item);
                        added += 1;
                    }
                }
            }
            if raw_count == 0 || raw_count < 100 || added == 0 {
                break;
            }
            offset += raw_count;
        }

        if items.is_empty() {
            anyhow::bail!("Pathfinder returned empty");
        }
        Ok(SpotifyPlaylistMeta {
            title: embed_meta.title.clone(),
            artwork_url: embed_meta.artwork_url.clone(),
            items,
        })
    }

    async fn refresh_pathfinder_hash(&self, playlist_id: &str) -> Result<String> {
        let html = self
            .client
            .get(format!("https://open.spotify.com/playlist/{playlist_id}"))
            .send()
            .await?
            .text()
            .await?;
        let js_url = WEB_PLAYER_JS_RE
            .find(&html)
            .context("web-player js not found")?
            .as_str()
            .to_string();
        let js = self.client.get(&js_url).send().await?.text().await?;
        let caps = PATHFINDER_HASH_RE
            .captures(&js)
            .context("pathfinder hash not found")?;
        Ok(caps[1].to_string())
    }
}

fn parse_pathfinder_item(entry: &Value) -> Option<SpotifyTrackItem> {
    let data = entry.pointer("/itemV2/data")?;
    let typename = data.get("__typename").and_then(|v| v.as_str()).unwrap_or("");
    if typename.contains("LocalTrack") {
        let name = data.get("name").and_then(|v| v.as_str())?.trim();
        let artist = data
            .get("artistName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let dur_ms = data
            .pointer("/localTrackDuration/totalMilliseconds")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        return (!name.is_empty()).then(|| SpotifyTrackItem {
            spotify_id: None,
            title: name.to_string(),
            artist: artist.to_string(),
            duration_ms: dur_ms,
        });
    }
    let name = data.get("name").and_then(|v| v.as_str())?.trim();
    if name.is_empty() {
        return None;
    }
    let sid = data
        .get("uri")
        .and_then(|v| v.as_str())
        .and_then(extract_spotify_id);
    let artists: Vec<&str> = data
        .pointer("/artists/items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a.pointer("/profile/name").and_then(|n| n.as_str()))
                .collect()
        })
        .unwrap_or_default();
    let dur_ms = data
        .pointer("/trackDuration/totalMilliseconds")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    Some(SpotifyTrackItem {
        spotify_id: sid,
        title: name.to_string(),
        artist: artists.join(", "),
        duration_ms: dur_ms,
    })
}

fn extract_spotify_id(uri: &str) -> Option<String> {
    uri.rsplit(':').next().map(|s| s.to_string())
}

/// Match a single Spotify track against SoundCloud/YouTube with strict scoring.
pub async fn match_track(
    item: &SpotifyTrackItem,
    source: SpotifyMatchSource,
    sc: &SoundCloudProvider,
    yt: &YouTubeMusicProvider,
) -> Option<RemoteTrack> {
    let query = format!("{} {}", item.artist, item.title);
    let dur_sec = item.duration_ms as f64 / 1000.0;

    if matches!(source, SpotifyMatchSource::SoundCloud | SpotifyMatchSource::Auto) {
        if let Ok(page) = sc.search_page(&query, None, 12).await {
            if let Some(best) =
                pick_best_candidate(&item.title, &item.artist, dur_sec, page.tracks, 0.56)
            {
                return Some(best);
            }
        }
    }
    if matches!(source, SpotifyMatchSource::YouTube | SpotifyMatchSource::Auto) {
        if let Ok(page) = yt.search_page(&query).await {
            if let Some(best) =
                pick_best_candidate(&item.title, &item.artist, dur_sec, page.tracks, 0.52)
            {
                return Some(best);
            }
        }
    }
    None
}

fn pick_best_candidate(
    title: &str,
    artist: &str,
    dur_sec: f64,
    candidates: Vec<RemoteTrack>,
    threshold: f64,
) -> Option<RemoteTrack> {
    let t_tokens = word_tokens(title);
    let a_tokens = word_tokens(artist);
    let orig_lower = format!("{title} {artist}").to_lowercase();
    let junk_words = [
        "slowed", "reverb", "nightcore", "8d", "karaoke", "cover", "кавер", "remix", "minus",
        "минус", "mashup", "sped up", "speed up", "type beat", "bass boosted",
    ];
    let mut best: Option<(f64, RemoteTrack)> = None;
    for c in candidates {
        let cl = c.title.to_lowercase();
        if junk_words
            .iter()
            .any(|j| cl.contains(j) && !orig_lower.contains(j))
        {
            continue;
        }
        if dur_sec > 30.0 && c.duration > 0.0 && (c.duration - dur_sec).abs() > 35.0 {
            continue;
        }
        let ct = word_tokens(&c.title);
        let ca = word_tokens(&format!("{} {}", c.artist, c.title));
        let title_score = jaccard(&t_tokens, &ct) * 0.28 + recall(&t_tokens, &ct) * 0.24;
        let artist_score = recall(&a_tokens, &ca) * 0.34;
        let dur_bonus = if dur_sec > 0.0 && c.duration > 0.0 {
            let d = (c.duration - dur_sec).abs();
            if d <= 5.0 {
                0.35
            } else if d <= 12.0 {
                0.16
            } else if d <= 20.0 {
                0.06
            } else {
                -0.08
            }
        } else {
            0.0
        };
        let total = title_score + artist_score + dur_bonus;
        if total >= threshold && best.as_ref().map(|b| total > b.0).unwrap_or(true) {
            best = Some((total, c));
        }
    }
    best.map(|(_, t)| t)
}

fn word_tokens(s: &str) -> HashSet<String> {
    s.to_lowercase()
        .replace('ё', "е")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 2)
        .map(|w| w.to_string())
        .collect()
}

fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let uni = a.union(b).count() as f64;
    inter / uni
}

fn recall(needle: &HashSet<String>, haystack: &HashSet<String>) -> f64 {
    if needle.is_empty() {
        return 0.0;
    }
    needle.intersection(haystack).count() as f64 / needle.len() as f64
}

fn parse_spotify_ref(raw: &str) -> Option<(String, String)> {
    if let Some(rest) = raw.strip_prefix("spotify:") {
        let mut p = rest.split(':');
        let k = p.next()?.to_string();
        let id = p.next()?.to_string();
        return Some((k, id));
    }
    let clean = raw.split('?').next().unwrap_or(raw);
    for k in ["playlist", "album", "track"] {
        let needle = format!("/{k}/");
        if let Some(pos) = clean.find(&needle) {
            let id = clean[pos + needle.len()..].split('/').next()?.to_string();
            if !id.is_empty() {
                return Some((k.to_string(), id));
            }
        }
    }
    None
}

fn parse_api_track(v: &Value) -> Option<SpotifyTrackItem> {
    let title = v.get("name").and_then(|x| x.as_str())?.trim().to_string();
    let artists: Vec<&str> = v
        .get("artists")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.get("name").and_then(|n| n.as_str()))
                .collect()
        })
        .unwrap_or_default();
    let dur = v.get("duration_ms").and_then(|x| x.as_i64()).unwrap_or(0);
    let sid = v.get("id").and_then(|x| x.as_str()).map(|s| s.to_string());
    Some(SpotifyTrackItem {
        spotify_id: sid,
        title,
        artist: artists.join(", "),
        duration_ms: dur,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn live_spotify_embed_fetch() {
        let svc = SpotifyImportService::new();
        let meta = svc
            .fetch_playlist("https://open.spotify.com/playlist/1XMKwzX70DjFbJ5oDHjVwh?si=4ceeea4b364b", None, None, None)
            .await
            .expect("should parse real Spotify playlist");
        println!("Playlist: '{}' ({} tracks)", meta.title, meta.items.len());
        assert!(!meta.items.is_empty());
    }
}
