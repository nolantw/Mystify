//! Spicetify extension discovery, static compatibility analysis, and safe read-only
//! Spotify Web API allowlist for `Spicetify.CosmosAsync.get(...)`.
use super::{Meta, LARGEST};
use std::path::{Path, PathBuf};

/// How well a Spicetify `.js` script fits Mystify's native JS runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompatLevel {
    /// Uses only APIs Mystify natively provides (Player, Queue, Menus, Topbar/Playbar,
    /// PopupModal, LocalStorage, Playlists/Library, read-only CosmosAsync, etc.).
    Compatible,
    /// Mixes supported APIs with a few optional/web-oriented hooks that may behave differently.
    Partial,
    /// Directly manipulates Spotify's browser DOM or React tree (cannot run natively).
    WebDomOnly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompatReport {
    pub level: CompatLevel,
    pub reasons: Vec<&'static str>,
    pub uses_spotify_api: bool,
}

#[derive(Clone, Debug)]
pub struct SpicetifyItem {
    pub file: String,
    pub path: PathBuf,
    pub name: String,
    pub description: String,
    pub report: CompatReport,
}

/// Standard Spicetify Extensions directory on Windows, macOS, and Linux.
pub fn spicetify_extensions_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let p = PathBuf::from(appdata).join("spicetify").join("Extensions");
            if p.is_dir() {
                return Some(p);
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let p = PathBuf::from(local).join("spicetify").join("Extensions");
            if p.is_dir() {
                return Some(p);
            }
        }
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("spicetify").join("Extensions"))
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            let p = PathBuf::from(xdg).join("spicetify").join("Extensions");
            if p.is_dir() {
                return Some(p);
            }
        }
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config").join("spicetify").join("Extensions"))
    }
}

/// Strips single-line (`//`) and block (`/* ... */`) comments so comment docs don't trigger
/// false-positive DOM/React detections when scanning Spicetify extensions.
fn strip_js_comments(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let bytes = code.as_bytes();
    let mut i = 0;
    let mut in_str: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_str {
            out.push(b as char);
            if b == b'\\' && i + 1 < bytes.len() {
                i += 1;
                out.push(bytes[i] as char);
            } else if b == q {
                in_str = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' || b == b'`' {
            in_str = Some(b);
            out.push(b as char);
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            out.push(' ');
            continue;
        }
        out.push(b as char);
        i += 1;
    }
    out
}

/// Statically analyzes a Spicetify `.js` script to report whether it can run natively in Mystify.
pub fn analyze_spicetify_script(code: &str) -> CompatReport {
    let body = strip_js_comments(code);
    let mut hard: Vec<&'static str> = Vec::new();
    let mut soft: Vec<&'static str> = Vec::new();

    let add = |list: &mut Vec<&'static str>, reason: &'static str| {
        if !list.contains(&reason) {
            list.push(reason);
        }
    };

    if [
        "document.querySelector",
        "document.getElementById",
        "document.getElementsBy",
        "document.createElement",
        "document.body",
        "document.head",
        "MutationObserver",
        "customElements",
        "HTMLElement",
        ".shadowRoot",
    ]
    .iter()
    .any(|n| body.contains(n))
    {
        add(&mut hard, "Manipulates browser DOM (document.*)");
    }

    if ["Spicetify.React", "Spicetify.ReactDOM", "React.createElement", "ReactDOM.render"]
        .iter()
        .any(|n| body.contains(n))
    {
        add(&mut hard, "Uses React / ReactDOM UI components");
    }

    if ["Spicetify.GraphQL", "Spicetify.Tippy", "Spicetify.ReactHook", "Spicetify.ReactQuery"]
        .iter()
        .any(|n| body.contains(n))
    {
        add(&mut hard, "Uses Spotify web-client internals (GraphQL/Tippy)");
    }

    if ["sp://", "CosmosAsync.post(", "CosmosAsync.put(", "CosmosAsync.del(", "CosmosAsync.patch("]
        .iter()
        .any(|n| body.contains(n))
    {
        add(&mut soft, "Uses internal sp:// or write CosmosAsync calls");
    }

    if ["window.addEventListener", "Spicetify.Locale", "Spicetify.Snackbar", "Spicetify.getAudioData"]
        .iter()
        .any(|n| body.contains(n))
    {
        add(&mut soft, "Uses optional web-client helper hooks");
    }

    let uses_spotify_api = body.contains("api.spotify.com/v1/");

    let (level, reasons) = if !hard.is_empty() {
        (CompatLevel::WebDomOnly, hard)
    } else if !soft.is_empty() {
        (CompatLevel::Partial, soft)
    } else {
        (CompatLevel::Compatible, Vec::new())
    };

    CompatReport {
        level,
        reasons,
        uses_spotify_api,
    }
}

/// Scans a Spicetify `Extensions` folder and returns analyzed `.js` entries sorted by compatibility
/// (Compatible first, then Partial, then WebDomOnly) and name.
pub fn scan_spicetify_folder(dir: &Path) -> Vec<SpicetifyItem> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_js = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("js"));
        if !is_js {
            continue;
        }
        let Ok(meta_fs) = entry.metadata() else { continue };
        if meta_fs.len() > LARGEST {
            continue;
        }
        let Some(file) = path.file_name().and_then(|n| n.to_str()).map(String::from) else {
            continue;
        };
        let Ok(code) = std::fs::read_to_string(&path) else {
            continue;
        };
        let meta = Meta::parse(&file, &code);
        let report = analyze_spicetify_script(&code);
        out.push(SpicetifyItem {
            file,
            path,
            name: meta.name,
            description: meta.description,
            report,
        });
    }
    out.sort_by(|a, b| {
        let rank = |lvl: CompatLevel| match lvl {
            CompatLevel::Compatible => 0u8,
            CompatLevel::Partial => 1,
            CompatLevel::WebDomOnly => 2,
        };
        rank(a.report.level)
            .cmp(&rank(b.report.level))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

/// Validates and normalizes a read-only `https://api.spotify.com/v1/...` URL for the safe
/// `Spicetify.CosmosAsync.get(...)` host bridge.
///
/// Only strictly allowlisted music/catalog/listening GET endpoints are permitted. Private account
/// endpoints (`/v1/me`, tokens, settings, playback control) and path traversal are rejected.
pub fn is_safe_spotify_get_path(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.len() > 512 || trimmed.bytes().any(|b| b < 0x20 || b == 0x7f || b == b' ') {
        return None;
    }
    let rest = trimmed.strip_prefix("https://api.spotify.com")?;
    let (path, _query) = rest.split_once('?').unwrap_or((rest, ""));
    if path.contains("..") || path.contains("//") || path.contains('\\') || path.contains('%') {
        return None;
    }
    let allowed = matches!(
        path,
        "/v1/me/top/tracks"
            | "/v1/me/top/artists"
            | "/v1/me/player/recently-played"
            | "/v1/tracks"
            | "/v1/artists"
            | "/v1/albums"
            | "/v1/search"
            | "/v1/recommendations"
            | "/v1/audio-features"
    ) || [
        "/v1/tracks/",
        "/v1/artists/",
        "/v1/albums/",
        "/v1/playlists/",
        "/v1/audio-features/",
    ]
    .iter()
    .any(|prefix| path.starts_with(prefix) && path.len() > prefix.len());

    allowed.then(|| trimmed.to_owned())
}
