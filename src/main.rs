use std::path::PathBuf;

use regex::Regex;
use rustigram::prelude::*;
use tokio::process::Command;

static YOUTUBE_RE: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
    Regex::new(r"(?:https?://)?(?:www\.)?(?:m\.)?(?:youtube\.com/watch\?v=|youtu\.be/|youtube\.com/embed/|youtube\.com/shorts/|youtube\.com/live/)[\w-]{6,}").unwrap()
});

static TITLE_BRACKET_JUNK_RE: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
    Regex::new(r"(?i)\s*[\(\[](?:[^)\]]*(?:official|music\s*video|m/?v|lyrics?|english\s*translation|eng\s*sub|color\s*coded|visualizer|audio|hd|hq|4k)[^)\]]*)[\)\]]").unwrap()
});

static TITLE_PIPE_JUNK_RE: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
    Regex::new(r"(?i)\s*\|\s*(?:official\s*(?:music\s*)?video|official\s*audio|music\s*video|m/?v|lyrics?(?:\s*video)?|english\s*translation|eng\s*sub|visualizer|audio|hd|hq|4k).*$").unwrap()
});

fn resolve_user_dir(from_id: Option<i64>) -> Option<String> {
    let uid = from_id?;
    let root = std::env::var("MUSIC_ROOT").unwrap_or_else(|_| "/app/music".to_string());
    let root = root.trim_end_matches('/');

    let owner_id: i64 = std::env::var("ALLOWED_USER_ID")
        .expect("ALLOWED_USER_ID must be in .env")
        .trim()
        .parse()
        .expect("ALLOWED_USER_ID must be a number");

    if uid == owner_id {
        return Some(format!("{root}/me"));
    }

    if let Ok(guest_raw) = std::env::var("ALLOWED_USER_ID2") {
        if let Ok(guest_id) = guest_raw.trim().parse::<i64>() {
            if uid == guest_id {
                return Some(format!("{root}/boo"));
            }
        }
    }

    None
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();

    let bot = Bot::new(std::env::var("BOT_TOKEN")?)?;

    bot.dispatcher()
        .on(filters::command("start"), handler_fn(start))
        .on(filters::message(), handler_fn(echo))
        .build()
        .polling()
        .await?;

    Ok(())
}

async fn start(ctx: Context) -> BotResult<()> {
    let Some(dir) = resolve_user_dir(ctx.from_id()) else {
        return Ok(());
    };

    let greet = if dir.ends_with("/me") {
        "Joshua"
    } else {
        "Boo"
    };
    if let Some(r) = ctx.reply(format!("Hello {greet}!")) {
        r.await?;
    }
    Ok(())
}

async fn echo(ctx: Context) -> BotResult<()> {
    let Some(dir) = resolve_user_dir(ctx.from_id()) else {
        return Ok(());
    };
    if let (Some(message), Some(chat_id)) = (ctx.message(), ctx.chat_id()) {
        if let Some(audio) = &message.audio {
            let name = audio.file_name.as_ref().unwrap();
            let file_id = audio.file_id.clone();
            let file = ctx.bot.get_file(file_id).await?;

            let bytes = ctx.bot.download_file(&file.file_path.unwrap()).await?;
            let save_path = PathBuf::from(&dir).join(format!("{name}"));

            tokio::fs::create_dir_all(&dir).await?;
            tokio::fs::write(&save_path, &bytes).await?;
            ctx.bot
                .send_message(chat_id, format!("File Saved {name} !"))
                .await?;
        } else if let Some(text) = &message.text {
            if let Some(url) = extract_youtube(text) {
                ctx.bot
                    .send_message(chat_id.clone(), "Downloading...")
                    .await?;
                match download_youtube(url, &dir).await {
                    Ok(title) => {
                        ctx.bot
                            .send_message(chat_id, format!("Saved: {title}"))
                            .await?;
                    }
                    Err(e) => {
                        ctx.bot.send_message(chat_id, format!("Error: {e}")).await?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn extract_youtube(text: &str) -> Option<&str> {
    YOUTUBE_RE.find(text).map(|m| m.as_str())
}

fn clean_title(raw: &str) -> String {
    let no_brackets = TITLE_BRACKET_JUNK_RE.replace_all(raw, "");
    let no_pipe_suffix = TITLE_PIPE_JUNK_RE.replace_all(&no_brackets, "");
    let no_pipes = no_pipe_suffix.replace('|', " ");

    no_pipes
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c: char| c.is_whitespace() || c == '-')
        .trim()
        .to_string()
}

async fn download_youtube(url: &str, dir: &str) -> anyhow::Result<String> {
    tokio::fs::create_dir_all(dir).await?;

    let mut cookie_args: Vec<String> = Vec::new();
    if let Ok(path) = std::env::var("COOKIES_FILE") {
        if std::path::Path::new(&path).exists() {
            cookie_args.push("--cookies".to_string());
            cookie_args.push(path);
        }
    }

    // 1. Fetch channel name and raw video title first
    // 1. Fetch channel name, raw video title, and album
    let meta_out = Command::new("yt-dlp")
        .args(&cookie_args)
        .args([
            "--no-playlist",
            "--print",
            "%(channel)s\t%(title)s\t%(album)s",
            url,
        ])
        .output()
        .await?;

    if !meta_out.status.success() {
        anyhow::bail!("{}", String::from_utf8_lossy(&meta_out.stderr));
    }

    let meta_line = String::from_utf8_lossy(&meta_out.stdout);
    let mut parts = meta_line.trim().splitn(3, '\t');
    let raw_artist = parts.next().unwrap_or("Unknown Artist");
    let raw_title = parts.next().unwrap_or(meta_line.trim());
    let raw_album = parts.next().unwrap_or("").trim();

    let artist = clean_artist(raw_artist);
    let title = clean_title(raw_title);
    let album = if raw_album.is_empty() || raw_album == "NA" {
        title.clone()
    } else {
        raw_album.to_string()
    };

    let formatted_name = format!("{artist} - {title}");
    let output_template = format!("{}/{formatted_name}.%(ext)s", dir.trim_end_matches('/'));
    let ffmpeg_meta = format!(
        "Metadata:-metadata artist=\"{artist}\" -metadata title=\"{title}\" -metadata album=\"{album}\""
    );

    // 2. Download best Opus (or fallback audio), embed thumbnail + cleaned tags
    let dl_out = Command::new("yt-dlp")
        .args(&cookie_args)
        .args([
            "--no-playlist",
            "-f",
            "bestaudio[acodec=opus]/bestaudio[ext=mp3]/bestaudio",
            "-x",
            "--audio-format",
            "opus",
            "--audio-quality",
            "0",
            "--embed-thumbnail",
            "--embed-metadata",
            "--postprocessor-args",
            &ffmpeg_meta,
            "--sponsorblock-remove",
            "all",
            "-o",
            &output_template,
            url,
        ])
        .output()
        .await?;

    if !dl_out.status.success() {
        anyhow::bail!("{}", String::from_utf8_lossy(&dl_out.stderr));
    }

    Ok(formatted_name)
}
fn clean_artist(raw: &str) -> String {
    raw.trim()
        .strip_suffix("- Topic")
        .or_else(|| raw.trim().strip_suffix("- topic"))
        .unwrap_or(raw)
        .trim()
        .to_string()
}
