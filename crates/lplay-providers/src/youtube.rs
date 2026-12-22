use anyhow::{Context, Result};
use lplay_core::{
    AudioQualityTier, PlaybackAsset, PlaybackAssetKind, RemoteExtractorConfig, RemotePlaylist,
    RemoteSearchPage, RemoteTrack,
};
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

const DEFAULT_WEB_REMIX_VER: &str = "1.20261115.01.00";
const DEFAULT_IOS_VER: &str = "20.48.3";
const DEFAULT_ANDROID_VR_VER: &str = "1.65.10";

#[derive(Clone)]
pub struct YouTubeMusicProvider {
    client: Client,
    config: RemoteExtractorConfig,
    cookie: Option<String>,
    po_token: Option<String>,
}

impl YouTubeMusicProvider {
    pub fn new(
        config: RemoteExtractorConfig,
        cookie: Option<String>,
        po_token: Option<String>,
    ) -> Self {
        let client = crate::http_client::build_http_client(
            crate::http_client::BROWSER_USER_AGENT,
            Duration::from_secs(20),
        );
        Self {
            client,
            config,
            cookie: cookie.filter(|s| !s.trim().is_empty()),
            po_token: po_token.filter(|s| !s.trim().is_empty()),
        }
    }

    pub fn update_auth(&mut self, cookie: Option<String>, po_token: Option<String>) {
        self.cookie = cookie.filter(|s| !s.trim().is_empty());
        self.po_token = po_token.filter(|s| !s.trim().is_empty());
    }

    pub fn can_handle(url: &str) -> bool {
        let lower = url.to_lowercase();
        lower.contains("youtube.com") || lower.contains("youtu.be")
    }

    fn gl(&self) -> &str {
        self.config
            .youtube_region
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("US")
    }

    fn web_remix_ver(&self) -> &str {
        self.config
            .youtube_web_remix_version
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(DEFAULT_WEB_REMIX_VER)
    }

    fn ios_ver(&self) -> &str {
        self.config
            .youtube_ios_client_version
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(DEFAULT_IOS_VER)
    }

    pub async fn search_page(&self, query: &str) -> Result<RemoteSearchPage> {
        let body = json!({
            "context": {
                "client": {
                    "clientName": "WEB_REMIX",
                    "clientVersion": self.web_remix_ver(),
                    "hl": "en",
                    "gl": self.gl(),
                }
            },
            "query": query,
            "params": "EgWKAQIIAWoKEAkQBRAKEAMQBA=="
        });
        let resp: Value = self
            .client
            .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
            .header("X-YouTube-Client-Name", "67")
            .header("X-YouTube-Client-Version", self.web_remix_ver())
            .header("Origin", "https://music.youtube.com")
            .json(&body)
            .send()
            .await
            .context("YouTube Music search")?
            .json()
            .await?;

        let mut tracks = Vec::new();
        collect_music_items(&resp, &mut tracks);
        Ok(RemoteSearchPage {
            tracks,
            next_cursor: None,
        })
    }

    pub async fn resolve_playlist(&self, input_url: &str) -> Result<RemotePlaylist> {
        let list_id = extract_query_param(input_url, "list")
            .context("В ссылке YouTube Music не найден параметр list=")?.to_string();
        let browse_id = if list_id.starts_with("VL") {
            list_id.clone()
        } else {
            format!("VL{list_id}")
        };
        let body = json!({
            "context": {
                "client": {
                    "clientName": "WEB_REMIX",
                    "clientVersion": self.web_remix_ver(),
                    "hl": "en",
                    "gl": self.gl(),
                }
            },
            "browseId": browse_id
        });
        let resp: Value = self
            .client
            .post("https://music.youtube.com/youtubei/v1/browse?prettyPrint=false")
            .header("X-YouTube-Client-Name", "67")
            .header("Origin", "https://music.youtube.com")
            .json(&body)
            .send()
            .await?
            .json()
            .await?;

        let title = find_first_text_by_key(&resp, "header")
            .unwrap_or_else(|| "Плейлист YouTube Music".to_string());
        let mut tracks = Vec::new();
        collect_music_items(&resp, &mut tracks);
        Ok(RemotePlaylist {
            source_id: "youtube".into(),
            title,
            source_url: input_url.to_string(),
            artwork_url: tracks.first().and_then(|t| t.artwork_url.clone()),
            tracks,
        })
    }

