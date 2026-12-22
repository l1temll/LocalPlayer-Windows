use crate::theme_ui::{
    accent, accent_button, apply_egui_theme, card_frame, danger_red, draw_ambient_backdrop,
    draw_icon_downloads, draw_icon_home, draw_icon_library, draw_icon_search, draw_icon_settings,
    draw_icon_sliders, draw_icon_wave, draw_logo_wave, draw_mini_eq_bars, draw_pause_bars,
    draw_play_triangle, draw_skip_icon, font_bold, font_medium, font_semibold, glass_button,
    install_windows_fonts, modal_frame, offline_green, pill_primary_white, surface_fill,
    surface_hover, surface_stroke, text_primary, text_secondary,
};
use crate::views_home_lib::{render_home, render_library};
use crate::views_now_playing::{render_eq_modal, render_now_playing};
use crate::views_search_dl::{render_downloads, render_search};
use crate::views_settings::{render_customization_modal, render_settings};
use egui::{Color32, ColorImage, Rect, RichText, TextureHandle, TextureOptions, Ui};
use lplay_audio::{normalization_gain_db, AudioEngine, PlayerEvent};
use lplay_core::{
    extract_dominant_colors, format_seconds, recommendation, AppTabId, AudioQualitySettings,
    DownloadState, EqualizerConfig, MiniPlayerStyle, PersistedQueueState, Playlist, QueueItem,
    RemoteExtractorConfig, RemoteTrack, RepeatMode, ShuffleMode, SmartPlaylistKind, ThemeConfig,
    Track, TrackFeedbackStatus, TrackLyrics, WaveMode,
};
use lplay_providers::{
    import_paths, match_track, DownloadService, LyricsService, SoundCloudProvider,
    SpotifyImportService, SpotifyMatchSource, YouTubeMusicProvider,
};
use lplay_storage::{
    load_secret, AppSettings, DatabaseManager, StorageManager, SECRET_SPOTIFY_CLIENT_ID,
    SECRET_SPOTIFY_CLIENT_SECRET, SECRET_SPOTIFY_SP_DC, SECRET_YOUTUBE_COOKIE,
    SECRET_YOUTUBE_PO_TOKEN,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchScope {
    Library,
    SoundCloud,
    YouTube,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryRoute {
    Root,
    Playlists,
    Artists,
    Albums,
    AllTracks,
    Downloaded,
    Favorites,
    SmartPlaylist(SmartPlaylistKind),
    Playlist(String),
    Artist {
        artist_key: String,
        display_name: String,
    },
}

pub enum BgMsg {
    LibraryChanged,
    SearchDone {
        results: Vec<RemoteTrack>,
        error: Option<String>,
    },
    LyricsDone {
        track_id: String,
        lyrics: Option<TrackLyrics>,
    },
    StreamReady {
        _track_id: String,
        temp_path: PathBuf,
        generation: u64,
    },
    ImportStatus {
        text: String,
        done: bool,
    },
    Toast(String),
    Connectivity(bool),
}

pub struct LplayApp {
    pub rt: Handle,
    pub storage: StorageManager,
    pub db: DatabaseManager,
    pub engine: AudioEngine,
    pub downloads: DownloadService,
    pub sc: SoundCloudProvider,
    pub yt: YouTubeMusicProvider,
    pub lyrics_svc: LyricsService,

    pub theme: ThemeConfig,
    pub eq: EqualizerConfig,
    pub quality: AudioQualitySettings,
    pub extractor_config: RemoteExtractorConfig,
    pub settings: AppSettings,

    // Cached library state
    pub tracks: Vec<Track>,
    pub playlists: Vec<Playlist>,
    pub feedback: HashMap<String, TrackFeedbackStatus>,
    pub recent_tracks: Vec<Track>,
    pub top_month_ids: Vec<String>,
    pub followed_artist_keys: HashSet<String>,
    pub cached_music_bytes: u64,
    pub cached_artwork_bytes: u64,

    // Playback queue
    pub queue: Vec<QueueItem>,
    pub current_index: usize,
    pub repeat_mode: RepeatMode,
    pub shuffle_mode: ShuffleMode,
    pub active_generation: u64,
    pub is_online: bool,

    // UI navigation & modals
    pub active_tab: AppTabId,
    pub library_route: LibraryRoute,
    pub show_now_playing: bool,
    pub np_show_lyrics: bool,
    pub np_show_queue: bool,
    pub show_eq_modal: bool,
    pub show_customization: bool,
    pub show_import_modal: bool,
    pub show_new_playlist_modal: bool,
    pub new_playlist_title: String,

    // Search
    pub search_query: String,
    pub search_scope: SearchScope,
    pub search_busy: bool,
    pub search_error: Option<String>,
    pub remote_search_results: Vec<RemoteTrack>,

    // Import playlist modal
    pub import_url: String,
    pub import_source: SpotifyMatchSource,
    pub import_auto_download: bool,
    pub import_busy: bool,
    pub import_status: String,

    // Lyrics cache
    pub lyrics_cache: HashMap<String, TrackLyrics>,
    pub lyrics_loading: bool,

    // Artwork textures & dominant colors
    pub artwork_textures: HashMap<String, TextureHandle>,
    pub artwork_colors: HashMap<String, [[u8; 3]; 3]>,
    artwork_attempted: HashSet<String>,

    // Secret inputs (Settings)
    pub input_yt_cookie: String,
    pub input_yt_po_token: String,
    pub input_sp_client_id: String,
    pub input_sp_client_secret: String,
    pub input_sp_sp_dc: String,

    // Toast & timers
    toast_msg: Option<(String, Instant)>,
    bg_tx: Sender<BgMsg>,
    bg_rx: Receiver<BgMsg>,
    last_connectivity_check: Instant,
    last_active_dl_count: usize,
    track_started_at: Option<(String, Instant, f64)>,
}

impl LplayApp {
    pub fn new(cc: &eframe::CreationContext<'_>, rt: Handle) -> Self {
        let storage = StorageManager::open_default().expect("init storage");
        storage.cleanup_temp();
        let db = DatabaseManager::open(&storage.db_path).expect("init sqlite");

        let mut theme = storage.load_theme();
        // Auto-migrate legacy dark-purple default to the new Dotify-inspired midnight navy theme
        if theme.background_hex == "#05050A" && theme.accent_hex == "#8B5CF6" {
            theme = lplay_core::ThemePreset::LiquidGlass.config();
            let _ = storage.save_theme(&theme);
        }
        let eq = storage.load_eq();
        let quality = storage.load_quality();
        let extractor_config = storage.load_extractor_config();
        let settings = storage.load_app_settings();

        install_windows_fonts(&cc.egui_ctx, theme.font_design);
        apply_egui_theme(&cc.egui_ctx, &theme);

        // Windows 11 native Mica backdrop where supported
        #[cfg(windows)]
        {
            let _ = window_vibrancy::apply_mica(cc, Some(!theme.is_light_background()));
        }

        let input_yt_cookie = load_secret(SECRET_YOUTUBE_COOKIE).unwrap_or_default();
        let input_yt_po_token = load_secret(SECRET_YOUTUBE_PO_TOKEN).unwrap_or_default();
        let input_sp_client_id = load_secret(SECRET_SPOTIFY_CLIENT_ID).unwrap_or_default();
        let input_sp_client_secret = load_secret(SECRET_SPOTIFY_CLIENT_SECRET).unwrap_or_default();
        let input_sp_sp_dc = load_secret(SECRET_SPOTIFY_SP_DC).unwrap_or_default();

        let sc = SoundCloudProvider::new(extractor_config.sound_cloud_client_id.clone());
        let yt = YouTubeMusicProvider::new(
            extractor_config.clone(),
            (!input_yt_cookie.is_empty()).then_some(input_yt_cookie.clone()),
            (!input_yt_po_token.is_empty()).then_some(input_yt_po_token.clone()),
        );
        let downloads = DownloadService::new();
        let lyrics_svc = LyricsService::new();

        let engine = AudioEngine::new(eq.clone()).unwrap_or_else(|e| {
            tracing::error!("AudioEngine init failed: {e}");
            panic!("Audio init failed: {e}");
        });
        engine.beat_store.set_sensitivity(theme.pulse_sensitivity);

        let (bg_tx, bg_rx) = mpsc::channel();

        let mut app = Self {
            rt,
            storage,
            db,
            engine,
            downloads,
            sc,
            yt,
            lyrics_svc,
            theme,
            eq,
            quality,
            extractor_config,
            settings,
            tracks: Vec::new(),
            playlists: Vec::new(),
            feedback: HashMap::new(),
            recent_tracks: Vec::new(),
            top_month_ids: Vec::new(),
            followed_artist_keys: HashSet::new(),
            cached_music_bytes: 0,
            cached_artwork_bytes: 0,
            queue: Vec::new(),
            current_index: 0,
            repeat_mode: RepeatMode::Off,
            shuffle_mode: ShuffleMode::Off,
            active_generation: 0,
            is_online: true,
            active_tab: AppTabId::Listen,
            library_route: LibraryRoute::Root,
            show_now_playing: false,
            np_show_lyrics: false,
            np_show_queue: true,
            show_eq_modal: false,
            show_customization: false,
            show_import_modal: false,
            show_new_playlist_modal: false,
            new_playlist_title: String::new(),
            search_query: String::new(),
            search_scope: SearchScope::SoundCloud,
            search_busy: false,
            search_error: None,
            remote_search_results: Vec::new(),
            import_url: String::new(),
            import_source: SpotifyMatchSource::Auto,
            import_auto_download: true,
            import_busy: false,
            import_status: String::new(),
            lyrics_cache: HashMap::new(),
            lyrics_loading: false,
            artwork_textures: HashMap::new(),
            artwork_colors: HashMap::new(),
            artwork_attempted: HashSet::new(),
            input_yt_cookie,
            input_yt_po_token,
            input_sp_client_id,
            input_sp_client_secret,
            input_sp_sp_dc,
            toast_msg: None,
            bg_tx,
            bg_rx,
            last_connectivity_check: Instant::now() - Duration::from_secs(60),
            last_active_dl_count: 0,
            track_started_at: None,
        };
        app.reload_library();
        app.restore_queue();
        app.check_connectivity_async();
        app
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toast_msg = Some((msg.into(), Instant::now()));
    }

    pub fn reload_library(&mut self) {
        self.tracks = self.db.get_all_tracks().unwrap_or_default();
        self.playlists = self.db.get_playlists().unwrap_or_default();
        self.feedback = self.db.get_all_feedback().unwrap_or_default();
        let recent_ids = self.db.get_recent_track_ids(14).unwrap_or_default();
        let by_id: HashMap<&str, &Track> = self.tracks.iter().map(|t| (t.id.as_str(), t)).collect();
        self.recent_tracks = recent_ids
            .iter()
            .filter_map(|id| by_id.get(id.as_str()).map(|t| (*t).clone()))
            .collect();
        self.top_month_ids = self.db.get_top_month_track_ids(25).unwrap_or_default();
        self.followed_artist_keys = self
            .db
            .get_followed_artists()
            .unwrap_or_default()
            .into_iter()
            .map(|a| a.artist_key)
            .collect();
        self.cached_music_bytes = self.storage.total_music_bytes();
        self.cached_artwork_bytes = self.storage.total_artwork_bytes();
    }

    fn restore_queue(&mut self) {
        let q = self.storage.load_queue_state();
        self.repeat_mode = q.repeat_mode;
        self.shuffle_mode = q.effective_shuffle_mode();
        if !q.queue_ids.is_empty() {
            let by_id: HashMap<&str, &Track> =
                self.tracks.iter().map(|t| (t.id.as_str(), t)).collect();
            self.queue = q
                .queue_ids
                .iter()
                .filter_map(|id| by_id.get(id.as_str()).map(|t| QueueItem::new((*t).clone(), false)))
                .collect();
            self.current_index = q.current_index.min(self.queue.len().saturating_sub(1));
        }
    }

    pub fn persist_queue(&self) {
        let ids: Vec<String> = self.queue.iter().map(|q| q.track.id.clone()).collect();
        let state = PersistedQueueState {
            queue_ids: ids.clone(),
            original_queue_ids: ids,
            current_index: self.current_index,
            current_time: self.engine.position_sec(),
            is_shuffle: self.shuffle_mode != ShuffleMode::Off,
            shuffle_mode: Some(self.shuffle_mode),
            repeat_mode: self.repeat_mode,
        };
        let _ = self.storage.save_queue_state(&state);
    }

    pub fn save_settings(&self) {
        let _ = self.storage.save_app_settings(&self.settings);
    }

    pub fn save_quality(&self) {
        let _ = self.storage.save_quality(&self.quality);
    }

    pub fn refresh_providers(&mut self) {
        self.sc
            .set_override_client_id(self.extractor_config.sound_cloud_client_id.clone());
        self.yt.update_auth(
            (!self.input_yt_cookie.is_empty()).then_some(self.input_yt_cookie.clone()),
            (!self.input_yt_po_token.is_empty()).then_some(self.input_yt_po_token.clone()),
        );
    }

    pub fn apply_eq(&mut self) {
        self.eq.clamp();
        self.engine.set_eq(self.eq.clone());
        let _ = self.storage.save_eq(&self.eq);
    }

    pub fn apply_sound_check_for_current(&self) {
        let (ldb, peak, is_stream) = self
            .current_track()
            .map(|t| (t.loudness_db, t.peak_linear, !t.is_available_offline()))
            .unwrap_or((None, None, false));
        let g = normalization_gain_db(ldb, peak, is_stream, self.settings.sound_check_enabled);
        self.engine.set_sound_check_gain_db(g);
    }

    pub fn current_track(&self) -> Option<&Track> {
        self.queue.get(self.current_index).map(|q| &q.track)
    }

    pub fn is_playing(&self) -> bool {
        self.engine.is_playing()
    }

    pub fn pending_downloads_count(&self) -> usize {
        self.tracks
            .iter()
            .filter(|t| {
                matches!(
                    t.download_state,
                    DownloadState::Queued | DownloadState::Downloading
                )
            })
            .count()
    }

    pub fn artist_names_top(&self, limit: usize) -> Vec<(String, String, usize)> {
        let mut map: HashMap<String, (String, usize)> = HashMap::new();
        for t in &self.tracks {
            let k = t.effective_artist_key();
            if k.is_empty() {
                continue;
            }
            let e = map
                .entry(k)
                .or_insert_with(|| (t.display_artist().to_string(), 0));
            e.1 += 1;
        }
        let mut v: Vec<_> = map.into_iter().map(|(k, (n, c))| (k, n, c)).collect();
        v.sort_by(|a, b| b.2.cmp(&a.2));
        v.truncate(limit);
        v
    }

    pub fn album_groups(&self) -> Vec<(String, String, Vec<Track>)> {
        let mut map: HashMap<String, (String, String, Vec<Track>)> = HashMap::new();
        for t in &self.tracks {
            if t.album.trim().is_empty() {
                continue;
            }
            let key = format!("{}|{}", t.effective_artist_key(), t.album.to_lowercase());
            let entry = map
                .entry(key)
                .or_insert_with(|| (t.album.clone(), t.display_artist().to_string(), Vec::new()));
            entry.2.push(t.clone());
        }
        let mut v: Vec<_> = map.into_values().collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    pub fn smart_playlist_tracks(&self, kind: SmartPlaylistKind) -> Vec<Track> {
        match kind {
            SmartPlaylistKind::TopMonth => {
                let by_id: HashMap<&str, &Track> =
                    self.tracks.iter().map(|t| (t.id.as_str(), t)).collect();
                self.top_month_ids
                    .iter()
                    .filter_map(|id| by_id.get(id.as_str()).map(|t| (*t).clone()))
                    .collect()
            }
            SmartPlaylistKind::NeverPlayed => {
                let played: HashSet<String> = self
                    .db
                    .get_recent_events(5000)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|e| e.track_id)
                    .collect();
                self.tracks
                    .iter()
                    .filter(|t| !played.contains(&t.id))
                    .cloned()
                    .collect()
            }
            SmartPlaylistKind::RecentlyAdded => self.tracks.iter().take(40).cloned().collect(),
            SmartPlaylistKind::Liked => self
                .tracks
                .iter()
                .filter(|t| {
                    t.is_favorite
                        || matches!(self.feedback.get(&t.id), Some(TrackFeedbackStatus::Liked))
                })
                .cloned()
                .collect(),
            SmartPlaylistKind::SoundCloud => self
                .tracks
                .iter()
                .filter(|t| t.source_id == "soundcloud")
                .cloned()
                .collect(),
            SmartPlaylistKind::YouTubeMusic => self
                .tracks
                .iter()
                .filter(|t| t.source_id == "youtube")
                .cloned()
                .collect(),
            SmartPlaylistKind::LocalFiles => self
                .tracks
                .iter()
                .filter(|t| t.source_id == "local")
                .cloned()
                .collect(),
        }
    }

    fn flush_current_listen_event(&mut self, was_skipped: bool) {
        if let Some((tid, started, dur)) = self.track_started_at.take() {
            let listened = started.elapsed().as_secs_f64();
            if listened >= 2.0 {
                let ratio = if dur > 1.0 {
                    (listened / dur).clamp(0.0, 1.0)
                } else {
                    0.5
                };
                let _ = self
                    .db
                    .record_listening_event(&tid, listened, ratio, was_skipped && ratio < 0.75);
            }
        }
    }

    pub fn play_track_list(&mut self, tracks: Vec<Track>, start_index: usize) {
        if tracks.is_empty() {
            return;
        }
        self.flush_current_listen_event(true);
        self.queue = tracks.into_iter().map(|t| QueueItem::new(t, false)).collect();
        self.current_index = start_index.min(self.queue.len() - 1);
        self.load_current_track(true);
        self.persist_queue();
    }

    pub fn jump_to_queue_index(&mut self, idx: usize) {
        if idx >= self.queue.len() {
            return;
        }
        self.flush_current_listen_event(true);
        self.current_index = idx;
        self.load_current_track(true);
        self.persist_queue();
    }

    fn load_current_track(&mut self, auto_play: bool) {
        let Some(track) = self.current_track().cloned() else {
            return;
        };
        let cf = if self.settings.crossfade_enabled && self.repeat_mode != RepeatMode::One {
            self.settings.crossfade_seconds
        } else {
            0.0
        };
        let gain_db = normalization_gain_db(
            track.loudness_db,
            track.peak_linear,
            !track.is_available_offline(),
            self.settings.sound_check_enabled,
        );
        self.engine.set_sound_check_gain_db(gain_db);
        self.track_started_at = Some((track.id.clone(), Instant::now(), track.duration));

        if let Some(ref rel) = track.relative_audio_path {
            let full = self.storage.audio_path(rel);
            if full.exists() {
                self.active_generation = self.engine.load_file(full, 0.0, auto_play, cf);
                if self.np_show_lyrics {
                    self.ensure_lyrics_for_current();
                }
                return;
            }
        }

        // Stream fallback: download to temp file then play through unified PCM+DSP engine!
        if track.can_stream() {
            let gen = self.active_generation.wrapping_add(1);
            self.active_generation = gen;
            let sc = self.sc.clone();
            let yt = self.yt.clone();
            let dl = self.downloads.clone();
            let storage = self.storage.clone();
            let q = self.quality.effective_streaming_tier(true);
            let tx = self.bg_tx.clone();
            self.toast(format!("Загружаем поток: {}...", track.display_title()));
            self.rt.spawn(async move {
                match dl.resolve_with_fallback(&track, q, &sc, &yt).await {
                    Ok(asset) => {
                        if let lplay_core::PlaybackAssetKind::RemoteDirect { url, format, .. } = asset.kind {
                            match dl.download_to_temp(&url, &format, &storage).await {
                                Ok(path) => {
                                    let _ = tx.send(BgMsg::StreamReady {
                                        _track_id: track.id,
                                        temp_path: path,
                                        generation: gen,
                                    });
                                }
                                Err(e) => {
                                    let _ = tx.send(BgMsg::Toast(format!("Ошибка потока: {e}")));
                                }
                            }
                        } else {
                            let _ = tx.send(BgMsg::Toast("HLS поток: нажмите «Скачать» для офлайна".into()));
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(BgMsg::Toast(format!("Не удалось открыть поток: {e}")));
                    }
                }
            });
        }
    }

    pub fn next_track(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        self.flush_current_listen_event(true);
        if self.repeat_mode == RepeatMode::One {
            self.load_current_track(true);
            return;
        }
        if self.current_index + 1 < self.queue.len() {
            self.current_index += 1;
            self.load_current_track(true);
        } else if self.repeat_mode == RepeatMode::All {
            self.current_index = 0;
            self.load_current_track(true);
        } else {
            self.engine.pause();
        }
        self.persist_queue();
    }

    pub fn prev_track(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        if self.engine.position_sec() > 3.5 {
            self.engine.seek(0.0);
            return;
        }
        self.flush_current_listen_event(true);
        if self.current_index > 0 {
            self.current_index -= 1;
            self.load_current_track(true);
        } else if self.repeat_mode == RepeatMode::All {
            self.current_index = self.queue.len() - 1;
            self.load_current_track(true);
        }
        self.persist_queue();
    }

    pub fn start_wave(&mut self, mode: WaveMode) {
        let events = self.db.get_recent_events(2000).unwrap_or_default();
        let pl_ids = self.db.get_all_playlist_track_ids().unwrap_or_default();
        let input = recommendation::TasteInput {
            tracks: self.tracks.clone(),
            feedback: self.feedback.clone(),
            events,
            playlist_track_ids: pl_ids,
            followed_artist_keys: self.followed_artist_keys.clone(),
        };
        let seed = self.current_track().cloned();
        let queue = recommendation::build_wave_queue(
            &input,
            mode,
            seed.as_ref(),
            40,
            self.settings.wave_more_discovery,
        );
        if queue.is_empty() {
            self.toast("Добавьте треки в медиатеку для запуска «Моей волны»");
            return;
        }
        self.play_track_list(queue, 0);
        self.toast(format!("Запущен поток: {}", mode.title()));
    }

    pub fn shuffle_all_library(&mut self) {
        use rand::seq::SliceRandom;
        let mut list = self.tracks.clone();
        if list.is_empty() {
            return;
        }
        list.shuffle(&mut rand::thread_rng());
        self.play_track_list(list, 0);
    }

    pub fn cycle_shuffle(&mut self) {
        self.shuffle_mode = self.shuffle_mode.next(true);
        if self.shuffle_mode != ShuffleMode::Off && self.queue.len() > 2 {
            use rand::seq::SliceRandom;
            let cur = self.queue.remove(self.current_index);
            self.queue.shuffle(&mut rand::thread_rng());
            self.queue.insert(0, cur);
            self.current_index = 0;
        }
        self.persist_queue();
    }

    pub fn toggle_favorite(&mut self, track_id: &str) {
        let new_fav = self
            .tracks
            .iter()
            .find(|t| t.id == track_id)
            .map(|t| !t.is_favorite)
            .unwrap_or(true);
        let _ = self.db.set_track_favorite(track_id, new_fav);
        if let Some(t) = self.tracks.iter_mut().find(|t| t.id == track_id) {
            t.is_favorite = new_fav;
        }
        for q in &mut self.queue {
            if q.track.id == track_id {
                q.track.is_favorite = new_fav;
            }
        }
        if new_fav && self.settings.auto_download_favorites {
            self.enqueue_download(track_id);
        }
    }

    pub fn set_feedback(&mut self, track_id: &str, status: TrackFeedbackStatus) {
        let _ = self.db.set_feedback(track_id, status);
        self.feedback.insert(track_id.to_string(), status);
    }

    pub fn toggle_follow_artist(&mut self, key: &str, name: &str) {
        let now_follow = !self.followed_artist_keys.contains(key);
        let _ = self.db.set_artist_followed(key, name, now_follow);
        if now_follow {
            self.followed_artist_keys.insert(key.to_string());
        } else {
            self.followed_artist_keys.remove(key);
        }
    }

    pub fn delete_playlist(&mut self, id: &str) {
        let _ = self.db.delete_playlist(id);
        self.reload_library();
        if self.library_route == LibraryRoute::Playlist(id.to_string()) {
            self.library_route = LibraryRoute::Playlists;
        }
    }

    pub fn trigger_search(&mut self) {
        let q = self.search_query.trim().to_string();
        if q.is_empty() {
            return;
        }
        if q.starts_with("http://") || q.starts_with("https://") || q.starts_with("spotify:") {
            self.import_url = q;
            self.show_import_modal = true;
            return;
        }
        self.settings.recent_searches.retain(|x| x != &q);
        self.settings.recent_searches.insert(0, q.clone());
        self.settings.recent_searches.truncate(6);
        self.save_settings();

        if self.search_scope == SearchScope::Library {
            return;
        }
        self.search_busy = true;
        self.search_error = None;
        let tx = self.bg_tx.clone();
        let sc = self.sc.clone();
        let yt = self.yt.clone();
        let scope = self.search_scope;
        self.rt.spawn(async move {
            let res = match scope {
                SearchScope::SoundCloud => sc.search_page(&q, None, 30).await,
                SearchScope::YouTube => yt.search_page(&q).await,
                SearchScope::Library => unreachable!(),
            };
            match res {
                Ok(p) => {
                    let _ = tx.send(BgMsg::SearchDone {
                        results: p.tracks,
                        error: None,
                    });
                }
                Err(e) => {
                    let _ = tx.send(BgMsg::SearchDone {
                        results: Vec::new(),
                        error: Some(e.to_string()),
                    });
                }
            }
        });
    }

    pub fn add_and_download_remote(&mut self, rt: RemoteTrack, play_now: bool) {
        let track = rt.to_track(false);
        let id = self.db.upsert_track(&track).unwrap_or_else(|_| track.id.clone());
        self.reload_library();
        self.enqueue_download(&id);
        if play_now {
            if let Some(saved) = self.tracks.iter().find(|t| t.id == id).cloned() {
                self.play_track_list(vec![saved], 0);
            }
        } else {
            self.toast("Трек добавлен в очередь загрузки");
        }
    }

    pub fn enqueue_download(&mut self, track_id: &str) {
        let Some(track) = self.tracks.iter().find(|t| t.id == track_id).cloned() else {
            return;
        };
        if track.is_available_offline() || !track.can_stream() {
            return;
        }
        let _ = self
            .db
            .update_track_download_state(track_id, DownloadState::Queued, None, None, None, None);
        self.reload_library();

        let dl = self.downloads.clone();
        let sc = self.sc.clone();
        let yt = self.yt.clone();
        let db = self.db.clone();
        let st = self.storage.clone();
        let q = self.quality.download_quality;
        let tx = self.bg_tx.clone();
        self.rt.spawn(async move {
            let _ = dl.download_track(&track, q, &sc, &yt, &db, &st).await;
            let _ = tx.send(BgMsg::LibraryChanged);
        });
    }

    pub fn retry_failed_downloads(&mut self) {
        let ids: Vec<String> = self
            .tracks
            .iter()
            .filter(|t| t.download_state == DownloadState::Failed)
            .map(|t| t.id.clone())
            .collect();
        for id in ids {
            self.enqueue_download(&id);
        }
    }

    pub fn pick_and_import_files(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter(
                "Аудио",
                &["mp3", "m4a", "flac", "wav", "aac", "ogg", "opus", "aiff", "mp4"],
            )
            .pick_files()
        {
            self.import_local_paths(files);
        }
    }

    pub fn pick_and_import_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
            self.import_local_paths(vec![folder]);
        }
    }

    pub fn import_local_paths(&mut self, paths: Vec<PathBuf>) {
        let db = self.db.clone();
        let st = self.storage.clone();
        let tx = self.bg_tx.clone();
        self.toast("Импортируем аудиофайлы...");
        self.rt.spawn(async move {
            let sum = tokio::task::spawn_blocking(move || import_paths(&paths, &db, &st))
                .await
                .unwrap_or_default();
            let _ = tx.send(BgMsg::LibraryChanged);
            let _ = tx.send(BgMsg::Toast(format!(
                "Импорт: +{} нов., {} дубл., {} ош.",
                sum.imported, sum.duplicates, sum.failed
            )));
        });
    }

    pub fn start_playlist_import(&mut self) {
        let url = self.import_url.trim().to_string();
        if url.is_empty() {
            return;
        }
        self.import_busy = true;
        self.import_status = "Разбираем ссылку...".into();
        let sc = self.sc.clone();
        let yt = self.yt.clone();
        let db = self.db.clone();
        let dl = self.downloads.clone();
        let st = self.storage.clone();
        let tx = self.bg_tx.clone();
        let source = self.import_source;
        let auto_dl = self.import_auto_download;
        let q = self.quality.download_quality;
        let sp_cid = self.input_sp_client_id.clone();
        let sp_sec = self.input_sp_client_secret.clone();
        let sp_dc = self.input_sp_sp_dc.clone();

        self.rt.spawn(async move {
            let res: anyhow::Result<String> = async {
                if SpotifyImportService::can_handle(&url) {
                    let svc = SpotifyImportService::new();
                    let meta = svc
                        .fetch_playlist(
                            &url,
                            (!sp_cid.is_empty()).then_some(sp_cid.as_str()),
                            (!sp_sec.is_empty()).then_some(sp_sec.as_str()),
                            (!sp_dc.is_empty()).then_some(sp_dc.as_str()),
                        )
                        .await?;
                    let pl = db.create_playlist(&meta.title, Some(&url))?;
                    let total = meta.items.len();
                    let mut matched = 0usize;
                    for (i, item) in meta.items.iter().enumerate() {
                        let _ = tx.send(BgMsg::ImportStatus {
                            text: format!("Подбор {}/{total}: {} — {}", i + 1, item.artist, item.title),
                            done: false,
                        });
                        if let Some(rt) = match_track(item, source, &sc, &yt).await {
                            let t = rt.to_track(false);
                            let tid = db.upsert_track(&t)?;
                            db.add_track_to_playlist(&pl.id, &tid)?;
                            matched += 1;
                            if auto_dl {
                                let dl_c = dl.clone();
                                let sc_c = sc.clone();
                                let yt_c = yt.clone();
                                let db_c = db.clone();
                                let st_c = st.clone();
                                tokio::spawn(async move {
                                    let _ = dl_c.download_track(&t, q, &sc_c, &yt_c, &db_c, &st_c).await;
                                });
                            }
                        }
                    }
                    Ok(format!("Spotify «{}»: найдено {matched}/{total}", meta.title))
                } else if SoundCloudProvider::can_handle(&url) {
                    let rp = sc.resolve_playlist(&url).await?;
                    let pl = db.create_playlist(&rp.title, Some(&rp.source_url))?;
                    for rt in &rp.tracks {
                        let t = rt.to_track(false);
                        let tid = db.upsert_track(&t)?;
                        db.add_track_to_playlist(&pl.id, &tid)?;
                        if auto_dl {
                            let dl_c = dl.clone();
                            let sc_c = sc.clone();
                            let yt_c = yt.clone();
                            let db_c = db.clone();
                            let st_c = st.clone();
                            tokio::spawn(async move {
                                let _ = dl_c.download_track(&t, q, &sc_c, &yt_c, &db_c, &st_c).await;
                            });
                        }
                    }
                    Ok(format!("SoundCloud «{}»: {} трек(ов)", rp.title, rp.tracks.len()))
                } else if YouTubeMusicProvider::can_handle(&url) {
                    let rp = yt.resolve_playlist(&url).await?;
                    let pl = db.create_playlist(&rp.title, Some(&rp.source_url))?;
                    for rt in &rp.tracks {
                        let t = rt.to_track(false);
                        let tid = db.upsert_track(&t)?;
                        db.add_track_to_playlist(&pl.id, &tid)?;
                    }
                    Ok(format!("YouTube «{}»: {} трек(ов)", rp.title, rp.tracks.len()))
                } else {
                    anyhow::bail!("Поддерживаются ссылки SoundCloud, YouTube Music и Spotify")
                }
            }
            .await;

            let _ = tx.send(BgMsg::LibraryChanged);
            match res {
                Ok(msg) => {
                    let _ = tx.send(BgMsg::ImportStatus { text: msg, done: true });
                }
                Err(e) => {
                    let _ = tx.send(BgMsg::ImportStatus {
                        text: format!("Ошибка: {e}"),
                        done: true,
                    });
                }
            }
        });
    }

    pub fn ensure_lyrics_for_current(&mut self) {
        let Some(track) = self.current_track().cloned() else {
            return;
        };
        if self.lyrics_cache.contains_key(&track.id) {
            return;
        }
        if let Ok(Some(cached)) = self.db.get_lyrics(&track.id) {
            self.lyrics_cache.insert(track.id.clone(), cached);
            return;
        }
        self.force_fetch_lyrics();
    }

    pub fn force_fetch_lyrics(&mut self) {
        let Some(track) = self.current_track().cloned() else {
            return;
        };
        self.lyrics_loading = true;
        let svc = self.lyrics_svc.clone();
        let db = self.db.clone();
        let tx = self.bg_tx.clone();
        self.rt.spawn(async move {
            let res = svc.fetch_for_track(&track).await.ok().flatten();
            if let Some(ref ly) = res {
                let _ = db.save_lyrics(ly);
            }
            let _ = tx.send(BgMsg::LyricsDone {
                track_id: track.id,
                lyrics: res,
            });
        });
    }

    pub fn reveal_track_in_explorer(&mut self, track: &Track) {
        if let Some(ref rel) = track.relative_audio_path {
            let path = self.storage.audio_path(rel);
            if path.exists() {
                #[cfg(windows)]
                {
                    let _ = std::process::Command::new("explorer")
                        .arg(format!("/select,{}", path.display()))
                        .spawn();
                }
                #[cfg(not(windows))]
                {
                    let _ = open::that(&path);
                }
                return;
            }
        }
        if let Some(ref url) = track.remote_url {
            if let Ok(mut cb) = arboard::Clipboard::new() {
                let _ = cb.set_text(url.clone());
                self.toast("Ссылка на трек скопирована");
            }
        }
    }

    pub fn cleanup_orphaned_storage(&mut self) {
        let keep_audio: HashSet<String> = self
            .tracks
            .iter()
            .filter_map(|t| t.relative_audio_path.clone())
            .collect();
        let keep_art: HashSet<String> = self
            .tracks
            .iter()
            .filter_map(|t| t.relative_artwork_path.clone())
            .collect();
        let removed = self.storage.cleanup_orphaned_files(&keep_audio, &keep_art);
        self.reload_library();
        self.toast(format!("Удалено лишних файлов: {removed}"));
    }

    pub fn export_backup_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("LocalPlayer-Backup.json")
            .save_file()
        {
            match self.db.export_backup_json() {
                Ok(json) => {
                    if std::fs::write(&path, json).is_ok() {
                        self.toast("Бэкап успешно сохранён");
                    }
                }
                Err(e) => self.toast(format!("Ошибка экспорта: {e}")),
            }
        }
    }

    pub fn import_backup_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("JSON", &["json"])
            .pick_file()
        {
            if let Ok(json) = std::fs::read_to_string(&path) {
                match self.db.import_backup_json(&json) {
                    Ok((tr, pl)) => {
                        self.reload_library();
                        self.toast(format!("Восстановлено: {tr} треков, {pl} плейлистов"));
                    }
                    Err(e) => self.toast(format!("Ошибка импорта: {e}")),
                }
            }
        }
    }

    fn check_connectivity_async(&mut self) {
        self.last_connectivity_check = Instant::now();
        let tx = self.bg_tx.clone();
        self.rt.spawn(async move {
            let ok = lplay_providers::check_online_connectivity().await;
            let _ = tx.send(BgMsg::Connectivity(ok));
        });
    }

    pub fn draw_track_artwork(&mut self, ui: &mut Ui, rect: Rect, track: &Track, corner_r: f32) {
        if !self.artwork_textures.contains_key(&track.id)
            && !self.artwork_attempted.contains(&track.id)
        {
            self.artwork_attempted.insert(track.id.clone());
            if let Some(ref rel) = track.relative_artwork_path {
                let p = self.storage.artwork_path(rel);
                if let Ok(img) = image::open(&p) {
                    let rgba = img.to_rgba8();
                    let small = image::imageops::resize(
                        &rgba,
                        12,
                        12,
                        image::imageops::FilterType::Triangle,
                    );
                    let rgb_px: Vec<[u8; 3]> =
                        small.pixels().map(|px| [px[0], px[1], px[2]]).collect();
                    self.artwork_colors
                        .insert(track.id.clone(), extract_dominant_colors(&rgb_px));

                    let ci = ColorImage::from_rgba_unmultiplied(
                        [rgba.width() as usize, rgba.height() as usize],
                        rgba.as_raw(),
                    );
                    let tex = ui.ctx().load_texture(
                        format!("art_{}", track.id),
                        ci,
                        TextureOptions::LINEAR,
                    );
                    self.artwork_textures.insert(track.id.clone(), tex);
                }
            }
        }

        if let Some(tex) = self.artwork_textures.get(&track.id) {
            ui.painter().image(
                tex.id(),
                rect,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            ui.painter().rect_stroke(
                rect,
                corner_r,
                surface_stroke(&self.theme),
                egui::StrokeKind::Inside,
            );
        } else {
            let acc = accent(&self.theme);
            ui.painter().rect_filled(
                rect,
                corner_r,
                Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 40),
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "♪",
                egui::FontId::proportional((rect.height() * 0.42).clamp(14.0, 48.0)),
                text_secondary(&self.theme),
            );
        }
    }

    pub fn render_track_row(&mut self, ui: &mut Ui, track: &Track, playlist_ctx: Option<&str>) {
        let theme = self.theme.clone();
        let is_cur = self.current_track().map(|c| c.id == track.id).unwrap_or(false);
        let art_sz = theme.row_density.artwork_size();
        let v_pad = theme.row_density.v_pad();

        let frame = egui::Frame::new()
            .fill(if is_cur {
                let a = accent(&theme);
                Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), 36)
            } else {
                Color32::TRANSPARENT
            })
            .corner_radius(10.0)
            .inner_margin(egui::Margin::symmetric(10, (v_pad + 1.0) as i8));

        let resp = frame
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if theme.show_row_artwork {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(art_sz, art_sz), egui::Sense::hover());
                        self.draw_track_artwork(ui, r, track, 8.0);
                        ui.add_space(10.0);
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let t_col = if is_cur {
                            accent(&theme)
                        } else {
                            text_primary(&theme)
                        };
                        ui.label(
                            RichText::new(track.display_title())
                                .font(font_semibold(14.0))
                                .color(t_col),
                        );
                        let mut sub = track.display_artist().to_string();
                        if theme.show_source_badge {
                            sub = format!("{sub}  ·  {}", track.source_badge());
                        }
                        ui.label(
                            RichText::new(sub)
                                .font(font_medium(12.0))
                                .color(if track.is_available_offline() && theme.show_offline_icon {
                                    offline_green()
                                } else {
                                    text_secondary(&theme)
                                }),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if theme.show_duration {
                            ui.label(
                                RichText::new(track.formatted_duration())
                                    .font(font_medium(12.5))
                                    .color(text_secondary(&theme)),
                            );
                        }
                        if ui
                            .button(RichText::new(if track.is_favorite { "★" } else { "☆" }).color(
                                if track.is_favorite {
                                    Color32::from_rgb(255, 206, 86)
                                } else {
                                    text_secondary(&theme)
                                },
                            ))
                            .clicked()
                        {
                            self.toggle_favorite(&track.id);
                        }
                        if let Some(pid) = playlist_ctx {
                            if ui.button("×").clicked() {
                                let _ = self.db.remove_track_from_playlist(pid, &track.id);
                                self.reload_library();
                            }
                        } else if !track.is_available_offline() && track.can_stream() {
                            if ui.button("↓").clicked() {
                                self.enqueue_download(&track.id);
                            }
                        }
                        let (pr, presp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
                        if presp.hovered() {
                            ui.painter().circle_filled(pr.center(), 14.0, surface_hover(&theme));
                        }
                        draw_play_triangle(
                            ui.painter(),
                            pr.center(),
                            9.0,
                            if is_cur { accent(&theme) } else { text_primary(&theme) },
                        );
                        if presp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.play_track_list(vec![track.clone()], 0);
                        }
                    });
                });
            })
            .response;

        if resp.double_clicked() {
            self.play_track_list(vec![track.clone()], 0);
        }
        let _ = danger_red();
    }

    fn process_background_events(&mut self) {
        for ev in self.engine.poll_events() {
            match ev {
                PlayerEvent::TrackEnded { generation } => {
                    if generation == self.active_generation {
                        self.flush_current_listen_event(false);
                        self.next_track();
                    }
                }
                PlayerEvent::Error { message, .. } => {
                    self.toast(format!("Ошибка аудио: {message}"));
                }
                PlayerEvent::Loaded { .. } => {}
            }
        }
        while let Ok(msg) = self.bg_rx.try_recv() {
            match msg {
                BgMsg::LibraryChanged => self.reload_library(),
                BgMsg::SearchDone { results, error } => {
                    self.search_busy = false;
                    self.remote_search_results = results;
                    self.search_error = error;
                }
                BgMsg::LyricsDone { track_id, lyrics } => {
                    self.lyrics_loading = false;
                    if let Some(l) = lyrics {
                        self.lyrics_cache.insert(track_id, l);
                    }
                }
                BgMsg::StreamReady {
                    temp_path,
                    generation,
                    ..
                } => {
                    if generation == self.active_generation {
                        self.active_generation =
                            self.engine.load_file(temp_path, 0.0, true, 0.0);
                    }
                }
                BgMsg::ImportStatus { text, done } => {
                    self.import_status = text;
                    if done {
                        self.import_busy = false;
                    }
                }
                BgMsg::Toast(t) => self.toast(t),
                BgMsg::Connectivity(ok) => self.is_online = ok,
            }
        }
    }

    fn render_titlebar(&mut self, ctx: &egui::Context) {
        let theme = self.theme.clone();
        egui::TopBottomPanel::top("frameless_titlebar")
            .exact_height(36.0)
            .frame(egui::Frame::new().fill(Color32::TRANSPARENT).inner_margin(egui::Margin::symmetric(12, 4)))
            .show(ctx, |ui| {
                let bar_rect = ui.max_rect();
                // Allow dragging the borderless window anywhere on the titlebar
                let drag_resp = ui.interact(
                    Rect::from_min_max(bar_rect.min, egui::pos2(bar_rect.right() - 120.0, bar_rect.bottom())),
                    egui::Id::new("titlebar_drag"),
                    egui::Sense::drag(),
                );
                if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag_resp.double_clicked() {
                    let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                }

                ui.horizontal(|ui| {
                    if !self.is_online {
                        ui.label(
                            RichText::new("● Офлайн")
                                .font(font_medium(11.5))
                                .color(Color32::from_rgb(255, 186, 84)),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        // Close
                        let (cr, cresp) = ui.allocate_exact_size(egui::vec2(32.0, 26.0), egui::Sense::click());
                        if cresp.hovered() {
                            ui.painter().rect_filled(cr, 7.0, Color32::from_rgba_unmultiplied(232, 65, 80, 210));
                        }
                        let cc = cr.center();
                        let col = if cresp.hovered() { Color32::WHITE } else { text_secondary(&theme) };
                        let st = egui::Stroke::new(1.5_f32, col);
                        ui.painter().line_segment([egui::pos2(cc.x - 4.5, cc.y - 4.5), egui::pos2(cc.x + 4.5, cc.y + 4.5)], st);
                        ui.painter().line_segment([egui::pos2(cc.x + 4.5, cc.y - 4.5), egui::pos2(cc.x - 4.5, cc.y + 4.5)], st);
                        if cresp.clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        // Maximize / restore
                        let (mr, mresp) = ui.allocate_exact_size(egui::vec2(32.0, 26.0), egui::Sense::click());
                        if mresp.hovered() {
                            ui.painter().rect_filled(mr, 7.0, surface_hover(&theme));
                        }
                        ui.painter().rect_stroke(
                            Rect::from_center_size(mr.center(), egui::vec2(9.0, 9.0)),
                            2.0,
                            egui::Stroke::new(1.4_f32, text_secondary(&theme)),
                            egui::StrokeKind::Inside,
                        );
                        if mresp.clicked() {
                            let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                        }
                        // Minimize
                        let (nr, nresp) = ui.allocate_exact_size(egui::vec2(32.0, 26.0), egui::Sense::click());
                        if nresp.hovered() {
                            ui.painter().rect_filled(nr, 7.0, surface_hover(&theme));
                        }
                        ui.painter().line_segment(
                            [egui::pos2(nr.center().x - 4.5, nr.center().y), egui::pos2(nr.center().x + 4.5, nr.center().y)],
                            egui::Stroke::new(1.5_f32, text_secondary(&theme)),
                        );
                        if nresp.clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                    });
                });
            });
    }

    fn render_mini_player(&mut self, ctx: &egui::Context) {
        let Some(track) = self.current_track().cloned() else {
            return;
        };
        let theme = self.theme.clone();
        let time = ctx.input(|i| i.time);
        let playing = self.is_playing();
        let pos = self.engine.position_sec();
        let dur = self.engine.duration_sec().max(track.duration);

        let margin = match theme.mini_player_style {
            MiniPlayerStyle::AppleFloating => 10.0,
            MiniPlayerStyle::DockedFullWidth => 0.0,
            MiniPlayerStyle::CompactPill => 16.0,
        };
        let radius = match theme.mini_player_style {
            MiniPlayerStyle::AppleFloating => 16,
            MiniPlayerStyle::DockedFullWidth => 0,
            MiniPlayerStyle::CompactPill => 28,
        };

        egui::TopBottomPanel::bottom("mini_player")
            .frame(egui::Frame::new().inner_margin(egui::Margin::same(margin as i8)))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(surface_fill(&theme))
                    .stroke(surface_stroke(&theme))
                    .corner_radius(egui::CornerRadius::same(radius))
                    .inner_margin(egui::Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        if theme.mini_player_progress && dur > 0.5 {
                            let frac = (pos / dur).clamp(0.0, 1.0) as f32;
                            ui.add(egui::ProgressBar::new(frac).desired_height(3.0).fill(accent(&theme)));
                            ui.add_space(4.0);
                        }
                        ui.horizontal(|ui| {
                            let (r, art_resp) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::click());
                            self.draw_track_artwork(ui, r, &track, 8.0);
                            if art_resp.clicked() {
                                self.show_now_playing = true;
                            }
                            ui.add_space(8.0);
                            let info_resp = ui
                                .vertical(|ui| {
                                    ui.label(
                                        RichText::new(track.display_title())
                                            .strong()
                                            .color(text_primary(&theme)),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  ·  {} / {}",
                                            track.display_artist(),
                                            format_seconds(pos),
                                            format_seconds(dur)
                                        ))
                                        .small()
                                        .color(text_secondary(&theme)),
                                    );
                                })
                                .response;
                            if info_resp.interact(egui::Sense::click()).clicked() {
                                self.show_now_playing = true;
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if glass_button(ui, &theme, "Открыть").clicked() {
                                    self.show_now_playing = true;
                                }
                                if theme.mini_player_next_btn {
                                    let (nr, nresp) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::click());
                                    if nresp.hovered() {
                                        ui.painter().circle_filled(nr.center(), 16.0, surface_hover(&theme));
                                    }
                                    draw_skip_icon(ui.painter(), nr.center(), 11.0, text_primary(&theme), true);
                                    if nresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                        self.next_track();
                                    }
                                }
                                let (pr, presp) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::click());
                                ui.painter().circle_filled(
                                    pr.center(),
                                    19.0,
                                    if presp.hovered() { Color32::from_rgb(232, 238, 252) } else { Color32::WHITE },
                                );
                                if playing {
                                    draw_pause_bars(ui.painter(), pr.center(), 12.0, Color32::from_rgb(11, 18, 33));
                                } else {
                                    draw_play_triangle(ui.painter(), pr.center(), 12.0, Color32::from_rgb(11, 18, 33));
                                }
                                if presp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    self.engine.toggle_play_pause();
                                }
                                let (br, bresp) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::click());
                                if bresp.hovered() {
                                    ui.painter().circle_filled(br.center(), 16.0, surface_hover(&theme));
                                }
                                draw_skip_icon(ui.painter(), br.center(), 11.0, text_primary(&theme), false);
                                if bresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    self.prev_track();
                                }
                                draw_mini_eq_bars(ui, accent(&theme), playing, time);
                                let mut v = self.engine.get_volume();
                                if ui
                                    .add_sized([82.0, 14.0], egui::Slider::new(&mut v, 0.0..=1.0).show_value(false))
                                    .changed()
                                {
                                    self.engine.set_volume(v);
                                }
                            });
                        });
                    });
            });
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        render_eq_modal(ctx, self);
        render_customization_modal(ctx, self);

        if self.show_import_modal {
            let theme = self.theme.clone();
            let mut open = self.show_import_modal;
            egui::Window::new("import_modal")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(modal_frame(&theme))
                .fixed_size(egui::vec2(520.0, 0.0))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Импорт плейлиста или трека")
                                .font(font_bold(20.0))
                                .color(text_primary(&theme)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if glass_button(ui, &theme, "✕").clicked() {
                                open = false;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Вставьте ссылку SoundCloud, YouTube Music или публичного Spotify")
                            .font(font_medium(13.0))
                            .color(text_secondary(&theme)),
                    );
                    ui.add_space(12.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.import_url)
                            .hint_text("https://open.spotify.com/playlist/...")
                            .desired_width(ui.available_width())
                            .margin(egui::Margin::symmetric(12, 10)),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Подбор для Spotify:")
                                .font(font_medium(13.0))
                                .color(text_secondary(&theme)),
                        );
                        for (s, l) in [
                            (SpotifyMatchSource::Auto, "Авто (SC + YT)"),
                            (SpotifyMatchSource::SoundCloud, "SoundCloud"),
                            (SpotifyMatchSource::YouTube, "YouTube"),
                        ] {
                            let active = self.import_source == s;
                            let r = if active {
                                accent_button(ui, &theme, l)
                            } else {
                                glass_button(ui, &theme, l)
                            };
                            if r.clicked() {
                                self.import_source = s;
                            }
                        }
                    });
                    ui.add_space(8.0);
                    ui.checkbox(&mut self.import_auto_download, "Сразу скачать треки офлайн");
                    if !self.import_status.is_empty() {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(&self.import_status)
                                .font(font_medium(13.0))
                                .color(if self.import_status.starts_with("Ошибка") {
                                    danger_red()
                                } else {
                                    accent(&theme)
                                }),
                        );
                    }
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if glass_button(ui, &theme, "Вставить из буфера").clicked() {
                            if let Ok(mut cb) = arboard::Clipboard::new() {
                                if let Ok(t) = cb.get_text() {
                                    self.import_url = t;
                                }
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.import_busy {
                                ui.spinner();
                            } else if pill_primary_white(ui, "Импортировать", false).clicked() {
                                self.start_playlist_import();
                            }
                        });
                    });
                });
            self.show_import_modal = open;
        }

        if self.show_new_playlist_modal {
            let mut open = self.show_new_playlist_modal;
            let mut close_after = false;
            egui::Window::new("Новый плейлист")
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.new_playlist_title).hint_text("Название плейлиста"));
                    if accent_button(ui, &self.theme.clone(), "Создать").clicked()
                        && !self.new_playlist_title.trim().is_empty()
                    {
                        let _ = self.db.create_playlist(&self.new_playlist_title, None);
                        self.new_playlist_title.clear();
                        self.reload_library();
                        close_after = true;
                    }
                });
            self.show_new_playlist_modal = open && !close_after;
        }
    }
}

