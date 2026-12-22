use crate::models::{RemoteTrack, Track};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTrackMetadata {
    pub canonical_artist: String,
    pub clean_title: String,
    pub artist_key: String,
    pub featured_artists: Vec<String>,
    pub featured_artist_keys: Vec<String>,
    pub version_tag: Option<String>,
    pub dedup_key: String,
}

const SEPARATORS: [&str; 4] = [" - ", " — ", " – ", " | "];

const PRESERVED_AMPERSAND_BANDS: [&str; 27] = [
    "above & beyond",
    "simon & garfunkel",
    "hall & oates",
    "mumford & sons",
    "earth, wind & fire",
    "earth wind & fire",
    "brooks & dunn",
    "belle & sebastian",
    "angus & julia stone",
    "tegan & sara",
    "chase & status",
    "ike & tina turner",
    "sonny & cher",
    "crosby, stills & nash",
    "emerson, lake & palmer",
    "iron & wine",
    "she & him",
    "florence & the machine",
    "kool & the gang",
    "tom petty & the heartbreakers",
    "sly & the family stone",
    "nick cave & the bad seeds",
    "huey lewis & the news",
    "daryl hall & john oates",
    "harris & ford",
    "t & sugah",
    "mack & ryan",
];

const REUPLOADER_SUBSTRINGS: [&str; 26] = [
    "archv",
    "repost",
    "reupload",
    "slowed",
    "reverb",
    "lyrics",
    "слив",
    "перезалив",
    "t.me/",
    "tg:",
    "fanpage",
    "fanclub",
    "official music",
    "music channel",
    "music archive",
    "music hub",
    "tracks archive",
    "audio archive",
    "archive channel",
    "tg channel",
    "music repost",
    "best tracks",
    "top tracks",
    "daily tracks",
    "free tracks",
    "sound archive",
];

const PLACEHOLDER_ARTISTS: [&str; 14] = [
    "",
    "soundcloud",
    "soundcloud artist",
    "youtube",
    "youtube music",
    "local",
    "unknown",
    "unknown artist",
    "various artists",
    "неизвестный исполнитель",
    "неизвестный артист",
    "артист неизвестен",
    "без исполнителя",
    "локальный файл",
];

static LIVE_VERSION_RE: Lazy<Vec<Regex>> = Lazy::new(|| {
    [
        r"(?i)(?:\(|\[|\s-\s|\|\s*)\s*(?:live|лайв|концерт)(?:\s+(?:at|in|on|from|session|version|\d{4})\b[^)\]|]*)?\s*(?:\)|\]|$)",
        r"(?i)\blive\s+(?:version|session|at|in|from)\b",
    ]
    .iter()
    .filter_map(|p| Regex::new(p).ok())
    .collect()
});

static COMPOUND_SEP_RE: Lazy<Vec<Regex>> = Lazy::new(|| {
    [
        r"(?i)\s+(?:feat\.?|featuring|with|vs\.?)\s+",
        r"(?i)\s+[xXхХ×]\s+",
        r"(?i),\s+",
    ]
    .iter()
    .filter_map(|p| Regex::new(p).ok())
    .collect()
});

static FT_SEP_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)(\S+)\s+ft\.?\s+").expect("valid ft regex"));

static TITLE_FEATURES_RE: Lazy<Vec<Regex>> = Lazy::new(|| {
    [
        r"(?i)\(\s*(?:feat|ft|featuring)\.?\s+([^)]+)\)",
        r"(?i)\[\s*(?:feat|ft|featuring)\.?\s+([^\]]+)\]",
        r"(?i)(?:^|[\s(\[])(?:feat|ft|featuring)\.?\s+([^|\-–—(\[\])]+)",
    ]
    .iter()
    .filter_map(|p| Regex::new(p).ok())
    .collect()
});