    pub async fn resolve_playback_asset(
        &self,
        video_id: &str,
        quality: AudioQualityTier,
    ) -> Result<PlaybackAsset> {
        let clients = [
            (
                "IOS",
                "5",
                json!({
                    "clientName": "IOS",
                    "clientVersion": self.ios_ver(),
                    "deviceModel": "iPhone16,2",
                    "osName": "iPhone",
                    "osVersion": "18.5.0.22F76",
                    "hl": "en",
                    "gl": self.gl(),
                }),
                false,
            ),
            (
                "ANDROID_VR",
                "28",
                json!({
                    "clientName": "ANDROID_VR",
                    "clientVersion": DEFAULT_ANDROID_VR_VER,
                    "deviceMake": "Oculus",
                    "deviceModel": "Quest 3",
                    "androidSdkVersion": 32,
                    "osName": "Android",
                    "osVersion": "12L",
                    "hl": "en",
                    "gl": self.gl(),
                }),
                false,
            ),
            (
                "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
                "85",
                json!({
                    "clientName": "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
                    "clientVersion": "7.20260601.10.00",
                    "clientScreen": "EMBED",
                    "hl": "en",
                    "gl": self.gl(),
                }),
                true,
            ),
        ];

        for (name, cid, client_obj, use_cookie) in clients {
            let mut body = json!({
                "context": {
                    "client": client_obj,
                    "thirdParty": { "embedUrl": "https://music.youtube.com/" }
                },
                "videoId": video_id,
                "contentCheckOk": true,
                "racyCheckOk": true,
            });
            if let Some(pot) = &self.po_token {
                body["serviceIntegrityDimensions"] = json!({ "poToken": pot });
            }
            let mut req = self
                .client
                .post("https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false")
                .header("X-YouTube-Client-Name", cid)
                .json(&body);
            if use_cookie {
                if let Some(ck) = &self.cookie {
                    req = req.header("Cookie", ck);
                }
            }
            let Ok(resp) = req.send().await else { continue };
            let Ok(val) = resp.json::<Value>().await else {
                continue;
            };
            let Some(sd) = val.get("streamingData") else {
                continue;
            };

            if let Some(adaptive) = sd.get("adaptiveFormats").and_then(|v| v.as_array()) {
                let mut best: Option<(i64, String, String, u32)> = None;
                for f in adaptive {
                    let mime = f.get("mimeType").and_then(|v| v.as_str()).unwrap_or("");
                    if !mime.starts_with("audio/") {
                        continue;
                    }
                    let Some(url) = f.get("url").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let bitrate = f.get("bitrate").and_then(|v| v.as_i64()).unwrap_or(0);
                    let itag = f.get("itag").and_then(|v| v.as_i64()).unwrap_or(0);
                    let is_m4a = mime.contains("mp4");
                    let fmt = if is_m4a { "m4a" } else { "webm" };
                    let score = match quality {
                        AudioQualityTier::Standard => -(bitrate - 70_000).abs(),
                        _ => {
                            let mut s = bitrate;
                            if itag == 140 {
                                s += 50_000;
                            }
                            if is_m4a {
                                s += 20_000;
                            }
                            s
                        }
                    };
                    if best.as_ref().map(|b| score > b.0).unwrap_or(true) {
                        best = Some((score, url.to_string(), fmt.to_string(), (bitrate / 1000) as u32));
                    }
                }
                if let Some((_, url, fmt, kbps)) = best {
                    let final_url = if let Some(pot) = &self.po_token {
                        if !url.contains("pot=") {
                            format!("{url}&pot={pot}")
                        } else {
                            url
                        }
                    } else {
                        url
                    };
                    tracing::debug!("YouTube resolved via {name} ({fmt}, {kbps} kbps)");
                    return Ok(PlaybackAsset {
                        kind: PlaybackAssetKind::RemoteDirect {
                            url: final_url,
                            headers: HashMap::new(),
                            format: fmt,
                        },
                        bitrate_kbps: Some(kbps),
                    });
                }
            }

            if let Some(hls) = sd.get("hlsManifestUrl").and_then(|v| v.as_str()) {
                return Ok(PlaybackAsset {
                    kind: PlaybackAssetKind::RemoteHls {
                        url: hls.to_string(),
                        headers: HashMap::new(),
                        format: "m4a".into(),
                    },
                    bitrate_kbps: Some(128),
                });
            }
        }
        anyhow::bail!("Не удалось получить аудиопоток YouTube Music (BotGuard/403)")
    }
}

