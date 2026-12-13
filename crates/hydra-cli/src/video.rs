// Copyright (C) 2026 leeymxz
// SPDX-License-Identifier: GPL-3.0-or-later

//! `playdl video` — download from video sites (YouTube, Bilibili, Douyin, ...).
//!
//! Video sites sign their media URLs, so this shells out to `yt-dlp` (the
//! same tool everyone else relies on) and streams its progress through.

use std::io::Read;
use std::path::PathBuf;
use std::process::Command;

/// A real Chrome UA so video sites (Bilibili, Douyin, Kuaishou, ...) do not
/// 412/403 the Python-based yt-dlp client.
const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

/// True when `url` is a signed direct media link that yt-dlp cannot parse
/// but the PlayDL engine can download as-is. WeChat Channels (视频号) share
/// links live on `finder.video.qq.com`; other sites' direct CDN links with
/// signature query params also fit.
fn is_direct_media_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.contains("finder.video.qq.com")
        || (lower.contains("encfilekey=") && lower.contains("finder"))
        || lower.contains("/stodownload?")
        || lower.contains("video.qq.com")
}

/// True when `url` is a WeChat Channels (视频号) *page* rather than a media
/// URL: `weixin.qq.com/sph/...`, `channels.weixin.qq.com/...`, `finder...`.
fn is_wechat_channels_page(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    (lower.contains("weixin.qq.com/sph")
        || lower.contains("channels.weixin.qq.com")
        || lower.contains("finder.video.qq.com/feed"))
        && !is_direct_media_url(url)
}

/// Fetch a page body with the system `curl` (ships on Windows 10+), used to
/// pull a Channels page's embedded media URL. Returns None on any failure.
fn fetch_page(url: &str) -> Option<String> {
    let out = Command::new("curl")
        .args(["-sL", "--max-time", "25", "-A", BROWSER_UA, url])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

/// Pull the first `finder.video.qq.com/...stodownload?...` URL out of an HTML
/// blob. The signed URL appears verbatim in the page JSON/JS when present.
fn extract_finder_url(html: &str) -> Option<String> {
    const HOST: &str = "finder.video.qq.com";
    let mut from = 0usize;
    while let Some(rel) = html[from..].find(HOST) {
        let idx = from + rel;
        // Walk back to the scheme.
        let start = html[..idx]
            .rfind("https://")
            .or_else(|| html[..idx].rfind("http://"));
        if let Some(start) = start {
            // Walk forward to a delimiter.
            let rest = &html[idx..];
            let end = rest
                .find(|c: char| {
                    matches!(c, '"' | '\'' | '\\' | ' ' | '\n' | '\r' | '\t' | '<' | '>' | ')')
                })
                .map(|e| idx + e)
                .unwrap_or(html.len());
            let candidate = &html[start..end];
            if candidate.contains("stodownload") || candidate.contains("encfilekey") {
                return Some(candidate.to_string());
            }
        }
        from = idx + HOST.len();
    }
    None
}

/// Rewrite share URLs into the canonical form the extractors accept.
/// Returns an owned String; the input is returned as-is when no rewrite
/// applies (or when parsing fails).
fn normalize_share_url(url: &str) -> String {
    // Douyin share cards: douyin.com/jingxuan?modal_id=123456... (and the
    // `v.douyin.com/xxx` short links) resolve to a video page yt-dlp knows.
    // Handle the direct "精选" form here; short links are followed by the
    // extractor itself.
    let lower = url.to_ascii_lowercase();
    if lower.contains("douyin.com/jingxuan") || lower.contains("douyin.com/video") {
        if let Some(modal) = extract_query_param(url, "modal_id") {
            let base = if lower.contains("douyin.com/jingxuan") {
                "https://www.douyin.com/video/"
            } else {
                "https://www.douyin.com/video/"
            };
            return format!("{base}{modal}");
        }
    }
    url.to_string()
}

/// Extract a single query parameter value (URL-decoded) from a URL string.
fn extract_query_param(url: &str, name: &str) -> Option<String> {
    let q = url.split('?').nth(1)?;
    for pair in q.split('&') {
        let mut it = pair.splitn(2, '=');
        let k = it.next()?;
        if k == name {
            let v = it.next().unwrap_or("");
            return Some(percent_decode(v));
        }
    }
    None
}

/// Minimal percent-decoding (utf-8 aware) for query values.
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Pick a browser whose cookie DB exists on this machine for
/// `--cookies-from-browser`. yt-dlp reads them itself; we only name the
/// browser with the best chance of having logged-in sessions.
/// Locate the yt-dlp executable: explicit flag, same-dir, then PATH,
/// then the `python -m yt_dlp` fallback.
fn find_ytdlp(explicit: Option<&PathBuf>) -> Option<YtDlp> {
    if let Some(p) = explicit {
        if p.exists() {
            return Some(YtDlp::Exe(p.clone()));
        }
        // explicit but missing: let the caller report it clearly
        return Some(YtDlp::Exe(p.clone()));
    }
    // Same directory as this binary.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in ["yt-dlp.exe", "yt-dlp", "yt-dlp.exe"] {
                let p = dir.join(name);
                if p.exists() {
                    return Some(YtDlp::Exe(p));
                }
            }
        }
    }
    // PATH.
    for name in ["yt-dlp", "yt-dlp.exe"] {
        if let Ok(Some(p)) = which(name) {
            return Some(YtDlp::Exe(p));
        }
    }
    // python -m yt_dlp (pip install)
    for py in ["python", "python3", "py"] {
        if let Ok(Some(p)) = which(py) {
            return Some(YtDlp::PythonModule(p));
        }
    }
    None
}