static CLEAN_JUNK_RE: Lazy<Vec<Regex>> = Lazy::new(|| {
    [
        r"(?i)https?://[^\s)\]]+",
        r"(?i)(?:tg|telegram)\s*:\s*@?[^\s)\]]+",
        r"(?i)(?:t\.me|vk\.com|soundcloud\.com|youtu\.be|youtube\.com)/[^\s)\]]+",
        r"@[A-Za-z0-9_.\-]{2,}",
        r"(?i)\(\s*(?:www\.|[a-z0-9-]+\.(?:ru|com|net|org|me|su|io|cc|gg|tv))\b[^)]*\)",
        r"(?i)\[\s*(?:www\.|[a-z0-9-]+\.(?:ru|com|net|org|me|su|io|cc|gg|tv))\b[^\]]*\]",
        r"(?i)\b(?:www\.[a-z0-9.-]+|[a-z0-9-]+\.(?:ru|com|net|org|me|su|io|cc|gg|tv)(?:/\S*)?)",
        r"(?i)\(\s*(?:feat|ft|featuring|prod|with)\b[^)]*\)",
        r"(?i)\[\s*(?:feat|ft|featuring|prod|with)\b[^\]]*\]",
        r"(?i)\(\s*(?:unreleased|snippet|сниппет|slowed(?:\s*[+&/]\s*reverb)?|reverb|sped\s*up|sped-up|speed\s*up|nightcore|bass\s*boosted|reupload|перезалив\w*|слив\w*|full(?:\s+(?:version|ver|track|audio|трек|версия))?|official(?:\s+(?:audio|video|music\s*video|lyric\s*video|visualizer))?|lyrics?|lyric\s*video|audio|video|explicit|clean|remaster(?:ed)?(?:\s+\d{4})?|live(?:\s+at|\s+session)?|acoustic|акустика|hd|4k)\b[^)]*\)",
        r"(?i)\[\s*(?:unreleased|snippet|сниппет|slowed(?:\s*[+&/]\s*reverb)?|reverb|sped\s*up|sped-up|speed\s*up|nightcore|bass\s*boosted|reupload|перезалив\w*|слив\w*|full(?:\s+(?:version|ver|track|audio|трек|версия))?|official(?:\s+(?:audio|video|music\s*video|lyric\s*video|visualizer))?|lyrics?|lyric\s*video|audio|video|explicit|clean|remaster(?:ed)?(?:\s+\d{4})?|live(?:\s+at|\s+session)?|acoustic|акустика|hd|4k)\b[^\]]*\]",
        r"(?i)(?:^|[\s\-–—|])(?:reupload|перезалив\w*|слив\w*|unreleased|сниппет|snippet)(?:$|[\s\-–—|])",
        r"(?i)\b(?:slowed(?:\s*[+&/]\s*reverb)?|reverb|sped\s*up|speed\s*up|nightcore)\b",
        r"(?i)\b(?:official\s+(?:audio|video|music\s*video|lyric\s*video)|lyrics?|lyric\s*video)\b",
        r"(?i)\bprod\.?(?:\s+by)?\s+[^|\-–—(\[]+",
        r"(?i)\b(?:feat|ft|featuring)\.?\s+[^|\-–—(\[]+",
        r"(?i)\bfull\s+(?:version|ver|track|audio|версия|трек)\b",
        r"(?i)\s*[-|–—]\s*full\s*$",
        r"(?i)\s*-\s*(?:remaster(?:ed)?|explicit|single version|radio edit|topic).*$",
        r"\s*VEVO$",
        r"\(\s*\)",
        r"\[\s*\]",
    ]
    .iter()
    .filter_map(|p| Regex::new(p).ok())
    .collect()
});

static WS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").expect("valid ws regex"));