fn collect_music_items(val: &Value, out: &mut Vec<RemoteTrack>) {
    match val {
        Value::Object(map) => {
            if let Some(renderer) = map.get("musicResponsiveListItemRenderer") {
                if let Some(rt) = parse_responsive_item(renderer) {
                    out.push(rt);
                }
            }
            for v in map.values() {
                collect_music_items(v, out);
            }
        }
        Value::Array(arr) => {
            for v in arr {
                collect_music_items(v, out);
            }
        }
        _ => {}
    }
}

fn parse_responsive_item(item: &Value) -> Option<RemoteTrack> {
    let vid = item
        .get("playlistItemData")
        .and_then(|d| d.get("videoId"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            item.get("overlay")
                .and_then(|o| o.pointer("/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))
                .and_then(|v| v.as_str())
        })?;
    let cols = item.get("flexColumns").and_then(|v| v.as_array())?;
    let title = cols
        .first()
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text"))
        .and_then(|v| v.as_str())?
        .trim();
    let runs2 = cols
        .get(1)
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs"))
        .and_then(|v| v.as_array());
    let mut artist = String::new();
    let mut duration = 0.0;
    if let Some(arr) = runs2 {
        for r in arr {
            let txt = r.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
            if txt == "•" || txt.is_empty() {
                continue;
            }
            if let Some(sec) = parse_mmss(txt) {
                duration = sec;
            } else if artist.is_empty()
                && !matches!(txt, "Song" | "Video" | "Песня" | "Видео")
            {
                artist = txt.to_string();
            }
        }
    }
    let thumb = item
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    Some(RemoteTrack {
        source_id: "youtube".into(),
        remote_id: vid.to_string(),
        title: title.to_string(),
        artist: if artist.is_empty() {
            "YouTube Music".into()
        } else {
            artist
        },
        album: String::new(),
        duration,
        genre: String::new(),
        tags: String::new(),
        remote_url: Some(format!("https://music.youtube.com/watch?v={vid}")),
        artwork_url: thumb,
        publisher_artist: None,
        uploader_avatar_url: None,
        uploader_user_id: None,
        uploader_verified: false,
    })
}

fn parse_mmss(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() == 2 {
        let m: f64 = parts[0].parse().ok()?;
        let sec: f64 = parts[1].parse().ok()?;
        Some(m * 60.0 + sec)
    } else if parts.len() == 3 {
        let h: f64 = parts[0].parse().ok()?;
        let m: f64 = parts[1].parse().ok()?;
        let sec: f64 = parts[2].parse().ok()?;
        Some(h * 3600.0 + m * 60.0 + sec)
    } else {
        None
    }
}

fn extract_query_param<'a>(url: &'a str, key: &str) -> Option<&'a str> {
    let q = url.split_once('?')?.1;
    for pair in q.split('&') {
        let (k, v) = pair.split_once('=')?;
        if k == key {
            return Some(v);
        }
    }
    None
}

fn find_first_text_by_key(val: &Value, _key: &str) -> Option<String> {
    val.pointer("/header/musicDetailHeaderRenderer/title/runs/0/text")
        .or_else(|| val.pointer("/header/musicEditablePlaylistDetailHeaderRenderer/header/musicDetailHeaderRenderer/title/runs/0/text"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}
