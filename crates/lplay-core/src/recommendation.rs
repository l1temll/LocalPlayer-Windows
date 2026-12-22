use crate::models::{now_unix, ListeningEvent, RemoteTrack, Track, TrackFeedbackStatus, WaveMode};
use rand::Rng;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageScript {
    Cyrillic,
    Latin,
    Mixed,
}

pub fn detect_script(text: &str) -> LanguageScript {
    let mut cyr = 0usize;
    let mut lat = 0usize;
    for ch in text.chars() {
        let code = ch as u32;
        if (0x0400..=0x04FF).contains(&code) {
            cyr += 1;
        } else if ch.is_ascii_alphabetic() {
            lat += 1;
        }
    }
    if cyr >= 2 {
        LanguageScript::Cyrillic
    } else if lat >= 3 {
        LanguageScript::Latin
    } else {
        LanguageScript::Mixed
    }
}

pub fn tokenize_tags(track_genre: &str, track_tags: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for s in [track_genre, track_tags] {
        for tok in s
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| t.chars().count() >= 3)
        {
            out.insert(tok.to_string());
        }
    }
    out
}

#[derive(Debug, Clone, Default)]
pub struct TasteInput {
    pub tracks: Vec<Track>,
    pub feedback: HashMap<String, TrackFeedbackStatus>,
    pub events: Vec<ListeningEvent>,
    pub playlist_track_ids: HashSet<String>,
    pub followed_artist_keys: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct TasteProfile {
    pub artist_affinity: HashMap<String, f64>,
    pub genre_affinity: HashMap<String, f64>,
    pub disliked_source_pairs: HashSet<String>,
    pub disliked_dedup_keys: HashSet<String>,
    pub script_pref: LanguageScript,
    pub likes_slowed: bool,
    pub likes_sped_up: bool,
    pub likes_live: bool,
    pub likes_snippet: bool,
    pub avg_duration: f64,
    pub top_seed_track_ids: Vec<String>,
    pub top_artist_keys: Vec<String>,
}

impl TasteProfile {
    pub fn build(input: &TasteInput) -> Self {
        let by_id: HashMap<&str, &Track> = input.tracks.iter().map(|t| (t.id.as_str(), t)).collect();
        let mut artist_aff: HashMap<String, f64> = HashMap::new();
        let mut genre_aff: HashMap<String, f64> = HashMap::new();
        let mut disliked_pairs = HashSet::new();
        let mut disliked_dedup = HashSet::new();
        let mut cyr_score = 0.0;
        let mut lat_score = 0.0;
        let mut version_completed: HashMap<String, usize> = HashMap::new();
        let mut version_liked: HashMap<String, usize> = HashMap::new();
        let mut dur_sum = 0.0;
        let mut dur_cnt = 0usize;
        let mut track_score: HashMap<String, f64> = HashMap::new();

        for ak in &input.followed_artist_keys {
            *artist_aff.entry(ak.clone()).or_insert(0.0) += 5.0;
        }

        for tid in &input.playlist_track_ids {
            if let Some(t) = by_id.get(tid.as_str()) {
                add_artist_weight(&mut artist_aff, t, 3.0);
                for g in tokenize_tags(&t.genre, &t.tags) {
                    *genre_aff.entry(g).or_insert(0.0) += 1.0;
                }
                *track_score.entry(t.id.clone()).or_insert(0.0) += 2.0;
            }
        }

        for (tid, status) in &input.feedback {
            let Some(t) = by_id.get(tid.as_str()) else {
                continue;
            };
            match status {
                TrackFeedbackStatus::Liked => {
                    add_artist_weight(&mut artist_aff, t, 4.5);
                    for g in tokenize_tags(&t.genre, &t.tags) {
                        *genre_aff.entry(g).or_insert(0.0) += 2.0;
                    }
                    *track_score.entry(t.id.clone()).or_insert(0.0) += 4.5;
                    if let Some(v) = &t.version_tag {
                        *version_liked.entry(v.clone()).or_insert(0) += 1;
                    }
                    match detect_script(&format!("{} {}", t.display_artist(), t.display_title())) {
                        LanguageScript::Cyrillic => cyr_score += 2.0,
                        LanguageScript::Latin => lat_score += 2.0,
                        LanguageScript::Mixed => {}
                    }
                }
                TrackFeedbackStatus::Disliked => {
                    add_artist_weight(&mut artist_aff, t, -3.5);
                    disliked_pairs.insert(t.source_pair());
                    disliked_dedup.insert(t.dedup_key());
                }
                TrackFeedbackStatus::Neutral => {}
            }
        }

        for ev in input.events.iter().take(1200) {
            let Some(t) = by_id.get(ev.track_id.as_str()) else {
                continue;
            };
            if ev.completion_ratio >= 0.72 {
                let entry = track_score.entry(t.id.clone()).or_insert(0.0);
                *entry = (*entry + 1.5).min(4.5);
                add_artist_weight(&mut artist_aff, t, 1.5);
                for g in tokenize_tags(&t.genre, &t.tags) {
                    *genre_aff.entry(g).or_insert(0.0) += 0.6;
                }
                if let Some(v) = &t.version_tag {
                    *version_completed.entry(v.clone()).or_insert(0) += 1;
                }
                if t.duration > 30.0 && t.duration < 900.0 {
                    dur_sum += t.duration;
                    dur_cnt += 1;
                }
                match detect_script(&format!("{} {}", t.display_artist(), t.display_title())) {
                    LanguageScript::Cyrillic => cyr_score += 1.0,
                    LanguageScript::Latin => lat_score += 1.0,
                    LanguageScript::Mixed => {}
                }
            } else if ev.was_skipped && ev.listened_duration < 18.0 && ev.completion_ratio < 0.25 {
                add_artist_weight(&mut artist_aff, t, -1.5);
            }
        }

        let script_pref = if cyr_score > lat_score * 1.15 {
            LanguageScript::Cyrillic
        } else if lat_score > cyr_score * 1.15 {
            LanguageScript::Latin
        } else {
            LanguageScript::Mixed
        };

        let mut ranked_seeds: Vec<(String, f64)> = track_score.into_iter().collect();
        ranked_seeds.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let top_seed_track_ids = ranked_seeds.into_iter().take(5).map(|(id, _)| id).collect();

        let mut ranked_artists: Vec<(String, f64)> = artist_aff.clone().into_iter().collect();
        ranked_artists.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let top_artist_keys = ranked_artists
            .into_iter()
            .filter(|(_, s)| *s > 0.0)
            .take(6)
            .map(|(k, _)| k)
            .collect();

        Self {
            artist_affinity: artist_aff,
            genre_affinity: genre_aff,
            disliked_source_pairs: disliked_pairs,
            disliked_dedup_keys: disliked_dedup,
            script_pref,
            likes_slowed: version_completed.get("slowed").copied().unwrap_or(0) >= 3
                || version_liked.get("slowed").copied().unwrap_or(0) >= 2,
            likes_sped_up: version_completed.get("sped_up").copied().unwrap_or(0) >= 3
                || version_liked.get("sped_up").copied().unwrap_or(0) >= 2,
            likes_live: version_completed.get("live").copied().unwrap_or(0) >= 3
                || version_liked.get("live").copied().unwrap_or(0) >= 2,
            likes_snippet: version_completed.get("snippet").copied().unwrap_or(0) >= 3
                || version_liked.get("snippet").copied().unwrap_or(0) >= 2,
            avg_duration: if dur_cnt > 0 {
                dur_sum / dur_cnt as f64
            } else {
                200.0
            },
            top_seed_track_ids,
            top_artist_keys,
        }
    }

