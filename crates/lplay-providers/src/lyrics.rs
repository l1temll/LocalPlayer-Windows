use crate::soundcloud::urlencoding;
use anyhow::Result;
use lplay_core::{LyricLine, LyricsSource, Track, TrackLyrics};
use lplay_storage::parse_lrc_lines;
use reqwest::Client;
use serde_json::Value;
use std::time::Duration;

#[derive(Clone)]
pub struct LyricsService {
    client: Client,
}

impl LyricsService {
    pub fn new() -> Self {
        let client = Client::builder()
            .user_agent("lplay/1.0 Windows (https://github.com/l1temll/LocalPlayer-Windows)")
            .timeout(Duration::from_secs(12))
            .build()
            .unwrap_or_default();
        Self { client }
    }

    pub async fn fetch_for_track(&self, track: &Track) -> Result<Option<TrackLyrics>> {
        let artist = track.display_artist();
        let title = track.display_title();
        // 1. LRCLIB (synced LRC preferred!)
        if let Ok(Some(l)) = self.search_lrclib(&track.id, artist, title, track.duration).await {
            return Ok(Some(l));
        }
        // 2. Genius fallback (plain text)
        if let Ok(Some(g)) = self.search_genius(&track.id, artist, title).await {
            return Ok(Some(g));
        }
        Ok(None)
    }

    pub async fn search_lrclib(
        &self,
        track_id: &str,
        artist: &str,
        title: &str,
        duration: f64,
    ) -> Result<Option<TrackLyrics>> {
        let url = format!(
            "https://lrclib.net/api/get?artist_name={}&track_name={}&duration={}",
            urlencoding(artist),
            urlencoding(title),
            duration.round() as i64
        );
        if let Ok(resp) = self.client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<Value>().await {
                    if let Some(res) = parse_lrclib_item(track_id, &v) {
                        return Ok(Some(res));
                    }
                }
            }
        }
        let search_url = format!(
            "https://lrclib.net/api/search?q={}",
            urlencoding(&format!("{artist} {title}"))
        );
        let resp = self.client.get(&search_url).send().await?;
        if !resp.status().is_success() {
            return Ok(None);
        }
        let arr: Vec<Value> = resp.json().await.unwrap_or_default();
        // Prefer synced match with closest duration
        let mut best: Option<(bool, f64, TrackLyrics)> = None;
        for v in arr {
            if v.get("instrumental").and_then(|x| x.as_bool()).unwrap_or(false) {
                continue;
            }
            let Some(ly) = parse_lrclib_item(track_id, &v) else {
                continue;
            };
            let d = v.get("duration").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let diff = if duration > 0.0 && d > 0.0 {
                (d - duration).abs()
            } else {
                0.0
            };
            if duration > 0.0 && diff > 30.0 {
                continue;
            }
            let synced = ly.is_synced();
            let better = match &best {
                None => true,
                Some((bs, bd, _)) => (synced && !*bs) || (synced == *bs && diff < *bd),
            };
            if better {
                best = Some((synced, diff, ly));
            }
        }
        Ok(best.map(|(_, _, l)| l))
    }

    pub async fn search_genius(
        &self,
        track_id: &str,
        artist: &str,
        title: &str,
    ) -> Result<Option<TrackLyrics>> {
        let q = urlencoding(&format!("{artist} {title}"));
        let url = format!("https://genius.com/api/search/multi?q={q}");
        let v: Value = self.client.get(&url).send().await?.json().await?;
        let mut song_url: Option<String> = None;
        if let Some(sections) = v.pointer("/response/sections").and_then(|s| s.as_array()) {
            for sec in sections {
                if sec.get("type").and_then(|t| t.as_str()) == Some("song") {
                    if let Some(hit) = sec
                        .get("hits")
                        .and_then(|h| h.as_array())
                        .and_then(|a| a.first())
                    {
                        song_url = hit
                            .pointer("/result/url")
                            .and_then(|u| u.as_str())
                            .map(|s| s.to_string());
                        break;
                    }
                }
            }
        }
        let Some(page_url) = song_url else {
            return Ok(None);
        };
        let html = self.client.get(&page_url).send().await?.text().await?;
        let doc = scraper::Html::parse_document(&html);
        let sel = scraper::Selector::parse(r#"[data-lyrics-container="true"]"#).unwrap();
        let mut text = String::new();
        for el in doc.select(&sel) {
            let chunk = el
                .html()
                .replace("<br>", "\n")
                .replace("<br/>", "\n")
                .replace("<br />", "\n")
                .replace("</p>", "\n");
            let frag = scraper::Html::parse_fragment(&chunk);
            for t in frag.root_element().text() {
                text.push_str(t);
            }
            text.push('\n');
        }
        let cleaned = text.trim().to_string();
        if cleaned.is_empty() {
            return Ok(None);
        }
        let lines = cleaned
            .lines()
            .enumerate()
            .map(|(id, t)| LyricLine {
                id,
                time_sec: None,
                text: t.to_string(),
            })
            .collect();
        Ok(Some(TrackLyrics {
            track_id: track_id.to_string(),
            source: LyricsSource::Genius,
            plain_text: cleaned,
            lrc_text: None,
            lines,
        }))
    }
}

fn parse_lrclib_item(track_id: &str, v: &Value) -> Option<TrackLyrics> {
    let synced = v
        .get("syncedLyrics")
        .and_then(|x| x.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string());
    let plain = v
        .get("plainLyrics")
        .and_then(|x| x.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string());
    if synced.is_none() && plain.is_none() {
        return None;
    }
    let lines = if let Some(ref lrc) = synced {
        parse_lrc_lines(lrc)
    } else {
        plain
            .as_deref()
            .unwrap_or("")
            .lines()
            .enumerate()
            .map(|(id, t)| LyricLine {
                id,
                time_sec: None,
                text: t.to_string(),
            })
            .collect()
    };
    Some(TrackLyrics {
        track_id: track_id.to_string(),
        source: LyricsSource::Lrclib,
        plain_text: plain.unwrap_or_else(|| {
            lines
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        }),
        lrc_text: synced,
        lines,
    })
}
