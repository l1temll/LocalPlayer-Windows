# Архитектура lplay (`LocalPlayer-Windows`)

Техническая спецификация порта [`l1temll/LocalPlayer`](https://github.com/l1temll/LocalPlayer) (Swift/iOS, сборка 50, коммит `561a4a4`) на **Rust** для **Windows 11 25H2**.

Главная цель: **полный функциональный и алгоритмический паритет**, отсутствие удалённых серверов и **отсутствие Chromium** в качестве UI-движка.

---

## 1. Карта подсистем: iOS (Swift) → Windows 11 (Rust)

| iOS (`LocalPlayer`) | Rust-крейт | Windows 11 реализация |
|---|---|---|
| `Models.swift` | `lplay-core` | Структуры и enum-ы 1-в-1 (`Track`, `Playlist`, `QueueItem`, `PersistedQueueState`, `AudioQualitySettings`, `WaveMode`, `SmartPlaylistKind`, `TrackLyrics`, `LibraryBackupPayload`) |
| `ArtistResolver.swift` | `lplay-core` | Чистая нормализация без сети: сплит артистов (с белым списком `&`-групп), очистка мусора/URL/перезаливщиков, `artistKey`, `dedupKey`, `versionTag` |
| `RecommendationEngine.swift` | `lplay-core` | Все формулы скоринга, веса, скрипт-детект (`cyrillic`/`latin`/`mixed`), session momentum, версионные штрафы, cooldown артистов (≤1 в окне 3) |
| `ThemeManager.swift` | `lplay-core` | 5 пресетов (`appleMusic`, `appleMidnight`, `liquidGlass`, `emeraldDark`, `pureOLED`), `ThemeConfig`, экспорт/импорт JSON, экстрактор 3 доминирующих цветов обложки |
| `DatabaseManager.swift` | `lplay-storage` | `rusqlite` (`WAL`, `foreign_keys = ON`, `synchronous = NORMAL`, `busy_timeout = 5000`), схема **v7**, те же 9 таблиц и индексы |
| `StorageManager.swift` | `lplay-storage` | `%LOCALAPPDATA%\lplay\` (`Music\`, `Artwork\`, `library.sqlite`, `queue_state.json`), LRU-кэш обложек в RAM, даунсэмплинг JPEG (`image` crate: 500px / 400px), SHA-256, проверка заголовков |
| `KeychainHelper.swift` | `lplay-storage` | Windows Credential Manager (`CredWriteW`/`CredReadW`) или DPAPI для 5 секретов: `youtube_cookie`, `youtube_po_token`, `spotify_client_id`, `spotify_client_secret`, `spotify_sp_dc` |
| `AudioPlayerManager.swift` | `lplay-audio` | Единый PCM-пайплайн для файлов **и** стримов/HLS (Symphonia / опционально FFmpeg + `cpal`/WASAPI), кроссфейд `1–10 с` (smoothstep), прелоад, watchdog |
| `AudioEffectsEngine.swift` | `lplay-audio` | Biquad 8-band EQ (`[60, 150, 400, 1000, 2400, 6000, 12000, 16000]` Гц, `Q/bw=1.0`, `±12 дБ`, 9 пресетов), Rate (`0.60–1.50×`), Pitch (`±600 ct`), Reverb (`0–60%`), Limiter (`-1 dB`) |
| `LoudnessAnalyzer.swift` | `lplay-audio` | Тот же алгоритм: gated RMS (окна по `65536` сэмплов, гейт `-50 dBFS`, цель `-15 dBFS`, защита от клиппинга `0.98 / peak`) |
| `AudioTapProcessor.swift` + `AudioBeatStore.swift` | `lplay-audio` | `rustfft` (`1024`, Hann, 32 логарифмические полосы `35 Hz – 14 kHz`), AGC, kick/sub-bass onset (полосы `0..8`), lock-free ring buffer на 32 кадра + компенсация WASAPI latency |
| `SoundCloudProvider.swift` | `lplay-providers` | `reqwest` + `tokio`: авто-скрейпинг `client_id` из JS-бандлов, поиск, `/resolve`, батчи по 50 ID, HLS/progressive (AAC 256k/160k, MP3), `relatedTracks` |
| `YouTubeMusicProvider.swift` | `lplay-providers` | Innertube (`WEB_REMIX`, `IOS`, `ANDROID_VR`, `TVHTML5_SIMPLY_EMBEDDED_PLAYER`, `MWEB`), расшифровка `signatureCipher` из `base.js`, двухточечный probe против BotGuard 403 |
| `YouTubePoTokenService.swift` | `lplay-providers` | Ручной токен из Credential Manager + опциональный фоновый helper (только при необходимости, UI не зависит от Chromium) |
| `SpotifyImportService.swift` + `SoundCloudTrackMatcher.swift` | `lplay-providers` | 3-уровневый каскад (Web API → `sp_dc` → Embed + Pathfinder v2 GraphQL с автообновлением `sha256Hash`), лимит 2000 треков, 3 воркера матчинга |
| `DownloadManager.swift` | `lplay-providers` | `tokio` + `Semaphore` (`1–4` потока), очередь в SQLite, обход `403` `Range`-чанками по `512 КБ`, сборка незашифрованных fMP4 HLS, ретраи |
| `LyricsService.swift` | `lplay-providers` | `LRCLIB` (LRC с `[offset]`) + `Genius` (HTML парсинг), RU↔EN транслит + Левенштейн, кэш в `track_lyrics`, ручной поиск кандидатов |
| `LocalImportService.swift` | `lplay-providers` | `lofty` (ID3/MP4/FLAC/OGG/Opus теги и обложки), рекурсивный обход папок, SHA-256 дедупликация |
| `ArtistAvatarResolver.swift` | `lplay-providers` | Лимит 3 запроса, негативный кэш 7 дней, `artist_profiles`, апгрейд `-t500x500.` |
| `NetworkMonitor.swift` / `NetworkQualityMonitor.swift` | `lplay-providers` | Windows `NetworkInformation` (metered/Wi-Fi) + `HEAD https://connectivitycheck.gstatic.com/generate_204` + экспоненциальный backoff `[20, 45, 90, 180]` с |
| `TrackShareService.swift` | `lplay-app` | Копирование трека в temp / «Показать в проводнике» / копирование ссылки |
| `MPRemoteCommandCenter` + `MPNowPlayingInfoCenter` | `lplay-app` | SMTC (`windows` crate: `SystemMediaTransportControls` + `DisplayUpdater` + thumbnail) |
| `Sources/UI/*` | `lplay-app` | Нативный GPU-интерфейс на Rust (без Chromium), Windows 11 DWM dark/Mica, 5 разделов, 11 экранов, все 10 секций `CustomizationView` |

---

## 2. База данных SQLite (схема v7)

Файл: `%LOCALAPPDATA%\lplay\library.sqlite`

Настройки при открытии:
- `PRAGMA journal_mode = WAL;`
- `PRAGMA foreign_keys = ON;`
- `PRAGMA synchronous = NORMAL;`
- `busy_timeout = 5000`

Таблицы (9 шт.):
1. `tracks` — 31 колонка (уникальность `UNIQUE(source_id, remote_id)`, `hls_bookmark_data` не требуется на Windows — остаётся nullable для совместимости JSON-бэкапов с iOS).
2. `playlists`
3. `playlist_tracks` (`ON DELETE CASCADE`, позиция `position`)
4. `listening_events` (`started_at`, `listened_duration`, `completion_ratio`, `was_skipped`)
5. `track_feedback` (`-1` дизлайк, `0` нейтрально, `1` лайк)
6. `track_lyrics` (`source`, `plain_text`, `lrc_text`, `updated_at`)
7. `followed_artists` (`artist_key`, `display_name`, `followed_at`)
8. `artist_profiles` (`artist_key`, `display_name`, `avatar_url`, `sc_user_id`, `is_verified`, `updated_at`)
9. `playlist_missing_tracks` (треки, не найденные при импорте, с возможностью ручной замены)

---

## 3. Единый аудиопайплайн (преимущество перед iOS)

На iOS `AVAudioEngine` (EQ, питч, реверб, лимитер) и `MTAudioProcessingTap` (FFT) работали только для локальных файлов, а на удалённом HLS отключались.

На Windows 11 в `lplay-audio` используется **единый PCM-граф** для всех источников (локальные файлы, HTTP progressive, HLS):

```text
Source Decoder (Symphonia / FFmpeg) [A & B для кроссфейда]
  -> Sample Rate / Channel Adapter
  -> Sub-mixer (Fade / Crossfade smoothstep)
  -> Time / Pitch Processor (0.60x..1.50x, ±600 ct)
  -> [FFT Tap: 1024, Hann, 32 bands, lock-free TryLock -> AudioBeatStore]
  -> 8-Band Parametric Biquad EQ (60..16000 Hz, ±12 dB, globalGain = SoundCheck)
  -> Reverb (Large Hall, wet/dry 0..60%)
  -> Brickwall Limiter (Threshold -1 dB, Attack 2 ms, Release 50 ms)
  -> WASAPI Output (cpal)
```

Плюс поддержка **Opus/WebM/Ogg** (меньше проблем с YouTube BotGuard).

---

## 4. Производительность и отклик

- Отсутствие Chromium → минимальный расход ОЗУ и быстрый старт.
- Аудиопоток **никогда** не блокируется (только `try_lock` / lock-free SPSC буферы).
- Обновление прогресса трека и FFT-спектра изолировано от остального UI (перерисовываются только скраббер, LRC-текст и визуализатор).
- Вся работа с SQLite, сетью, декодированием обложек и рекомендациями — строго в фоновых задачах `tokio`.
- Совместимость JSON-бэкапов библиотеки и тем (`ThemeConfig`) между iOS `LocalPlayer` и Windows `lplay`.

---

## 5. Отличия и адаптация под Windows 11 25H2

- Навигация: вместо нижнего TabBar iOS — компактный левый сайдбар (`Слушать`, `Медиатека`, `Поиск`, `Загрузки`, `Настройки`) с бейджем очереди загрузок и нижней закреплённой панелью мини-плеера.
- Взаимодействие: hover-эффекты, контекстное меню по ПКМ, глобальные/оконные горячие клавиши (`Space`, `←/→`, `Ctrl+F`), drag-and-drop локальных файлов и папок прямо в окно.
- Платформенные мелочи:
  - Убраны специфичные для iOS пункты («Качать при выключенном экране», SideStore, Bundle ID, `AirPlay`).
  - Добавляется выбор устройства вывода (WASAPI).
  - Вместо `Keychain` — Windows Credential Manager / DPAPI.
  - Вместо `iOS Haptics` — мягкие визуальные микро-анимации и hover-подсветка.
  - В планах — полноценная светлая тема под системную тему Windows 11 (в дополнение к 5 тёмным пресетам).
