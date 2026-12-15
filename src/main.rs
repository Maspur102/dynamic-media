use dioxus::desktop::{Config, LogicalPosition, LogicalSize, WindowBuilder};
use dioxus::prelude::*;
use mpris::{PlaybackStatus, PlayerFinder};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
struct MediaState {
    has_player: bool,
    player_count: usize,
    player_index: usize,
    player_name: String,
    title: String,
    artist: String,
    art_url: Option<String>,
    is_playing: bool,
    position_secs: f64,
    duration_secs: f64,
    volume: f64,
}

impl Default for MediaState {
    fn default() -> Self {
        Self {
            has_player: false,
            player_count: 0,
            player_index: 0,
            player_name: String::new(),
            title: "Tidak ada media aktif".to_string(),
            artist: "Putar musik atau video dari aplikasi apa pun".to_string(),
            art_url: None,
            is_playing: false,
            position_secs: 0.0,
            duration_secs: 0.0,
            volume: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct LyricLine {
    time_secs: f64,
    text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct HistoryEntry {
    title: String,
    artist: String,
    player: String,
}

#[derive(Deserialize)]
struct LrcLibResponse {
    #[serde(rename = "syncedLyrics")]
    synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics")]
    plain_lyrics: Option<String>,
}

fn history_file_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let dir = PathBuf::from(home).join(".local/share/dynamic-media");
    let _ = fs::create_dir_all(&dir);
    dir.join("history.json")
}

fn load_history() -> Vec<HistoryEntry> {
    let path = history_file_path();
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn append_history(entry: HistoryEntry) {
    if entry.title.is_empty() || entry.title == "Media Tanpa Judul" {
        return;
    }
    let mut list = load_history();
    if list.first().map(|e| &e.title) == Some(&entry.title) {
        return;
    }
    list.retain(|e| e.title != entry.title);
    list.insert(0, entry);
    list.truncate(20);
    if let Ok(json) = serde_json::to_string_pretty(&list) {
        let _ = fs::write(history_file_path(), json);
    }
}

fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for line in raw.lines() {
        if let (Some(start), Some(end)) = (line.find('['), line.find(']')) {
            if end > start + 1 {
                let tag = &line[start + 1..end];
                let text = line[end + 1..].trim().to_string();
                let parts: Vec<&str> = tag.split(':').collect();
                if parts.len() == 2 {
                    if let (Ok(min), Ok(sec)) = (parts[0].parse::<f64>(), parts[1].parse::<f64>()) {
                        lines.push(LyricLine {
                            time_secs: min * 60.0 + sec,
                            text: if text.is_empty() { "♪".to_string() } else { text },
                        });
                    }
                }
            }
        }
    }
    lines
}

fn fetch_lyrics_lrclib(title: &str, artist: &str) -> Vec<LyricLine> {
    let client = match reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()
    {
        Ok(c) => c,
        Err(_) => return vec![],
    };

    let resp = client
        .get("https://lrclib.net/api/get")
        .query(&[("track_name", title), ("artist_name", artist)])
        .header("User-Agent", "DynamicMediaArch/0.2")
        .send();

    if let Ok(r) = resp {
        if let Ok(data) = r.json::<LrcLibResponse>() {
            if let Some(synced) = data.synced_lyrics {
                let parsed = parse_lrc(&synced);
                if !parsed.is_empty() {
                    return parsed;
                }
            }
            if let Some(plain) = data.plain_lyrics {
                return plain
                    .lines()
                    .take(30)
                    .map(|l| LyricLine {
                        time_secs: 0.0,
                        text: l.to_string(),
                    })
                    .collect();
            }
        }
    }
    vec![]
}

fn fetch_media_state(selected_idx: usize) -> MediaState {
    let Ok(finder) = PlayerFinder::new() else {
        return MediaState::default();
    };

    let Ok(mut players) = finder.find_all() else {
        return MediaState::default();
    };

    // Saring hanya player yang tidak Stopped
    players.retain(|p| {
        p.get_playback_status()
            .map(|s| s != PlaybackStatus::Stopped)
            .unwrap_or(false)
    });

    if players.is_empty() {
        return MediaState::default();
    }

    // Prioritaskan player yang sedang Playing jika user belum memilih indeks spesifik
    let idx = if selected_idx < players.len() {
        selected_idx
    } else {
        players
            .iter()
            .position(|p| p.get_playback_status().ok() == Some(PlaybackStatus::Playing))
            .unwrap_or(0)
    };

    let player = &players[idx];
    let status = player
        .get_playback_status()
        .unwrap_or(PlaybackStatus::Paused);

    let Ok(metadata) = player.get_metadata() else {
        return MediaState::default();
    };

    let title = metadata
        .title()
        .unwrap_or("Media Tanpa Judul")
        .to_string();

    let artist = metadata
        .artists()
        .and_then(|a| a.first().copied())
        .unwrap_or_else(|| player.identity())
        .to_string();

    let art_url = metadata.art_url().map(|s| s.to_string());
    let duration_secs = metadata.length().map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let position_secs = player
        .get_position()
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let volume = player.get_volume().unwrap_or(1.0).clamp(0.0, 1.0);

    MediaState {
        has_player: true,
        player_count: players.len(),
        player_index: idx,
        player_name: player.identity().to_string(),
        title,
        artist,
        art_url,
        is_playing: status == PlaybackStatus::Playing,
        position_secs,
        duration_secs,
        volume,
    }
}

fn control_player(selected_idx: usize, action: &str, value: f64) {
    let Ok(finder) = PlayerFinder::new() else {
        return;
    };
    let Ok(mut players) = finder.find_all() else {
        return;
    };
    players.retain(|p| {
        p.get_playback_status()
            .map(|s| s != PlaybackStatus::Stopped)
            .unwrap_or(false)
    });
    if players.is_empty() {
        return;
    }
    let idx = selected_idx.min(players.len() - 1);
    let player = &players[idx];

    match action {
        "prev" => {
            let _ = player.previous();
        }
        "toggle" => {
            let _ = player.play_pause();
        }
        "next" => {
            let _ = player.next();
        }
        "seek" => {
            if let Ok(meta) = player.get_metadata() {
                if let (Some(tid), Some(len)) = (meta.track_id(), meta.length()) {
                    let target = Duration::from_secs_f64(len.as_secs_f64() * value.clamp(0.0, 1.0));
                    let _ = player.set_position(tid, &target);
                }
            }
        }
        "vol" => {
            let _ = player.set_volume(value.clamp(0.0, 1.0));
        }
        _ => {}
    }
}

fn format_time(secs: f64) -> String {
    let total = secs.max(0.0) as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

fn main() {
    // Posisi tengah atas layar 1366x768 (1366 - 440) / 2 = 463, y = 0 menempel ke tepi atas
    let window = WindowBuilder::new()
        .with_title("Dynamic Media")
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_inner_size(LogicalSize::new(440.0, 34.0))
        .with_position(LogicalPosition::new(463.0, 0.0));

    dioxus::LaunchBuilder::desktop()
        .with_cfg(Config::default().with_menu(None).with_window(window))
        .launch(app);
}

fn app() -> Element {
    let mut media = use_signal_sync(MediaState::default);
    let mut selected_idx = use_signal_sync(|| 0usize);
    let mut hovered = use_signal(|| false);
    let mut drawer_mode = use_signal(|| "none"); // "none" | "lyrics" | "history"
    let mut lyrics = use_signal_sync(Vec::<LyricLine>::new);
    let mut last_track = use_signal_sync(String::new);
    let mut history_list = use_signal(load_history);

    // Thread background: polling MPRIS + fetch lirik & catat riwayat saat lagu berganti
    use_hook(|| {
        std::thread::spawn(move || loop {
            let idx = *selected_idx.read();
            let latest = fetch_media_state(idx);

            if latest.has_player {
                let track_key = format!("{} - {}", latest.title, latest.artist);
                if *last_track.read() != track_key {
                    last_track.set(track_key);
                    append_history(HistoryEntry {
                        title: latest.title.clone(),
                        artist: latest.artist.clone(),
                        player: latest.player_name.clone(),
                    });
                    let t = latest.title.clone();
                    let a = latest.artist.clone();
                    std::thread::spawn(move || {
                        let fetched = fetch_lyrics_lrclib(&t, &a);
                        lyrics.set(fetched);
                    });
                }
            }

            media.set(latest);
            std::thread::sleep(Duration::from_millis(600));
        });
    });

// Baris ~329: langsung clone agar lock dilepas & data bebas dipakai
    let current = media.read().clone();
    let player_count = current.player_count;
    let mode = *drawer_mode.read();

    // Ubah tinggi jendela OS secara dinamis agar tidak memblokir klik tab browser di bawahnya
    let target_height = if !is_expanded {
        34.0
    } else if mode != "none" {
        238.0
    } else {
        92.0
    };
    dioxus::desktop::window().set_inner_size(LogicalSize::new(440.0, target_height));

    let progress_pct = if current.duration_secs > 0.0 {
        ((current.position_secs / current.duration_secs) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    let active_lyric = {
        let list = lyrics.read();
        list.iter()
            .rev()
            .find(|l| l.time_secs <= current.position_secs + 0.3)
            .map(|l| l.text.clone())
            .unwrap_or_else(|| {
                if list.is_empty() {
                    "Lirik tidak tersedia untuk media ini".to_string()
                } else {
                    list[0].text.clone()
                }
            })
    };

    let notch_class = if !is_expanded {
        "notch compact"
    } else if mode != "none" {
        "notch expanded with-drawer"
    } else {
        "notch expanded"
    };

    rsx! {
        style { {CSS_STYLES} }
        div {
            class: "top-dock",
            div {
                class: "{notch_class}",
                onmouseenter: move |_| hovered.set(true),
                onmouseleave: move |_| hovered.set(false),

                if !is_expanded {
                    div { class: "compact-bar",
                        div { class: "status-dot" }
                        span { class: "compact-label", "Dynamic Panel • Standby" }
                    }
                } else {
                    div { class: "main-row",
                        // Album art / Thumbnail
                        div { class: "art-box",
                            if let Some(url) = &current.art_url {
                                img { src: "{url}", class: "art-img" }
                            } else {
                                div { class: "art-placeholder", "♫" }
                            }
                        }

                        // Informasi Judul, Artis, Visualizer & Progress Bar
                        div { class: "meta-box",
                            div { class: "top-meta",
                                span { class: "player-badge",
                                    if current.has_player { "{current.player_name}" } else { "STANDBY" }
                                }
                                if player_count > 1 {
                                    button {
                                        class: "switch-btn",
                                        title: "Ganti pemutar media aktif",
                                        onclick: move |_| {
                                            let next = (*selected_idx.read() + 1) % player_count;
                                            selected_idx.set(next);
                                        },
                                        "⇄ {current.player_index + 1}/{player_count}"
                                    }
                                }
                                // Audio Spectrum Visualizer
                                div { class: if current.is_playing { "viz playing" } else { "viz" },
                                    span {}
                                    span {}
                                    span {}
                                    span {}
                                }
                            }

                            div { class: "title", "{current.title}" }
                            div { class: "artist", "{current.artist}" }

                            // Seek bar interaktif (klik untuk loncat durasi)
                            div { class: "seek-row",
                                span { class: "time-txt", "{format_time(current.position_secs)}" }
                                div {
                                    class: "progress-track",
                                    onclick: move |evt| {
                                        let ratio = (evt.element_coordinates().x / 155.0).clamp(0.0, 1.0);
                                        control_player(*selected_idx.read(), "seek", ratio);
                                    },
                                    div {
                                        class: "progress-fill",
                                        style: "width: {progress_pct}%;",
                                    }
                                }
                                span { class: "time-txt", "{format_time(current.duration_secs)}" }
                            }
                        }

                        // Tombol Kontrol Media & Drawer Lirik/Riwayat
                        div { class: "right-panel",
                            div { class: "controls",
                                button {
                                    class: "ctrl-btn",
                                    onclick: move |_| control_player(*selected_idx.read(), "prev", 0.0),
                                    "⏮"
                                }
                                button {
                                    class: "ctrl-btn play-btn",
                                    onclick: move |_| control_player(*selected_idx.read(), "toggle", 0.0),
                                    if current.is_playing { "⏸" } else { "▶" }
                                }
                                button {
                                    class: "ctrl-btn",
                                    onclick: move |_| control_player(*selected_idx.read(), "next", 0.0),
                                    "⏭"
                                }
                            }
                            div { class: "extra-tabs",
                                button {
                                    class: if mode == "lyrics" { "tab-btn active" } else { "tab-btn" },
                                    onclick: move |_| {
                                        drawer_mode.set(if *drawer_mode.read() == "lyrics" { "none" } else { "lyrics" });
                                    },
                                    "Lirik"
                                }
                                button {
                                    class: if mode == "history" { "tab-btn active" } else { "tab-btn" },
                                    onclick: move |_| {
                                        history_list.set(load_history());
                                        drawer_mode.set(if *drawer_mode.read() == "history" { "none" } else { "history" });
                                    },
                                    "Riwayat"
                                }
                            }
                        }
                    }

                    // Drawer Tambahan (Lirik Synced / Riwayat Putar)
                    if mode == "lyrics" {
                        div { class: "drawer-box",
                            div { class: "lyric-highlight", "{active_lyric}" }
                            div { class: "lyric-sub",
                                for line in lyrics.read().iter().filter(|l| l.time_secs > current.position_secs).take(3) {
                                    div { class: "lyric-next", "{line.text}" }
                                }
                            }
                        }
                    } else if mode == "history" {
                        div { class: "drawer-box history-scroll",
                            if history_list.read().is_empty() {
                                div { class: "lyric-next", "Belum ada riwayat media yang tercatat." }
                            } else {
                                for item in history_list.read().iter().take(6) {
                                    div { class: "hist-item",
                                        span { class: "hist-title", "{item.title}" }
                                        span { class: "hist-meta", "{item.artist} • {item.player}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

const CSS_STYLES: &str = r#"
* {
    box-sizing: border-box;
    margin: 0;
    padding: 0;
    user-select: none;
    font-family: 'Noto Sans', sans-serif;
}
html, body {
    background: transparent !important;
    overflow: hidden;
}
.top-dock {
    width: 100vw;
    height: 100vh;
    display: flex;
    justify-content: center;
    align-items: flex-start;
}
.notch {
    background: rgba(15, 17, 23, 0.95);
    border: 1px solid rgba(255, 255, 255, 0.14);
    border-top: none;
    border-radius: 0 0 20px 20px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.6);
    color: #f4f4f6;
    transition: all 0.25s cubic-bezier(0.22, 1, 0.36, 1);
    overflow: hidden;
}
.notch.compact {
    width: 210px;
    height: 28px;
    display: flex;
    align-items: center;
    justify-content: center;
}
.notch.expanded {
    width: 432px;
    height: 88px;
    padding: 8px 14px 10px 14px;
}
.notch.expanded.with-drawer {
    height: 232px;
}
.compact-bar {
    display: flex;
    align-items: center;
    gap: 8px;
}
.status-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #38bdf8;
    box-shadow: 0 0 8px #38bdf8;
}
.compact-label {
    font-size: 11px;
    color: #cbd5e1;
    font-weight: 500;
}
.main-row {
    display: flex;
    align-items: center;
    gap: 11px;
    height: 68px;
}
.art-box {
    width: 54px;
    height: 54px;
    border-radius: 12px;
    overflow: hidden;
    flex-shrink: 0;
    background: #1e293b;
}
.art-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
}
.art-placeholder {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 22px;
    color: #38bdf8;
}
.meta-box {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
}
.top-meta {
    display: flex;
    align-items: center;
    gap: 6px;
}
.player-badge {
    font-size: 9px;
    font-weight: 700;
    text-transform: uppercase;
    color: #38bdf8;
    letter-spacing: 0.5px;
}
.switch-btn {
    background: rgba(56, 189, 248, 0.16);
    border: 1px solid rgba(56, 189, 248, 0.35);
    color: #7dd3fc;
    font-size: 9px;
    padding: 1px 5px;
    border-radius: 6px;
    cursor: pointer;
}
.viz {
    margin-left: auto;
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 10px;
}
.viz span {
    width: 2.5px;
    height: 3px;
    background: #38bdf8;
    border-radius: 2px;
}
.viz.playing span:nth-child(1) { animation: eq 0.6s infinite alternate; }
.viz.playing span:nth-child(2) { animation: eq 0.4s infinite alternate 0.15s; }
.viz.playing span:nth-child(3) { animation: eq 0.7s infinite alternate 0.3s; }
.viz.playing span:nth-child(4) { animation: eq 0.5s infinite alternate 0.1s; }
@keyframes eq {
    from { height: 3px; }
    to { height: 10px; }
}
.title {
    font-size: 12.5px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}
.artist {
    font-size: 10.5px;
    color: #94a3b8;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}
.seek-row {
    margin-top: 3px;
    display: flex;
    align-items: center;
    gap: 6px;
}
.time-txt {
    font-size: 9px;
    color: #94a3b8;
    font-variant-numeric: tabular-nums;
}
.progress-track {
    width: 155px;
    height: 5px;
    background: rgba(255, 255, 255, 0.15);
    border-radius: 99px;
    overflow: hidden;
    cursor: pointer;
}
.progress-fill {
    height: 100%;
    background: #38bdf8;
}
.right-panel {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
}
.controls {
    display: flex;
    align-items: center;
    gap: 3px;
}
.ctrl-btn {
    background: transparent;
    border: none;
    color: #e2e8f0;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    cursor: pointer;
    font-size: 12px;
    display: flex;
    align-items: center;
    justify-content: center;
}
.ctrl-btn:hover {
    background: rgba(255, 255, 255, 0.12);
}
.play-btn {
    background: rgba(56, 189, 248, 0.22);
    color: #38bdf8;
}
.extra-tabs {
    display: flex;
    gap: 4px;
}
.tab-btn {
    background: rgba(255, 255, 255, 0.06);
    border: 1px solid rgba(255, 255, 255, 0.08);
    color: #94a3b8;
    font-size: 9.5px;
    padding: 2px 7px;
    border-radius: 6px;
    cursor: pointer;
}
.tab-btn.active {
    background: rgba(56, 189, 248, 0.22);
    border-color: rgba(56, 189, 248, 0.5);
    color: #38bdf8;
}
.drawer-box {
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px solid rgba(255, 255, 255, 0.1);
    height: 136px;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 5px;
}
.lyric-highlight {
    font-size: 13px;
    font-weight: 700;
    color: #38bdf8;
    text-align: center;
}
.lyric-sub {
    display: flex;
    flex-direction: column;
    gap: 3px;
    text-align: center;
}
.lyric-next {
    font-size: 11px;
    color: #94a3b8;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}
.history-scroll {
    justify-content: flex-start;
    overflow-y: auto;
    gap: 6px;
}
.hist-item {
    display: flex;
    flex-direction: column;
    background: rgba(255, 255, 255, 0.04);
    padding: 4px 8px;
    border-radius: 8px;
}
.hist-title {
    font-size: 11px;
    font-weight: 600;
    color: #f1f5f9;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}
.hist-meta {
    font-size: 9.5px;
    color: #94a3b8;
}
"#;