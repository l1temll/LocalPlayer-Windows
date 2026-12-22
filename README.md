# lplay (`LocalPlayer-Windows`)

Быстрый автономный музыкальный плеер для **Windows 11 (25H2)** на **Rust** — без Chromium и без удалённых серверов.

Порт iOS-проекта [`LocalPlayer`](https://github.com/l1temll/LocalPlayer) с полным переносом функционала, локальных алгоритмов и кастомизации.

## Философия

- **100% локально:** база данных, история прослушиваний, рекомендации («Моя волна»), нормализация громкости, кэш текстов и обложек, аудиоэффекты и FFT-визуализатор работают прямо на ПК.
- **Ноль удалённых серверов:** никаких собственных бэкендов, аккаунтов и телеметрии. Сеть используется только для прямых запросов к SoundCloud, YouTube Music, Spotify (импорт плейлистов), LRCLIB и Genius.
- **Нативная скорость на Rust:** без Electron, без Chromium-интерфейса. Рендеринг на GPU (`wgpu`), низкое потребление ОЗУ и мгновенный отклик.

## Архитектура репозитория (планируемая)

```text
crates/
├── lplay-core       # Модели, ArtistResolver, RecommendationEngine («Моя волна»), ThemeConfig
├── lplay-storage    # SQLite (WAL, схема v7), файловое хранилище, кэш обложек, DPAPI / Credential Manager
├── lplay-audio      # Единый PCM-пайплайн: декодер, WASAPI/cpal, 8-band EQ, Rate/Pitch, Reverb, Limiter, Sound Check, FFT
├── lplay-providers  # SoundCloud, YouTube Music (Innertube), Spotify import, Matcher, DownloadManager, LyricsService
└── lplay-app        # Нативный GUI под Windows 11 25H2 (Fluent / Liquid Glass, Mica), SMTC, горячие клавиши
```

Подробная карта соответствия всех модулей iOS → Rust и точные алгоритмы — в [`ARCHITECTURE.md`](ARCHITECTURE.md).

## Планируемый полный паритет с iOS `LocalPlayer`

- **Воспроизведение и DSP:**
  - Единый PCM-граф для локальных файлов **и** стримов/HLS (плюс WebM/Opus и Ogg/Opus, которых не было на iOS).
  - Кроссфейд `1–10 с` (smoothstep), `Repeat` (`off` / `all` / `one`), `Shuffle` (`off` / `standard` / `smart`), персистенция очереди (`queue_state.json`).
  - **8-полосный параметрический EQ** (`60, 150, 400, 1K, 2.4K, 6K, 12K, 16K Гц`, `±12 дБ`, 9 пресетов: `Flat`, `Slowed + Reverb`, `Nightcore`, `Bass Boost`, `Вокал`, `Электроника`, `Рок`, `Мягкий вечер`, `Свой`).
  - **Скорость (`0.60×–1.50×`), тональность (`±600 ct`), реверб (`0–60%`), лимитер (`-1 dB`).**
  - **Sound Check:** RMS-нормализация с гейтом `-50 dBFS`, цель `-15 dBFS`, защита от клиппинга.
  - **FFT-визуализатор под бит:** 1024-точечное FFT (Hann) → 32 полосы с AGC, детектор kick/sub-bass и компенсация `outputLatency`.
- **Интеграция с Windows 11 25H2:**
  - Системные медиа-контролы **SMTC** (`Windows.Media.SystemMediaTransportControls`), обложка и таймлайн в оверлее громкости Windows.
  - Реакция на отключение/смену аудиоустройства (WASAPI / Core Audio).
  - Тёмный фрейм DWM и поддержка **Mica / Acrylic** для поверхностей интерфейса.
  - Хранение секретов (YouTube/Spotify токены и cookies) через **Windows Credential Manager / DPAPI**.
- **База данных и хранилище:**
  - SQLite с `WAL`, `foreign_keys = ON`, схема **v7** (9 таблиц).
  - Локальный импорт файлов и папок (SHA-256 дедупликация, чтение тегов и обложек).
  - Бэкап и восстановление медиатеки в JSON.
- **Провайдеры и сервисы:**
  - **SoundCloud** (авто-`client_id`, плейлисты пачками по 50 ID, AAC/MP3, `relatedTracks`, обход DRM/Opus).
  - **YouTube Music** (Innertube, расшифровка `signatureCipher`, проверка BotGuard 403, авто-fallback на SoundCloud).
  - **Импорт Spotify** (до 2000 треков: Web API → `sp_dc` → Embed + Pathfinder v2 GraphQL + строгий матчинг).
  - **Менеджер загрузок** (`1–4` потока, очередь в SQLite, обход `403` через `Range`-чанки по 512 КБ, сборка HLS, проверка целостности).
  - **«Моя волна»** (полностью локальный алгоритм скоринга: лайки, дизлайки, дослушивания, скипы, скрипт/язык, версионные штрафы, session momentum, cooldown артистов + online discovery).
  - **Тексты песен** (`LRCLIB` с синхронизированным LRC + `Genius`, RU↔EN транслитерация, Левенштейн, кэш в SQLite, ручной выбор).
  - **Нормализация артистов** (`ArtistResolver`, детекция перезаливщиков) и аватары (`ArtistAvatarResolver`).
- **Интерфейс (`lplay`):**
  - 5 разделов: **Слушать**, **Медиатека**, **Поиск**, **Загрузки**, **Настройки** + мини-плеер и полноэкранный **NowPlaying** (свечение, эквалайзер по периметру обложки, винил, LRC-тексты, очередь, EQ, шаринг файла/ссылки).
  - 5 готовых тёмных пресетов (дефолт — **Liquid Glass Фиолет** `#05050A` / `#8B5CF6`) + конструктор интерфейса (все 10 секций кастомизации и экспорт/импорт темы в JSON).
  - Язык интерфейса — русский.

## Этапы разработки

1. **Каркас Cargo workspace** + `lplay-core` (модели, `ArtistResolver`, `ThemeConfig`, `RecommendationEngine`)
2. **`lplay-storage`** (SQLite v7, файловый менеджер, обложки, DPAPI / Credential Manager, JSON-бэкап)
3. **`lplay-audio`** (декодер, WASAPI/cpal, единый DSP-граф, Sound Check, FFT beat store, кроссфейд)
4. **`lplay-providers`** (SoundCloud, YouTube Music, Spotify import, matcher, DownloadManager, LyricsService, NetworkMonitor)
5. **`lplay-app`** (нативный Rust GUI, Win11 Mica/SMTC, все 5 разделов, NowPlaying, CustomizationView, SettingsView)
6. **Оптимизация и релиз** (GitHub Actions `windows-latest`, portable `.zip` / установщик, тесты паритета)

## Сборка (будет доступна с этапа 1)

```powershell
cargo build --release
```

Требования: Windows 11, Rust (MSVC toolchain).