/// How yt-dlp is run.
enum YtDlp {
    /// A standalone executable (`yt-dlp`, `yt-dlp.exe`).
    Exe(PathBuf),
    /// Via a Python interpreter: `python -m yt_dlp`.
    PythonModule(PathBuf),
}

/// Minimal PATH lookup (no external crate).
fn which(name: &str) -> std::io::Result<Option<PathBuf>> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

/// Probe the usual wx_channel install locations for its log file.
fn find_wxchannel_log() -> Option<std::path::PathBuf> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    for drive in ["C:", "D:", "E:", "F:"] {
        for base in [
            format!(r"{drive}\Program Files\wx_channel_v5.7.23\logs\wx_channel.log"),
            format!(r"{drive}\Program Files\wx_channel\logs\wx_channel.log"),
            format!(r"{drive}\迅雷云盘\微信视频号下载助手-wx_channel v5.6.1\logs\wx_channel.log"),
            format!(r"{drive}\迅雷云盘\微信视频号下载助手-wx_channel v5.7.23\logs\wx_channel.log"),
        ] {
            candidates.push(std::path::PathBuf::from(base));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(
            std::path::PathBuf::from(local)
                .join("wx_channel")
                .join("logs")
                .join("wx_channel.log"),
        );
    }
    candidates.into_iter().find(|p| p.exists())
}

/// Extract a Channels media URL from either log format.
///   v5.6:  `[视频信息] ID=.. | 标题=.. | URL=https://finder.video.qq.com/..`
///   v5.7:  `[页面] 视频地址<https://finder.video.qq.com/..>`
fn extract_channel_url(line: &str) -> Option<String> {
    if !line.contains("finder.video.qq.com") {
        return None;
    }
    if let Some(start) = line.find("视频地址<") {
        let rest = &line[start + "视频地址<".len()..];
        let end = rest.find('>').unwrap_or(rest.len());
        let url = rest[..end].trim();
        if url.starts_with("http") {
            return Some(url.to_string());
        }
    }
    if let Some(idx) = line.find("URL=") {
        let rest = &line[idx + 4..];
        let end = rest
            .find(|c: char| c == '|' || c == ' ' || c == '>')
            .unwrap_or(rest.len());
        let url = rest[..end].trim();
        if url.starts_with("http") {
            return Some(url.to_string());
        }
    }
    if let Some(idx) = line.find("https://finder.video.qq.com") {
        let rest = &line[idx..];
        let end = rest
            .find(|c: char| c == '|' || c == ' ' || c == '>')
            .unwrap_or(rest.len());
        return Some(rest[..end].trim().to_string());
    }
    None
}