impl eframe::App for LplayApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_background_events();

        // Keep visualizer & playback progress silky smooth
        if self.is_playing() || self.pending_downloads_count() > 0 {
            ctx.request_repaint_after(Duration::from_millis(if self.show_now_playing { 28 } else { 80 }));
        }

        // Refresh library periodically while downloads run
        let active_dl = self.pending_downloads_count();
        if active_dl != self.last_active_dl_count {
            self.last_active_dl_count = active_dl;
            self.reload_library();
        }

        if self.last_connectivity_check.elapsed() > Duration::from_secs(60) {
            self.check_connectivity_async();
        }

        // Drag-and-drop audio files & folders straight into lplay!
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            self.import_local_paths(dropped);
        }

        // Keyboard shortcuts (ignored while typing in TextEdit)
        if !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                self.engine.toggle_play_pause();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.engine.seek(self.engine.position_sec() + 10.0);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.engine.seek((self.engine.position_sec() - 10.0).max(0.0));
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.show_now_playing = false;
            }
            if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::F)) {
                self.show_now_playing = false;
                self.active_tab = AppTabId::Search;
            }
        }

        // Ambient glow background
        let screen_rect = ctx.screen_rect();
        if !self.show_now_playing {
            draw_ambient_backdrop(ctx, screen_rect, &self.theme, self.is_playing(), ctx.input(|i| i.time));
        }

        if self.show_now_playing {
            self.render_titlebar(ctx);
            egui::CentralPanel::default()
                .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(24, 12)))
                .show(ctx, |ui| {
                    render_now_playing(ui, self);
                });
        } else {
            // Dotify-style slim 64px icon-rail sidebar!
            let theme = self.theme.clone();
            egui::SidePanel::left("lplay_icon_rail")
                .exact_width(64.0)
                .frame(
                    egui::Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(6, 10, 20, if theme.is_light_background() { 18 } else { 90 }))
                        .inner_margin(egui::Margin::symmetric(8, 14)),
                )
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        // Brand wave emblem
                        let (lr, lresp) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::click());
                        draw_logo_wave(ui.painter(), lr.center(), 28.0, accent(&theme));
                        if lresp.on_hover_text("lplay — локальный плеер").clicked() {
                            self.active_tab = AppTabId::Listen;
                        }
                        ui.add_space(16.0);

                        let pending = self.pending_downloads_count();
                        let rail_items: [(AppTabId, &str, fn(&egui::Painter, egui::Pos2, f32, Color32)); 4] = [
                            (AppTabId::Listen, "Главная", draw_icon_home),
                            (AppTabId::Search, "Поиск", draw_icon_search),
                            (AppTabId::Library, "Медиатека", draw_icon_library),
                            (AppTabId::Downloads, "Загрузки", draw_icon_downloads),
                        ];
                        for (tab, tip, icon_fn) in rail_items {
                            let active = self.active_tab == tab;
                            let (r, resp) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::click());
                            if active {
                                let a = accent(&theme);
                                ui.painter().rect_filled(
                                    r,
                                    13.0,
                                    Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), 64),
                                );
                            } else if resp.hovered() {
                                ui.painter().rect_filled(r, 13.0, surface_hover(&theme));
                            }
                            icon_fn(
                                ui.painter(),
                                r.center(),
                                20.0,
                                if active { accent(&theme) } else { text_secondary(&theme) },
                            );
                            if tab == AppTabId::Downloads && pending > 0 {
                                ui.painter().circle_filled(
                                    egui::pos2(r.right() - 8.0, r.top() + 9.0),
                                    4.5,
                                    accent(&theme),
                                );
                            }
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                                self.active_tab = tab;
                            }
                            ui.add_space(6.0);
                        }

                        // Quick Wave button
                        let (wr, wresp) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::click());
                        if wresp.hovered() {
                            ui.painter().rect_filled(wr, 13.0, surface_hover(&theme));
                        }
                        draw_icon_wave(ui.painter(), wr.center(), 20.0, text_secondary(&theme));
                        if wresp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Запустить «Мою волну»").clicked() {
                            if self.tracks.is_empty() {
                                self.show_import_modal = true;
                            } else {
                                self.start_wave(WaveMode::MyWave);
                            }
                        }

                        // Push footer icons down
                        let remaining = (ui.available_height() - 140.0).max(16.0);
                        ui.add_space(remaining);

                        // EQ sliders quick button
                        let (er, eresp) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::click());
                        if eresp.hovered() {
                            ui.painter().rect_filled(er, 12.0, surface_hover(&theme));
                        }
                        draw_icon_sliders(ui.painter(), er.center(), 18.0, text_secondary(&theme));
                        if eresp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Эквалайзер и эффекты").clicked() {
                            self.show_eq_modal = true;
                        }
                        ui.add_space(4.0);

                        // Settings gear
                        let set_active = self.active_tab == AppTabId::Settings;
                        let (sr, sresp) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::click());
                        if set_active {
                            let a = accent(&theme);
                            ui.painter().rect_filled(sr, 12.0, Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), 64));
                        } else if sresp.hovered() {
                            ui.painter().rect_filled(sr, 12.0, surface_hover(&theme));
                        }
                        draw_icon_settings(
                            ui.painter(),
                            sr.center(),
                            19.0,
                            if set_active { accent(&theme) } else { text_secondary(&theme) },
                        );
                        if sresp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Настройки").clicked() {
                            self.active_tab = AppTabId::Settings;
                        }
                        ui.add_space(8.0);

                        // Tiny avatar badge (clicking opens Theme Customizer!)
                        let (ar, aresp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                        let a = accent(&theme);
                        ui.painter().circle_filled(ar.center(), 17.0, Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), 90));
                        ui.painter().text(
                            ar.center(),
                            egui::Align2::CENTER_CENTER,
                            "L",
                            font_bold(14.0),
                            Color32::WHITE,
                        );
                        if aresp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Темы и оформление").clicked() {
                            self.show_customization = true;
                        }
                    });
                });

            self.render_titlebar(ctx);
            self.render_mini_player(ctx);

            egui::CentralPanel::default()
                .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(28, 8)))
                .show(ctx, |ui| match self.active_tab {
                    AppTabId::Listen => render_home(ui, self),
                    AppTabId::Library => render_library(ui, self),
                    AppTabId::Search => render_search(ui, self),
                    AppTabId::Downloads => render_downloads(ui, self),
                    AppTabId::Settings => render_settings(ui, self),
                });
        }

        self.render_modals(ctx);

        // Toast overlay
        if let Some((msg, at)) = self.toast_msg.clone() {
            if at.elapsed() < Duration::from_secs(3) {
                egui::Area::new(egui::Id::new("toast_overlay"))
                    .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -96.0))
                    .show(ctx, |ui| {
                        card_frame(&self.theme)
                            .inner_margin(egui::Margin::symmetric(16, 8))
                            .show(ui, |ui| {
                                ui.label(RichText::new(msg).color(text_primary(&self.theme)));
                            });
                    });
            } else {
                self.toast_msg = None;
            }
        }
    }

    fn on_exit(&mut self) {
        self.flush_current_listen_event(true);
        self.persist_queue();
        let _ = self.storage.save_theme(&self.theme);
        let _ = self.storage.save_eq(&self.eq);
        self.save_settings();
        self.save_quality();
    }
}