pub fn resolve(
    raw_title: &str,
    raw_uploader: &str,
    publisher_artist: Option<&str>,
) -> ResolvedTrackMetadata {
    let version_tag = extract_version_tag(raw_title);
    let mut collected_features = extract_features_from_title(raw_title);

    // 1. Official metadata priority (e.g. SoundCloud publisher_metadata.artist)
    if let Some(pub_art) = publisher_artist.map(str::trim) {
        if is_valid_official_artist(pub_art) {
            let cleaned_pub = clean_junk(pub_art);
            let parts = split_compound_artists(&cleaned_pub);
            let primary = parts.first().cloned().unwrap_or(cleaned_pub);
            if parts.len() > 1 {
                collected_features.extend(parts.into_iter().skip(1));
            }

            let mut title_candidate = raw_title;
            if let Some((left, right)) = split_title_with_spaces(raw_title) {
                let left_key = artist_key(&clean_junk(left));
                let pub_key = artist_key(&primary);
                if !left_key.is_empty()
                    && (left_key == pub_key
                        || pub_key.contains(&left_key)
                        || left_key.contains(&pub_key))
                {
                    title_candidate = right;
                }
            }

            let mut cleaned_title = clean_junk(title_candidate);
            if cleaned_title.is_empty() {
                cleaned_title = clean_junk(raw_title);
            }
            if cleaned_title.is_empty() {
                cleaned_title = raw_title.trim().to_string();
            }

            let a_key = artist_key(&primary);
            let (feat_names, feat_keys) = deduplicate_features(collected_features, &a_key);
            let d_key = dedup_key(&a_key, &cleaned_title);
            return ResolvedTrackMetadata {
                canonical_artist: primary,
                clean_title: cleaned_title,
                artist_key: a_key,
                featured_artists: feat_names,
                featured_artist_keys: feat_keys,
                version_tag,
                dedup_key: d_key,
            };
        }
    }

    // 2. Smart split using spaced separators
    let mut raw_artist_candidate = raw_uploader;
    let mut raw_title_candidate = raw_title;

    if let Some((left, right)) = split_title_with_spaces(raw_title) {
        let cleaned_right = clean_junk(right);
        let cleaned_left = clean_junk(left);
        let right_is_junk = cleaned_right.is_empty() || is_pure_version_or_junk_suffix(right);
        if right_is_junk {
            raw_title_candidate = left;
            raw_artist_candidate = raw_uploader;
        } else if !cleaned_left.is_empty() && !cleaned_right.is_empty() {
            raw_artist_candidate = left;
            raw_title_candidate = right;
        }
    }

    let cleaned_artist_block = clean_junk(raw_artist_candidate);
    let artist_parts = split_compound_artists(&cleaned_artist_block);
    let mut primary = artist_parts.first().cloned().unwrap_or(cleaned_artist_block);
    if artist_parts.len() > 1 {
        collected_features.extend(artist_parts.into_iter().skip(1));
    }

    if primary.is_empty() {
        let fallback = clean_junk(raw_uploader);
        primary = if fallback.is_empty() {
            raw_uploader.trim().to_string()
        } else {
            fallback
        };
    }
    if primary.is_empty() {
        primary = "Неизвестный артист".to_string();
    }

    let mut cleaned_title = clean_junk(raw_title_candidate);
    if cleaned_title.is_empty() {
        cleaned_title = clean_junk(raw_title);
    }
    if cleaned_title.is_empty() {
        cleaned_title = raw_title.trim().to_string();
    }

    let a_key = artist_key(&primary);
    let (feat_names, feat_keys) = deduplicate_features(collected_features, &a_key);
    let d_key = dedup_key(&a_key, &cleaned_title);

    ResolvedTrackMetadata {
        canonical_artist: primary,
        clean_title: cleaned_title,
        artist_key: a_key,
        featured_artists: feat_names,
        featured_artist_keys: feat_keys,
        version_tag,
        dedup_key: d_key,
    }
}

pub fn resolve_track(track: &Track) -> ResolvedTrackMetadata {
    resolve(&track.title, &track.artist, None)
}

pub fn resolve_remote(rt: &RemoteTrack) -> ResolvedTrackMetadata {
    resolve(&rt.title, &rt.artist, rt.publisher_artist.as_deref())
}

pub fn artist_key(name: &str) -> String {
    let lower = name
        .replace('ё', "е")
        .replace('Ё', "е")
        .trim()
        .to_lowercase();

    let mut out = String::with_capacity(lower.len());
    let mut last_was_space = true;
    for ch in lower.chars() {
        let folded = strip_basic_diacritic(ch);
        let code = folded as u32;
        let is_latin = (0x0061..=0x007A).contains(&code);
        let is_digit = (0x0030..=0x0039).contains(&code);
        let is_cyrillic = (0x0400..=0x04FF).contains(&code);
        let is_space = matches!(folded, ' ' | '\t' | '\n' | '\u{00A0}');
        if is_latin || is_digit || is_cyrillic {
            out.push(folded);
            last_was_space = false;
        } else if is_space && !last_was_space {
            out.push(' ');
            last_was_space = true;
        }
    }
    out.trim().to_string()
}

fn strip_basic_diacritic(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => 'e',
        'ì' | 'í' | 'î' | 'ï' | 'ī' => 'i',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => 'o',
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' => 'u',
        'ý' | 'ÿ' => 'y',
        'ž' | 'ź' | 'ż' => 'z',
        'š' | 'ś' | 'ş' => 's',
        'ł' => 'l',
        'й' => 'й',
        _ => c,
    }
}

pub fn normalized_title_key(title: &str) -> String {
    artist_key(&clean_junk(title))
}

pub fn dedup_key(a_key: &str, clean_title: &str) -> String {
    let t_key = artist_key(clean_title);
    let t_final = if t_key.is_empty() {
        clean_title.trim().to_lowercase()
    } else {
        t_key
    };
    format!("{a_key}|{t_final}")
}

pub fn is_placeholder_artist(s: &str) -> bool {
    let lower = s.trim().to_lowercase();
    PLACEHOLDER_ARTISTS.contains(&lower.as_str())
}