    pub fn version_penalty(&self, version_tag: Option<&str>) -> f64 {
        match version_tag {
            Some("slowed") if !self.likes_slowed => 0.45,
            Some("sped_up") if !self.likes_sped_up => 0.45,
            Some("live") if !self.likes_live => 0.45,
            Some("snippet") if !self.likes_snippet => 0.65,
            _ => 0.0,
        }
    }
}

fn add_artist_weight(map: &mut HashMap<String, f64>, track: &Track, weight: f64) {
    let key = track.effective_artist_key();
    if !key.is_empty() {
        *map.entry(key).or_insert(0.0) += weight;
    }
    for feat in &track.featured_artist_keys {
        if !feat.is_empty() {
            *map.entry(feat.clone()).or_insert(0.0) += weight * 0.45;
        }
    }
}

pub fn build_wave_queue(
    input: &TasteInput,
    mode: WaveMode,
    seed_track: Option<&Track>,
    limit: usize,
    more_discovery: bool,
) -> Vec<Track> {
    let profile = TasteProfile::build(input);
    let now = now_unix();
    let by_id: HashMap<&str, &Track> = input.tracks.iter().map(|t| (t.id.as_str(), t)).collect();

    let mut play_count: HashMap<&str, usize> = HashMap::new();
    let mut skip_count: HashMap<&str, usize> = HashMap::new();
    let mut last_played: HashMap<&str, f64> = HashMap::new();
    let mut recent_dedup_keys: HashSet<String> = HashSet::new();
    let mut momentum_artists: HashMap<String, f64> = HashMap::new();
    let mut momentum_tags: HashMap<String, f64> = HashMap::new();

    for (idx, ev) in input.events.iter().take(2000).enumerate() {
        *play_count.entry(ev.track_id.as_str()).or_insert(0) += 1;
        if ev.was_skipped && ev.completion_ratio < 0.25 {
            *skip_count.entry(ev.track_id.as_str()).or_insert(0) += 1;
        }
        let lp = last_played.entry(ev.track_id.as_str()).or_insert(0.0);
        if ev.started_at > *lp {
            *lp = ev.started_at;
        }
        if idx < 20 && (now - ev.started_at) < 7200.0 {
            if let Some(t) = by_id.get(ev.track_id.as_str()) {
                recent_dedup_keys.insert(t.dedup_key());
            }
        }
        if idx < 8 && (now - ev.started_at) < 45.0 * 60.0 {
            if let Some(t) = by_id.get(ev.track_id.as_str()) {
                if ev.completion_ratio >= 0.70 {
                    *momentum_artists.entry(t.effective_artist_key()).or_insert(0.0) += 0.10;
                    for g in tokenize_tags(&t.genre, &t.tags) {
                        *momentum_tags.entry(g).or_insert(0.0) += 0.04;
                    }
                } else if ev.was_skipped && ev.listened_duration < 15.0 && (now - ev.started_at) < 1200.0 {
                    *momentum_artists.entry(t.effective_artist_key()).or_insert(0.0) -= 0.25;
                }
            }
        }
    }

    let seed_tags = seed_track
        .map(|s| tokenize_tags(&s.genre, &s.tags))
        .unwrap_or_default();
    let seed_artist = seed_track.map(|s| s.effective_artist_key());

    let max_artist = profile
        .artist_affinity
        .values()
        .cloned()
        .fold(1.0f64, f64::max);
    let max_genre = profile
        .genre_affinity
        .values()
        .cloned()
        .fold(1.0f64, f64::max);

    let mut rng = rand::thread_rng();
    let mut scored_core: Vec<(Track, f64)> = Vec::new();
    let mut scored_discovery: Vec<(Track, f64)> = Vec::new();

    for t in &input.tracks {
        if let Some(TrackFeedbackStatus::Disliked) = input.feedback.get(&t.id) {
            continue;
        }
        if profile.disliked_source_pairs.contains(&t.source_pair())
            || profile.disliked_dedup_keys.contains(&t.dedup_key())
        {
            continue;
        }

        let a_key = t.effective_artist_key();
        let tags = tokenize_tags(&t.genre, &t.tags);
        let norm_artist = (profile.artist_affinity.get(&a_key).copied().unwrap_or(0.0) / max_artist)
            .clamp(-1.0, 1.0);
        let norm_genre = if tags.is_empty() {
            0.0
        } else {
            (tags
                .iter()
                .map(|g| profile.genre_affinity.get(g).copied().unwrap_or(0.0))
                .sum::<f64>()
                / (tags.len() as f64 * max_genre))
                .clamp(0.0, 1.0)
        };

        let is_liked = matches!(input.feedback.get(&t.id), Some(TrackFeedbackStatus::Liked))
            || t.is_favorite;
        let in_playlist = input.playlist_track_ids.contains(&t.id);
        let plays = play_count.get(t.id.as_str()).copied().unwrap_or(0);
        let skips = skip_count.get(t.id.as_str()).copied().unwrap_or(0);
        let taste_affinity = ((if is_liked { 0.6 } else { 0.0 })
            + (if in_playlist { 0.3 } else { 0.0 })
            + (plays.min(5) as f64) * 0.08)
            .clamp(0.0, 1.0);
        let novelty = 1.0 / (1.0 + plays as f64 * 0.4);
        let rarity = 1.0 / (1.0 + plays as f64);

        let context_fit = if let Some(sa) = &seed_artist {
            let same_art = if *sa == a_key { 0.65 } else { 0.0 };
            let tag_overlap = if seed_tags.is_empty() || tags.is_empty() {
                0.0
            } else {
                seed_tags.intersection(&tags).count() as f64
                    / seed_tags.len().max(1) as f64
                    * 0.35
            };
            (same_art + tag_overlap).clamp(0.0, 1.0)
        } else {
            norm_genre
        };

        let track_script = detect_script(&format!("{} {}", t.display_artist(), t.display_title()));
        let script_bonus = if profile.script_pref != LanguageScript::Mixed
            && track_script == profile.script_pref
        {
            0.14
        } else {
            0.0
        };

        let lp_age = now - last_played.get(t.id.as_str()).copied().unwrap_or(0.0);
        let rep_penalty = if lp_age < 7200.0 || recent_dedup_keys.contains(&t.dedup_key()) {
            0.95
        } else if lp_age < 43200.0 {
            0.35
        } else {
            0.0
        };
        let skip_penalty = (skips.min(4) as f64) * 0.18;
        let version_pen = profile.version_penalty(t.version_tag.as_deref());
        let dur_fit = if t.duration > 660.0 {
            -0.25
        } else if (t.duration - profile.avg_duration).abs() / profile.avg_duration.max(60.0) < 0.35
        {
            0.05
        } else {
            0.0
        };
        let momentum = momentum_artists.get(&a_key).copied().unwrap_or(0.0)
            + tags
                .iter()
                .map(|g| momentum_tags.get(g).copied().unwrap_or(0.0))
                .sum::<f64>()
                .min(0.12);
        let jitter: f64 = rng.gen_range(-0.06..=0.06);

        let score = match mode {
            WaveMode::MyWave => {
                0.26 * taste_affinity
                    + 0.20 * norm_artist
                    + 0.20 * norm_genre
                    + 0.12 * context_fit
                    + 0.14 * novelty
                    + script_bonus
                    + momentum
                    + dur_fit
                    - skip_penalty
                    - rep_penalty
                    - version_pen
                    + jitter
            }
            WaveMode::Forgotten => {
                let loved = if is_liked {
                    1.0
                } else if in_playlist {
                    0.6
                } else {
                    (plays.min(4) as f64) * 0.15
                };
                let age_boost = (lp_age / (14.0 * 86400.0)).clamp(0.0, 1.0);
                loved * 0.6 + age_boost * 0.4 + script_bonus - rep_penalty - version_pen * 0.5
                    + jitter
            }
            WaveMode::Discovery => {
                rarity * 0.60 + norm_artist * 0.20 + norm_genre * 0.15 + script_bonus
                    - skip_penalty
                    - version_pen
                    + jitter
            }
            WaveMode::Similar => {
                context_fit * 0.60 + norm_artist * 0.20 + taste_affinity * 0.15 + script_bonus
                    - rep_penalty
                    - version_pen * 0.6
                    + jitter
            }
        };

        if t.is_discovery || plays == 0 {
            scored_discovery.push((t.clone(), score));
        } else {
            scored_core.push((t.clone(), score));
        }
    }

    scored_core.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored_discovery.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    // Blend core and discovery with artist cooldown (<=1 per window of 3)
    let mut blended = Vec::new();
    let mut recent_artists: Vec<String> = Vec::new();
    let mut core_pool: Vec<Track> = scored_core.into_iter().map(|(t, _)| t).collect();
    let mut disc_pool: Vec<Track> = scored_discovery.into_iter().map(|(t, _)| t).collect();

    let disc_every = if more_discovery { 2 } else { 5 };
    let mut step = 0usize;
    while blended.len() < limit && (!core_pool.is_empty() || !disc_pool.is_empty()) {
        let prefer_disc =
            mode == WaveMode::Discovery || (step % disc_every == disc_every - 1 && !disc_pool.is_empty());
        let chosen = if prefer_disc && !disc_pool.is_empty() {
            pop_with_cooldown(&mut disc_pool, &recent_artists)
                .or_else(|| pop_with_cooldown(&mut core_pool, &recent_artists))
        } else {
            pop_with_cooldown(&mut core_pool, &recent_artists)
                .or_else(|| pop_with_cooldown(&mut disc_pool, &recent_artists))
        };
        let Some(track) = chosen else { break };
        recent_artists.push(track.effective_artist_key());
        if recent_artists.len() > 2 {
            recent_artists.remove(0);
        }
        blended.push(track);
        step += 1;
    }

    blended
}

fn pop_with_cooldown(pool: &mut Vec<Track>, recent_artists: &[String]) -> Option<Track> {
    if pool.is_empty() {
        return None;
    }
    if let Some(pos) = pool
        .iter()
        .position(|t| !recent_artists.contains(&t.effective_artist_key()))
    {
        Some(pool.remove(pos))
    } else {
        Some(pool.remove(0))
    }
}

pub fn rank_online_discoveries(
    candidates: Vec<RemoteTrack>,
    profile: &TasteProfile,
    existing_pairs: &HashSet<String>,
    followed: &HashSet<String>,
    seed_tags: &HashSet<String>,
    limit: usize,
) -> Vec<RemoteTrack> {
    let mut rng = rand::thread_rng();
    let mut scored: Vec<(RemoteTrack, f64)> = candidates
        .into_iter()
        .filter(|rt| {
            rt.duration >= 42.0
                && rt.duration <= 660.0
                && !existing_pairs.contains(&rt.id())
                && !profile.disliked_source_pairs.contains(&rt.id())
        })
        .filter_map(|rt| {
            let meta = crate::artist_resolver::resolve_remote(&rt);
            if meta.version_tag.as_deref() == Some("snippet") {
                return None;
            }
            let d_key = meta.dedup_key.clone();
            if profile.disliked_dedup_keys.contains(&d_key) {
                return None;
            }
            let mut score = 0.25;
            let script = detect_script(&format!("{} {}", meta.canonical_artist, meta.clean_title));
            if profile.script_pref != LanguageScript::Mixed {
                if script == profile.script_pref {
                    score += 0.35;
                } else if script != LanguageScript::Mixed {
                    score -= 0.35;
                } else {
                    score -= 0.20;
                }
            }
            if followed.contains(&meta.artist_key) {
                score += 0.45;
            } else if profile.top_artist_keys.contains(&meta.artist_key) {
                score += 0.32;
            }
            let tags = tokenize_tags(&rt.genre, &rt.tags);
            if !seed_tags.is_empty() && !tags.is_empty() {
                let overlap = seed_tags.intersection(&tags).count() as f64 / seed_tags.len() as f64;
                score += (overlap * 0.25).min(0.25);
            }
            score -= profile.version_penalty(meta.version_tag.as_deref()) * 1.2;
            score += rng.gen_range(-0.06..=0.06);
            Some((rt, score))
        })
        .collect();

    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(limit).map(|(rt, _)| rt).collect()
}