/// Extract a filename stem from `保存文件名<...>` (v5.7) or `标题=...` (v5.6).
fn extract_channel_title(line: &str) -> Option<String> {
    let raw = if let Some(start) = line.find("保存文件名<") {
        let rest = &line[start + "保存文件名<".len()..];
        let end = rest.find('>').unwrap_or(rest.len());
        rest[..end].trim().to_string()
    } else if let Some(idx) = line.find("标题=") {
        let rest = &line[idx + "标题=".len()..];
        let end = rest.find('|').unwrap_or(rest.len());
        rest[..end].trim().to_string()
    } else {
        return None;
    };
    if raw.is_empty() {
        return None;
    }
    let stem: String = raw
        .chars()
        .map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    Some(stem.trim().chars().take(80).collect())
}

/// Watch a wx_channel log and download every newly captured Channels link.
/// The helper handles WeChat injection/decryption; PlayDL handles the
/// accelerated transfer. Runs until interrupted (Ctrl+C).
fn watch_mode(target: &str, opts: &VideoOpts) -> i32 {
    use std::collections::HashSet;
    use std::io::{Read, Seek, SeekFrom};

    let log_path = if target.eq_ignore_ascii_case("auto") {
        match find_wxchannel_log() {
            Some(p) => p,
            None => {
                eprintln!("playdl video --watch: 未找到 wx_channel 日志。");
                eprintln!("  请手动指定，例如：");
                eprintln!("  playdl video --watch \"E:\\Program Files\\wx_channel_v5.7.23\\logs\\wx_channel.log\"");
                return 1;
            }
        }
    } else {
        std::path::PathBuf::from(target)
    };
    if !log_path.exists() {
        eprintln!("playdl video --watch: 日志不存在: {}", log_path.display());
        return 1;
    }

    eprintln!("playdl video: 正在监听视频号日志");
    eprintln!("  {}", log_path.display());
    eprintln!("  打开微信视频号并播放视频，新的视频会自动下载。Ctrl+C 退出。");
    eprintln!();

    let mut file = match std::fs::File::open(&log_path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("playdl video --watch: 无法打开日志: {e}");
            return 1;
        }
    };
    // Start at the end: only links captured from now on are downloaded.
    let mut pos = file.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = file.seek(SeekFrom::Start(pos));

    let mut seen: HashSet<String> = HashSet::new();
    let mut seq: u32 = 0;
    loop {
        std::thread::sleep(std::time::Duration::from_millis(1000));
        let len = match std::fs::metadata(&log_path) {
            Ok(m) => m.len(),
            Err(_) => continue,
        };
        if len < pos {
            // Truncated/rotated: restart from the beginning of the new file.
            pos = 0;
            let _ = file.seek(SeekFrom::Start(0));
        }
        if len == pos {
            continue;
        }
        let _ = file.seek(SeekFrom::Start(pos));
        let mut bytes = Vec::new();
        if file.read_to_end(&mut bytes).is_err() {
            continue;
        }
        pos = len;
        let text = String::from_utf8_lossy(&bytes);
        let mut last_title = String::from("视频号视频");
        for line in text.lines() {
            if let Some(t) = extract_channel_title(line) {
                last_title = t;
                continue;
            }
            let Some(url) = extract_channel_url(line) else {
                continue;
            };
            if !seen.insert(url.clone()) {
                continue;
            }
            seq += 1;
            let out = opts
                .output
                .clone()
                .unwrap_or_else(|| format!("{last_title}_{seq}.mp4"));
            eprintln!("playdl video: 捕获视频号视频 → {out}");
            let exe = std::env::current_exe().unwrap_or_else(|_| "playdl".into());
            match Command::new(&exe)
                .arg("-x")
                .arg("16")
                .arg("-o")
                .arg(&out)
                .arg(&url)
                .status()
            {
                Ok(st) if st.success() => eprintln!("playdl video: 完成 {out}"),
                Ok(st) => eprintln!("playdl video: 下载失败（退出码 {:?}）{out}", st.code()),
                Err(e) => eprintln!("playdl video: 无法启动下载: {e}"),
            }
        }
    }
}