pub fn is_reuploader_name(uploader: &str, is_verified: bool) -> bool {
    let lower = uploader.trim().to_lowercase();
    if lower.is_empty() || PLACEHOLDER_ARTISTS.contains(&lower.as_str()) {
        return true;
    }
    if is_verified {
        return false;
    }
    for sub in REUPLOADER_SUBSTRINGS {
        if lower.contains(sub) {
            return true;
        }
    }
    if lower.contains("reupload channel") || lower.contains("youtube channel") {
        return true;
    }
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    if tokens.contains(&"tg") || tokens.contains(&"fan") {
        return true;
    }
    lower.starts_with("tg_")
        || lower.ends_with("_tg")
        || lower.ends_with("_fan")
        || lower.starts_with("fan_")
}

fn is_valid_official_artist(raw: &str) -> bool {
    let lower = raw.trim().to_lowercase();
    if lower.is_empty() || PLACEHOLDER_ARTISTS.contains(&lower.as_str()) {
        return false;
    }
    if lower.contains("http://")
        || lower.contains("https://")
        || lower.contains("www.")
        || lower.contains("t.me/")
        || lower.starts_with('@')
        || lower.contains("tg:")
    {
        return false;
    }
    if is_reuploader_name(raw, false) {
        return false;
    }
    !artist_key(&clean_junk(raw)).is_empty()
}

pub fn extract_version_tag(raw: &str) -> Option<String> {
    let lower = raw.to_lowercase();
    if ["snippet", "сниппет", "snipped"]
        .iter()
        .any(|k| lower.contains(k))
    {
        return Some("snippet".into());
    }
    if ["slowed", "slowed + reverb", "slowed & reverb", "slow + reverb"]
        .iter()
        .any(|k| lower.contains(k))
    {
        return Some("slowed".into());
    }
    if ["sped up", "sped-up", "speed up", "nightcore"]
        .iter()
        .any(|k| lower.contains(k))
    {
        return Some("sped_up".into());
    }
    if LIVE_VERSION_RE.iter().any(|re| re.is_match(&lower)) {
        return Some("live".into());
    }
    if ["remix", "ремикс", "bootleg"]
        .iter()
        .any(|k| lower.contains(k))
    {
        return Some("remix".into());
    }
    if ["acoustic", "акустика", "unplugged"]
        .iter()
        .any(|k| lower.contains(k))
    {
        return Some("acoustic".into());
    }
    None
}

pub fn split_compound_artists(raw: &str) -> Vec<String> {
    let mut working = raw.replace('\u{00A0}', " ");
    for band in PRESERVED_AMPERSAND_BANDS {
        let lower_w = working.to_lowercase();
        if let Some(pos) = lower_w.find(band) {
            if working.is_char_boundary(pos) && working.is_char_boundary(pos + band.len()) {
                let slice = working[pos..pos + band.len()].to_string();
                let protected = slice
                    .replace(" & ", "\x07AMP\x07")
                    .replace(", ", "\x07COMMA\x07");
                working.replace_range(pos..pos + band.len(), &protected);
            }
        }
    }

    // Split " ft " / " ft. " only when not preceded by digits ("6 ft Under")
    working = FT_SEP_RE
        .replace_all(&working, |caps: &regex::Captures| {
            let prev = &caps[1];
            if prev.chars().all(|c| c.is_ascii_digit()) {
                caps[0].to_string()
            } else {
                format!("{prev}|||")
            }
        })
        .to_string();

    for re in COMPOUND_SEP_RE.iter() {
        working = re.replace_all(&working, "|||").to_string();
    }
    for plain in [" & ", "; ", " / "] {
        working = working.replace(plain, "|||");
    }

    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for part in working.split("|||") {
        let restored = part
            .replace("\x07AMP\x07", " & ")
            .replace("\x07COMMA\x07", ", ");
        let trimmed = clean_junk(&restored);
        let key = artist_key(&trimmed);
        if key.is_empty()
            || PLACEHOLDER_ARTISTS.contains(&trimmed.to_lowercase().as_str())
            || !seen.insert(key)
        {
            continue;
        }
        result.push(trimmed);
    }
    result
}

fn extract_features_from_title(raw_title: &str) -> Vec<String> {
    let mut found = Vec::new();
    for re in TITLE_FEATURES_RE.iter() {
        for caps in re.captures_iter(raw_title) {
            if let Some(m) = caps.get(1) {
                found.extend(split_compound_artists(m.as_str()));
            }
        }
    }
    found
}

