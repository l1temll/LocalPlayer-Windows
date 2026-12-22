use crate::soundcloud::SoundCloudProvider;
use crate::youtube::YouTubeMusicProvider;
use anyhow::{Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use lplay_core::RemoteTrack;
use reqwest::Client;
use serde_json::Value;
use std::collections::HashSet;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpotifyMatchSource {
    SoundCloud,
    YouTube,
    Auto,
}

#[derive(Debug, Clone)]
pub struct SpotifyTrackItem {
    pub title: String,
    pub artist: String,
    pub duration_ms: i64,
}

#[derive(Debug, Clone)]
pub struct SpotifyPlaylistMeta {
    pub title: String,
    pub items: Vec<SpotifyTrackItem>,
}

pub struct SpotifyImportService {
    client: Client,
}

impl SpotifyImportService {
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_default();
        Self { client }
    }

    pub fn can_handle(url: &str) -> bool {
        let l = url.to_lowercase();
        l.contains("spotify.com")
            || l.contains("spotify.link")
            || l.contains("spoti.fi")
            || l.starts_with("spotify:")
    }

    /// 3-level cascade: Client Credentials -> sp_dc cookie -> Embed __NEXT_DATA__.
    pub async fn fetch_playlist(
        &self,
        input_url: &str,
        client_id: Option<&str>,
        client_secret: Option<&str>,
        sp_dc: Option<&str>,
    ) -> Result<SpotifyPlaylistMeta> {
        let (kind, id) = parse_spotify_ref(input_url)
            .context("Некорректная ссылка Spotify")?;

        // Level 1: Official Client Credentials
        if let (Some(cid), Some(csec)) = (
            client_id.filter(|s| !s.trim().is_empty()),
            client_secret.filter(|s| !s.trim().is_empty()),
        ) {
            if let Ok(token) = self.fetch_client_token(cid, csec).await {
                if let Ok(meta) = self.fetch_via_web_api(&kind, &id, &token).await {
                    return Ok(meta);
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
                            return Ok(meta);
                        }
                    }
                }
            }
        }

        // Level 3: Embed HTML __NEXT_DATA__ (works with zero keys/cookies!)
        self.fetch_via_embed(&kind, &id).await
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

    async fn fetch_via_web_api(&self, kind: &str, id: &str, token: &str) -> Result<SpotifyPlaylistMeta> {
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
        let mut items = Vec::new();
        if kind == "track" {
            if let Some(it) = parse_api_track(&v) {
                items.push(it);
            }
        } else {
            let mut next = v
                .get("tracks")
                .and_then(|t| {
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
                if items.len() >= 2000 {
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
        Ok(SpotifyPlaylistMeta { title, items })
    }

    async fn fetch_via_embed(&self, kind: &str, id: &str) -> Result<SpotifyPlaylistMeta> {
        let html = self
            .client
            .get(format!("https://open.spotify.com/embed/{kind}/{id}"))
            .send()
            .await?
            .text()
            .await?;
        let doc = scraper::Html::parse_document(&html);
        let sel = scraper::Selector::parse(r#"script#__NEXT_DATA__"#).unwrap();
        let json_text = doc
            .select(&sel)
            .next()
            .map(|n| n.text().collect::<String>())
            .context("Spotify embed __NEXT_DATA__ не найден")?;
        let root: Value = serde_json::from_str(&json_text)?;
        let entity = root
            .pointer("/props/pageProps/state/data/entity")
            .context("entity missing in embed")?;
        let title = entity
            .get("name")
            .or_else(|| entity.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("Плейлист Spotify")
            .to_string();
        let mut items = Vec::new();
        if let Some(list) = entity.get("trackList").and_then(|v| v.as_array()) {
            for t in list {
                let tname = t.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
                let artist = t.get("subtitle").and_then(|v| v.as_str()).unwrap_or("").trim();
                let dur = t.get("duration").and_then(|v| v.as_i64()).unwrap_or(0);
                if !tname.is_empty() {
                    items.push(SpotifyTrackItem {
                        title: tname.to_string(),
                        artist: artist.replace('\u{00A0}', " "),
                        duration_ms: dur,
                    });
                }
            }
        }
        Ok(SpotifyPlaylistMeta { title, items })
    }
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
            if let Some(best) = pick_best_candidate(&item.title, &item.artist, dur_sec, page.tracks, 0.58) {
                return Some(best);
            }
        }
    }
    if matches!(source, SpotifyMatchSource::YouTube | SpotifyMatchSource::Auto) {
        if let Ok(page) = yt.search_page(&query).await {
            if let Some(best) = pick_best_candidate(&item.title, &item.artist, dur_sec, page.tracks, 0.55) {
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
        "slowed", "reverb", "nightcore", "8d", "karaoke", "cover", "кавер", "remix",
        "minus", "минус", "mashup", "sped up", "speed up", "type beat", "bass boosted",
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
            if d <= 5.0 { 0.35 }
            else if d <= 12.0 { 0.16 }
            else if d <= 20.0 { 0.06 }
            else { -0.08 }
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
    Some(SpotifyTrackItem {
        title,
        artist: artists.join(", "),
        duration_ms: dur,
    })
}