/// The `playdl video` entry point. Returns a process exit code.
pub fn run(url_in: Option<&str>, opts: VideoOpts) -> i32 {
    // Watch mode: follow a wx_channel (微信视频号下载助手) log and download
    // every new signed Channels link it captures. The helper owns the
    // WeChat injection / decryption; PlayDL owns the accelerated download.
    if let Some(target) = &opts.watch {
        return watch_mode(target, &opts);
    }
    let Some(url_in) = url_in else {
        eprintln!("playdl video: 请提供视频链接，或使用 --watch 监听视频号日志。");
        return 2;
    };

    // Normalise share links that yt-dlp's extractors do not recognise:
    //   - Douyin "精选" pages  douyin.com/jingxuan?modal_id=<id>
    //     -> canonical       douyin.com/video/<id>
    let normalized = normalize_share_url(url_in);

    // WeChat Channels (视频号) page: try to extract the signed media URL from
    // the page first. Channels media URLs are self-signed and yt-dlp has no
    // extractor, but once we have the `finder.video.qq.com/...stodownload`
    // link the PlayDL engine can range-fetch it at full speed.
    let resolved_direct: Option<String> = if is_wechat_channels_page(&normalized) {
        eprintln!("playdl video: 检测到视频号页面，正在解析视频地址…");
        match fetch_page(&normalized).and_then(|h| extract_finder_url(&h)) {
            Some(direct) => {
                eprintln!("playdl video: 已从页面提取到视频直链，开始多线程下载");
                Some(direct)
            }
            None => {
                eprintln!();
                eprintln!("playdl video: 无法直接从视频号页面提取视频（该页面需要微信登录态）。");
                eprintln!("  解决办法：用「微信视频号下载助手」导出直链");
                eprintln!("  （形如 finder.video.qq.com/.../stodownload?... 的地址），");
                eprintln!("  然后粘贴给 PlayDL： playdl video \"<直链>\"");
                return 1;
            }
        }
    } else {
        None
    };
    let url = resolved_direct.as_deref().unwrap_or(&normalized);
    // Direct WeChat Channels (视频号) media URLs carry their own signature
    // (encfilekey/token/sign) and yt-dlp has no extractor for them, but the
    // signed URL is a plain HTTP(S) object PlayDL can range-fetch directly.
    // Forward those straight to the engine instead of yt-dlp.
    if is_direct_media_url(url) {
        eprintln!("playdl video: direct media URL detected — downloading with the PlayDL engine (multi-connection)");
        if opts.get_url {
            println!("{url}");
            return 0;
        }
        if opts.list_formats {
            eprintln!("playdl video: a direct media URL has a single format");
            return 0;
        }
        // Re-exec as a normal download so the full engine (parallel ranges,
        // resume, progress) does the work.
        let exe = std::env::current_exe().unwrap_or_else(|_| "playdl".into());
        let mut cmd = Command::new(&exe);
        cmd.arg("-x").arg("8");
        if let Some(out) = &opts.output {
            cmd.arg("-o").arg(out);
        }
        cmd.arg(url);
        return match cmd.status() {
            Ok(st) => st.code().unwrap_or(1),
            Err(e) => {
                eprintln!("playdl video: failed to start downloader: {e}");
                1
            }
        };
    }

    let yt = match find_ytdlp(opts.ytdlp.as_ref()) {
        Some(y) => y,
        None => {
            eprintln!(
                "playdl video: yt-dlp not found\n\
                 install it with:  python -m pip install yt-dlp\n\
                 or place yt-dlp.exe next to this binary"
            );
            return 1;
        }
    };

    let mut cmd = match &yt {
        YtDlp::Exe(p) => {
            if !p.exists() {
                eprintln!("playdl video: yt-dlp not found at {}", p.display());
                return 1;
            }
            let mut c = Command::new(p);
            // --newline: emit progress on its own line so a console/pipe can
            // follow it in real time instead of the carriage-return dance.
            c.arg("--no-warnings").arg("--progress").arg("--newline");
            // Sites like Bilibili/Douyin reject plain Python clients with
            // HTTP 412/403; present a real Chrome UA so extraction works.
            c.arg("--user-agent").arg(BROWSER_UA);
            // NOTE: no automatic `--cookies-from-browser` here. Modern
            // Chrome/Edge encrypt the cookie DB (DPAPI + app-bound keys) and
            // yt-dlp's decryption fails while the browser is running, which
            // aborts the whole download with "Failed to decrypt with DPAPI".
            // Users who need logged-in content pass --cookies <file> instead.
            c
        }
        YtDlp::PythonModule(py) => {
            let mut c = Command::new(py);
            c.arg("-m").arg("yt_dlp");
            c.arg("--no-warnings").arg("--progress").arg("--newline");
            c.arg("--user-agent").arg(BROWSER_UA);
            c
        }
    };

    if opts.list_formats {
        cmd.arg("--list-formats");
    } else if opts.get_url {
        cmd.arg("--get-url");
    }

    // Optional cookies file (e.g. `--cookies cookies.txt`) for sites that
    // gate content behind a login — Bilibili members-only, YouTube age
    // checks, etc. No automatic browser-cookie probing: decrypting a live
    // Chrome/Edge cookie DB fails with DPAPI errors and aborts the run.
    if let Some(cf) = &opts.cookies {
        if cf.exists() {
            cmd.arg("--cookies").arg(cf);
        } else {
            eprintln!("playdl video: cookies file not found: {}", cf.display());
            return 1;
        }
    }

    if let Some(fmt) = &opts.format {
        cmd.arg("-f").arg(fmt);
    } else if !opts.list_formats && !opts.get_url {
        // Prefer widely-compatible H.264 video + m4a audio (plays everywhere,
        // including Windows' built-in players). AV1/Opus is the fallback:
        // YouTube's best bitrate is AV1 these days, but many players cannot
        // decode it (audio-only playback or black frames), so only use it
        // when no H.264 option exists.
        cmd.args([
            "-f",
            "bv*[vcodec^=avc1]+ba[acodec^=mp4a]/bv*[vcodec^=avc1]+ba/b",
        ]);
        cmd.arg("--merge-output-format").arg("mp4");
        // Force the final container to .mp4 even when the best audio is Opus
        // (remux after merge so every player can open the file).
        cmd.arg("--remux-video").arg("mp4");
    }

    if opts.playlist {
        cmd.arg("--yes-playlist");
    } else {
        cmd.arg("--no-playlist");
    }

    if let Some(out) = &opts.output {
        cmd.arg("-o").arg(out);
    } else {
        cmd.arg("-o").arg("%(title)s.%(ext)s");
    }

    cmd.arg(url);

    match &yt {
        YtDlp::Exe(p) => eprintln!("playdl video: {} {}", p.display(), url),
        YtDlp::PythonModule(py) => eprintln!("playdl video: {} -m yt_dlp {}", py.display(), url),
    }
    let code = match cmd.status() {
        Ok(st) => st.code().unwrap_or(1),
        Err(e) => {
            eprintln!("playdl video: failed to run yt-dlp: {e}");
            1
        }
    };
    // When launched from the GUI into its own console (CREATE_NEW_CONSOLE)
    // the window closes on exit and the error scrolls out of sight. On
    // failure, hold the window open with a hint so the reason stays visible.
    if code != 0 {
        eprintln!();
        eprintln!("playdl video: 下载失败（退出码 {code}）。请检查上面的错误信息。");
        eprintln!("常见原因：网络不通、需要登录/会员、站点风控（B站 412）等。");
        eprintln!("按回车键关闭此窗口…");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    code
}

/// Options for [`run`].
pub struct VideoOpts {
    pub output: Option<String>,
    pub list_formats: bool,
    pub format: Option<String>,
    pub playlist: bool,
    pub get_url: bool,
    pub ytdlp: Option<PathBuf>,
    /// Optional Netscape-format cookies file for logged-in content.
    pub cookies: Option<PathBuf>,
    /// Watch a wx_channel log and auto-download new Channels media links.
    /// `"auto"` probes the usual install locations.
    pub watch: Option<String>,
}
