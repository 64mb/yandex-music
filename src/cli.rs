//! Командный интерфейс для вызова приложения агентами

use crate::api::{Api, Track};
use crate::config::Config;
use crate::save::audio_ext;
use std::path::PathBuf;

pub fn is_requested() -> bool {
    std::env::args().any(|arg| arg == "--agent-download")
}

pub fn run() {
    match download() {
        Ok(result) => {
            println!(
                "{}",
                serde_json::to_string(&result).unwrap_or_else(|_| "{}".into())
            );
        }
        Err(error) => {
            eprintln!("{}", serde_json::json!({"error": error}));
            std::process::exit(1);
        }
    }
}

fn download() -> Result<serde_json::Value, String> {
    let args: Vec<String> = std::env::args().collect();
    let title =
        value_after(&args, "--agent-download").ok_or("укажите название после --agent-download")?;
    let artist = value_after(&args, "--artist");
    let output =
        PathBuf::from(value_after(&args, "--output").ok_or("укажите файл после --output")?);
    let config = Config::load();
    let token = config
        .token
        .ok_or("нет сохраненной авторизации, сначала войдите в приложение")?;
    let api = Api::new(&token);
    let query = artist
        .as_ref()
        .map_or_else(|| title.clone(), |a| format!("{a} {title}"));
    let search = api.search(&query, "track")?;
    let track = choose_track(search.tracks, &title, artist.as_deref()).ok_or("трек не найден")?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("не удалось создать папку: {e}"))?;
    }
    let url = api.stream_url(&track.id)?;
    let temp = output.with_extension(format!(
        "{}.part-{}",
        output
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("audio"),
        std::process::id()
    ));
    let bytes = api.download_to(&url, &temp)?;
    let mut head = [0u8; 16];
    use std::io::Read as _;
    std::fs::File::open(&temp)
        .map_err(|e| format!("файл: {e}"))?
        .read_exact(&mut head)
        .map_err(|e| format!("файл: {e}"))?;
    let actual_ext = audio_ext(&head);
    let requested_ext = output
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if requested_ext != actual_ext {
        let _ = std::fs::remove_file(&temp);
        return Err(format!(
            "формат аудио {actual_ext}, а у output расширение {requested_ext}"
        ));
    }
    if output.exists() {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("файл уже существует: {}", output.display()));
    }
    if let Err(e) = std::fs::hard_link(&temp, &output) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("не удалось опубликовать файл: {e}"));
    }
    std::fs::remove_file(&temp).map_err(|e| format!("не удалось завершить загрузку: {e}"))?;
    Ok(serde_json::json!({
        "path": output,
        "bytes": bytes,
        "track": {"id": track.id, "title": track.title, "artists": track.artists, "duration_ms": track.duration_ms}
    }))
}

fn value_after(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].clone())
        .filter(|v| !v.starts_with('-'))
}

fn choose_track(tracks: Vec<Track>, title: &str, artist: Option<&str>) -> Option<Track> {
    let title = normalize(title);
    let artist = artist.map(normalize);
    tracks
        .into_iter()
        .filter(|track| {
            normalize(&track.title) == title
                && artist
                    .as_ref()
                    .is_none_or(|wanted| normalize(&track.artists).contains(wanted))
        })
        .max_by_key(|track| track.duration_ms > 0)
}

fn normalize(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