fn deduplicate_features(names: Vec<String>, excluding_key: &str) -> (Vec<String>, Vec<String>) {
    let mut out_names = Vec::new();
    let mut out_keys = Vec::new();
    let mut seen = HashSet::new();
    if !excluding_key.is_empty() {
        seen.insert(excluding_key.to_string());
    }
    for n in names {
        let trimmed = n.trim();
        let k = artist_key(trimmed);
        if k.is_empty() || !seen.insert(k.clone()) {
            continue;
        }
        out_names.push(trimmed.to_string());
        out_keys.push(k);
    }
    (out_names, out_keys)
}

fn split_title_with_spaces(text: &str) -> Option<(&str, &str)> {
    for sep in SEPARATORS {
        if let Some(pos) = text.find(sep) {
            let left = text[..pos].trim();
            let right = text[pos + sep.len()..].trim();
            if !left.is_empty() && !right.is_empty() {
                return Some((left, right));
            }
        }
    }
    None
}

fn is_pure_version_or_junk_suffix(raw: &str) -> bool {
    let lower = raw.trim().to_lowercase();
    const MARKERS: [&str; 21] = [
        "slowed",
        "reverb",
        "sped up",
        "speed up",
        "nightcore",
        "reupload",
        "перезалив",
        "слив",
        "snippet",
        "сниппет",
        "remaster",
        "remastered",
        "remix",
        "ремикс",
        "live",
        "acoustic",
        "instrumental",
        "radio edit",
        "single version",
        "explicit",
        "clean",
    ];
    MARKERS
        .iter()
        .any(|m| lower == *m || lower.starts_with(&format!("{m} ")))
}

pub fn clean_junk(raw: &str) -> String {
    let mut result = raw.replace('\u{00A0}', " ");
    for re in CLEAN_JUNK_RE.iter() {
        result = re.replace_all(&result, " ").to_string();
    }
    result = WS_RE.replace_all(&result, " ").to_string();
    result
        .trim()
        .trim_matches(|c: char| matches!(c, '-' | '–' | '—' | '|' | '•' | '·') || c.is_whitespace())
        .to_string()
}

pub fn deduplicate_tracks_for_queue(tracks: Vec<Track>) -> Vec<Track> {
    let mut best_by_key: HashMap<String, (Track, i32)> = HashMap::new();
    let mut ordered: Vec<Option<String>> = Vec::with_capacity(tracks.len());
    let mut unkeyed: Vec<Track> = Vec::new();

    for track in tracks {
        let key = track.dedup_key();
        if key.is_empty() || key == "|" || key.ends_with('|') {
            ordered.push(None);
            unkeyed.push(track);
            continue;
        }
        let mut score = 0;
        if track.is_available_offline() {
            score += 100;
        }
        if track.version_tag.is_none() {
            score += 50;
        } else if matches!(track.version_tag.as_deref(), Some("remix" | "acoustic")) {
            score += 20;
        }
        if !is_reuploader_name(&track.artist, false)
            && artist_key(&track.artist) == track.effective_artist_key()
        {
            score += 25;
        }
        if track.relative_artwork_path.is_some() {
            score += 5;
        }

        if let Some(existing) = best_by_key.get_mut(&key) {
            if score > existing.1 {
                *existing = (track, score);
            }
        } else {
            ordered.push(Some(key.clone()));
            best_by_key.insert(key, (track, score));
        }
    }

    let mut unkeyed_iter = unkeyed.into_iter();
    ordered
        .into_iter()
        .filter_map(|opt| match opt {
            Some(k) => best_by_key.remove(&k).map(|(t, _)| t),
            None => unkeyed_iter.next(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_ampersand_bands() {
        let parts = split_compound_artists("Above & Beyond feat. Zoe Johnston");
        assert_eq!(parts[0], "Above & Beyond");
        assert_eq!(parts[1], "Zoe Johnston");
    }

    #[test]
    fn splits_and_cleans_junk() {
        let meta = resolve("Miyagi & Andy Panda - Kosandra (Official Audio) [t.me/leak]", "Random Archv", None);
        assert_eq!(meta.canonical_artist, "Miyagi");
        assert_eq!(meta.clean_title, "Kosandra");
        assert!(meta.featured_artist_keys.contains(&"andy panda".to_string()));
    }

    #[test]
    fn extracts_version_tags() {
        assert_eq!(extract_version_tag("Track (Slowed + Reverb)").as_deref(), Some("slowed"));
        assert_eq!(extract_version_tag("Track - Сниппет").as_deref(), Some("snippet"));
        assert_eq!(extract_version_tag("Track (Nightcore)").as_deref(), Some("sped_up"));
    }
}
