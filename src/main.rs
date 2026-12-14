use dioxus::desktop::{Config, LogicalPosition, LogicalSize, WindowBuilder};
use dioxus::prelude::*;
use mpris::{PlaybackStatus, PlayerFinder};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
struct MediaState {
    active: bool,
    player_name: String,
    title: String,
    artist: String,
    art_url: Option<String>,
    is_playing: bool,
    progress_pct: f64,
}

impl Default for MediaState {
    fn default() -> Self {
        Self {
            active: false,
            player_name: String::new(),
            title: "Tidak ada media diputar".to_string(),
            artist: "Menunggu audio/video...".to_string(),
            art_url: None,
            is_playing: false,
            progress_pct: 0.0,
        }
    }
}

fn fetch_active_media() -> MediaState {
    let Ok(finder) = PlayerFinder::new() else {
        return MediaState::default();
    };

    let Ok(player) = finder.find_active() else {
        return MediaState::default();
    };

    let status = player
        .get_playback_status()
        .unwrap_or(PlaybackStatus::Stopped);

    if status == PlaybackStatus::Stopped {
        return MediaState::default();
    }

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

    let progress_pct = match (metadata.length(), player.get_position()) {
        (Some(len), Ok(pos)) if len.as_secs() > 0 => {
            ((pos.as_secs_f64() / len.as_secs_f64()) * 100.0).clamp(0.0, 100.0)
        }
        _ => 0.0,
    };

    MediaState {
        active: true,
        player_name: player.identity().to_string(),
        title,
        artist,
        art_url,
        is_playing: status == PlaybackStatus::Playing,
        progress_pct,
    }
}

fn send_media_command(cmd: &str) {
    if let Ok(finder) = PlayerFinder::new() {
        if let Ok(player) = finder.find_active() {
            match cmd {
                "prev" => {
                    let _ = player.previous();
                }
                "toggle" => {
                    let _ = player.play_pause();
                }
                "next" => {
                    let _ = player.next();
                }
                _ => {}
            }
        }
    }
}

fn main() {
    let window = WindowBuilder::new()
        .with_title("Dynamic Media")
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_inner_size(LogicalSize::new(420.0, 96.0))
        .with_position(LogicalPosition::new(473.0, 12.0)); // Posisi tengah atas layar 1366x768

    dioxus::LaunchBuilder::desktop()
        .with_cfg(Config::default().with_menu(None).with_window(window))
        .launch(app);
}

fn app() -> Element {
    let mut media = use_signal_sync(MediaState::default);
    let mut hovered = use_signal(|| false);

    // Polling MPRIS D-Bus setiap 800ms di thread terpisah
    use_hook(|| {
        std::thread::spawn(move || loop {
            let latest = fetch_active_media();
            media.set(latest);
            std::thread::sleep(Duration::from_millis(800));
        });
    });

    let current = media.read();
    let expanded = current.active || *hovered.read();
    let pill_class = if expanded {
        "island expanded"
    } else {
        "island compact"
    };

    rsx! {
        style { {CSS_STYLES} }
        div {
            class: "viewport",
            div {
                class: "{pill_class}",
                onmouseenter: move |_| hovered.set(true),
                onmouseleave: move |_| hovered.set(false),
                onmousedown: move |_| {
                    dioxus::desktop::window().drag();
                },

                if !expanded {
                    div { class: "idle-dot" }
                    span { class: "idle-text", "Idle" }
                } else {
                    div { class: "art-box",
                        if let Some(url) = &current.art_url {
                            img { src: "{url}", class: "art-img" }
                        } else {
                            div { class: "art-placeholder", "♪" }
                        }
                    }

                    div { class: "meta-box",
                        div { class: "badge", "{current.player_name}" }
                        div { class: "title", "{current.title}" }
                        div { class: "artist", "{current.artist}" }
                        div { class: "progress-track",
                            div {
                                class: "progress-fill",
                                style: "width: {current.progress_pct}%;",
                            }
                        }
                    }

                    div {
                        class: "controls",
                        onmousedown: move |evt| evt.stop_propagation(),
                        button {
                            class: "ctrl-btn",
                            onclick: move |_| send_media_command("prev"),
                            "⏮"
                        }
                        button {
                            class: "ctrl-btn play-btn",
                            onclick: move |_| send_media_command("toggle"),
                            if current.is_playing { "⏸" } else { "▶" }
                        }
                        button {
                            class: "ctrl-btn",
                            onclick: move |_| send_media_command("next"),
                            "⏭"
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
.viewport {
    width: 100vw;
    height: 100vh;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: 4px;
}
.island {
    background: rgba(18, 20, 26, 0.92);
    border: 1px solid rgba(255, 255, 255, 0.14);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.55);
    color: #f4f4f6;
    display: flex;
    align-items: center;
    transition: all 0.28s cubic-bezier(0.22, 1, 0.36, 1);
    cursor: grab;
}
.island.compact {
    width: 110px;
    height: 30px;
    border-radius: 999px;
    justify-content: center;
    gap: 8px;
}
.island.expanded {
    width: 404px;
    height: 78px;
    border-radius: 22px;
    padding: 10px 14px;
    gap: 12px;
}
.idle-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #38bdf8;
}
.idle-text {
    font-size: 11px;
    color: #a1a1aa;
}
.art-box {
    width: 54px;
    height: 54px;
    border-radius: 12px;
    overflow: hidden;
    flex-shrink: 0;
    background: #27272a;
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
.badge {
    font-size: 9px;
    text-transform: uppercase;
    letter-spacing: 0.6px;
    color: #38bdf8;
    font-weight: 700;
}
.title {
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}
.artist {
    font-size: 11px;
    color: #a1a1aa;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}
.progress-track {
    margin-top: 4px;
    width: 100%;
    height: 3px;
    background: rgba(255, 255, 255, 0.15);
    border-radius: 99px;
    overflow: hidden;
}
.progress-fill {
    height: 100%;
    background: #38bdf8;
    transition: width 0.4s linear;
}
.controls {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
}
.ctrl-btn {
    background: transparent;
    border: none;
    color: #e4e4e7;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    cursor: pointer;
    font-size: 13px;
    display: flex;
    align-items: center;
    justify-content: center;
}
.ctrl-btn:hover {
    background: rgba(255, 255, 255, 0.12);
}
.play-btn {
    background: rgba(56, 189, 248, 0.2);
    color: #38bdf8;
}
"#;