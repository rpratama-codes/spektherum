use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::render::ExportImageFormat;

pub const DEFAULT_WIDTH: u32 = 800;
pub const DEFAULT_HEIGHT: u32 = 600;
pub const DEFAULT_EXPORT_NAME_TEMPLATE: &str = "{stem}";

#[derive(Debug, Clone)]
pub struct Preferences {
    pub language: String,
    pub hide_full_path: bool,
    pub show_detailed_description: bool,
    pub window_width: u32,
    pub window_height: u32,
    /// Optional default directory for saved spectrogram images. Empty falls back to `~/Documents`.
    pub export_dir: String,
    /// Filename template (without extension) for saved spectrogram images.
    pub export_name_template: String,
    /// Default raster format for saved spectrogram images.
    pub export_format: ExportImageFormat,
    extra_sections: BTreeMap<String, BTreeMap<String, String>>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: String::new(),
            hide_full_path: true,
            show_detailed_description: true,
            window_width: DEFAULT_WIDTH,
            window_height: DEFAULT_HEIGHT,
            export_dir: String::new(),
            export_name_template: DEFAULT_EXPORT_NAME_TEMPLATE.to_string(),
            export_format: ExportImageFormat::Png,
            extra_sections: BTreeMap::new(),
        }
    }
}

/// Returns the user's Documents directory (`~/Documents`), falling back to home or `.`.
pub fn default_documents_dir() -> PathBuf {
    dirs::document_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Documents")))
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Expands a leading `~` or `~/` to the user's home directory.
pub fn expand_tilde_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from(trimmed));
    }
    if let Some(rest) = trimmed.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(trimmed)
}

/// Context values available for spectrogram export filename template substitution.
pub struct ExportNameContext<'a> {
    pub source_path: Option<&'a Path>,
    pub title_tag: Option<&'a str>,
    pub artist_tag: Option<&'a str>,
    pub album_tag: Option<&'a str>,
    pub palette: &'a str,
    pub width: u32,
    pub height: u32,
    pub fft_size: usize,
}

/// Renders a spectrogram export filename from `template` + `ctx`, sanitizes invalid
/// path characters, and ensures the file ends with `format.extension()`.
pub fn format_export_filename(
    template: &str,
    ctx: &ExportNameContext<'_>,
    format: ExportImageFormat,
) -> String {
    let filename = ctx
        .source_path
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Untitled");
    let stem = ctx
        .source_path
        .and_then(|p| p.file_stem())
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(filename);

    let title = ctx
        .title_tag
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(stem);
    let artist = ctx
        .artist_tag
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Unknown Artist");
    let album = ctx
        .album_tag
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Unknown Album");

    let effective_template = if template.trim().is_empty() {
        DEFAULT_EXPORT_NAME_TEMPLATE
    } else {
        template.trim()
    };

    let rendered = effective_template
        .replace("{stem}", stem)
        .replace("{filename}", filename)
        .replace("{title}", title)
        .replace("{artist}", artist)
        .replace("{album}", album)
        .replace("{palette}", ctx.palette)
        .replace("{width}", &ctx.width.to_string())
        .replace("{height}", &ctx.height.to_string())
        .replace("{fft}", &ctx.fft_size.to_string());

    ensure_export_extension(&sanitize_filename(&rendered), format)
}

/// Strips path separators and forbidden filename characters, falling back to `"spectrogram"`.
pub fn sanitize_filename(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | '\0' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            other => other,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "spectrogram".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Ensures `filename` ends with `.<format.extension()>`, replacing any existing known
/// export image extension instead of doubling it.
pub fn ensure_export_extension(filename: &str, format: ExportImageFormat) -> String {
    let trimmed = filename.trim();
    let base = trimmed
        .rsplit_once('.')
        .and_then(|(stem, ext)| {
            let lower = ext.to_ascii_lowercase();
            if matches!(lower.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp") && !stem.is_empty()
            {
                Some(stem)
            } else {
                None
            }
        })
        .unwrap_or(trimmed);

    let safe_base = sanitize_filename(base);
    format!("{safe_base}.{}", format.extension())
}

impl Preferences {
    /// Resolves the default directory for storing exported spectrogram images,
    /// falling back to the user's Documents folder (`~/Documents`).
    pub fn resolved_export_dir(&self) -> PathBuf {
        let trimmed = self.export_dir.trim();
        if !trimmed.is_empty() {
            expand_tilde_path(trimmed)
        } else {
            default_documents_dir()
        }
    }

    /// Returns `~/.config/spektherum/preferences` (respecting `XDG_CONFIG_HOME`).
    pub fn config_path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(dirs::config_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("spektherum").join("preferences")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let Ok(content) = fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::parse_ini(&content)
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&path, self.to_ini());
    }

    pub fn parse_ini(content: &str) -> Self {
        let mut prefs = Self::default();
        let mut section = String::new();

        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].trim().to_string();
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim();
                let val = v.trim();
                if section == "general" || section.is_empty() {
                    match key {
                        "language" => prefs.language = val.to_string(),
                        "hidepath" => prefs.hide_full_path = parse_bool(val),
                        "showdetails" => prefs.show_detailed_description = parse_bool(val),
                        "width" => {
                            if let Ok(w) = val.parse::<u32>()
                                && w >= 200
                            {
                                prefs.window_width = w;
                            }
                        }
                        "height" => {
                            if let Ok(h) = val.parse::<u32>()
                                && h >= 200
                            {
                                prefs.window_height = h;
                            }
                        }
                        "exportdir" => prefs.export_dir = val.to_string(),
                        "exportname" => {
                            if !val.is_empty() {
                                prefs.export_name_template = val.to_string();
                            }
                        }
                        "exportformat" => {
                            prefs.export_format = ExportImageFormat::from_str_lossy(val);
                        }
                        _ => {
                            prefs
                                .extra_sections
                                .entry(section.clone())
                                .or_default()
                                .insert(key.to_string(), val.to_string());
                        }
                    }
                } else {
                    prefs
                        .extra_sections
                        .entry(section.clone())
                        .or_default()
                        .insert(key.to_string(), val.to_string());
                }
            }
        }

        prefs
    }

    pub fn to_ini(&self) -> String {
        let mut out = String::new();
        out.push_str("[general]\n");
        if !self.language.is_empty() {
            out.push_str(&format!("language={}\n", self.language));
        }
        out.push_str(&format!(
            "hidepath={}\n",
            if self.hide_full_path { 1 } else { 0 }
        ));
        out.push_str(&format!(
            "showdetails={}\n",
            if self.show_detailed_description { 1 } else { 0 }
        ));
        if self.window_width != DEFAULT_WIDTH {
            out.push_str(&format!("width={}\n", self.window_width));
        }
        if self.window_height != DEFAULT_HEIGHT {
            out.push_str(&format!("height={}\n", self.window_height));
        }
        if !self.export_dir.trim().is_empty() {
            out.push_str(&format!("exportdir={}\n", self.export_dir.trim()));
        }
        if !self.export_name_template.trim().is_empty()
            && self.export_name_template.trim() != DEFAULT_EXPORT_NAME_TEMPLATE
        {
            out.push_str(&format!(
                "exportname={}\n",
                self.export_name_template.trim()
            ));
        }
        if self.export_format != ExportImageFormat::Png {
            out.push_str(&format!(
                "exportformat={}\n",
                self.export_format.config_value()
            ));
        }

        if let Some(extra_gen) = self.extra_sections.get("general") {
            for (k, v) in extra_gen {
                out.push_str(&format!("{k}={v}\n"));
            }
        }

        for (sec, map) in &self.extra_sections {
            if sec == "general" || sec.is_empty() {
                continue;
            }
            out.push_str(&format!("\n[{sec}]\n"));
            for (k, v) in map {
                out.push_str(&format!("{k}={v}\n"));
            }
        }

        out
    }
}

fn parse_bool(val: &str) -> bool {
    matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ini_roundtrip() {
        let ini = "[general]\nhidepath=1\nshowdetails=1\nwidth=960\nheight=600\n";
        let prefs = Preferences::parse_ini(ini);
        assert!(prefs.hide_full_path);
        assert!(prefs.show_detailed_description);
        assert_eq!(prefs.window_width, 960);
        assert_eq!(prefs.window_height, 600);

        let dumped = prefs.to_ini();
        let reparsed = Preferences::parse_ini(&dumped);
        assert_eq!(reparsed.hide_full_path, prefs.hide_full_path);
        assert_eq!(
            reparsed.show_detailed_description,
            prefs.show_detailed_description
        );
        assert_eq!(reparsed.window_width, prefs.window_width);
        assert_eq!(reparsed.window_height, prefs.window_height);
    }

    #[test]
    fn parses_comments_bool_variants_and_min_dimensions() {
        let ini = "\
# comment line
; another comment
[general]
language = en_US
hidepath = YES
showdetails = true
width = 100
height = 50
custom_key = custom_val

[extra]
foo = bar
";
        let prefs = Preferences::parse_ini(ini);
        assert_eq!(prefs.language, "en_US");
        assert!(prefs.hide_full_path);
        assert!(prefs.show_detailed_description);
        // Dimensions below 200 are ignored in favor of defaults
        assert_eq!(prefs.window_width, DEFAULT_WIDTH);
        assert_eq!(prefs.window_height, DEFAULT_HEIGHT);

        // Unknown keys and sections are preserved on serialization
        let dumped = prefs.to_ini();
        assert!(dumped.contains("language=en_US"));
        assert!(dumped.contains("custom_key=custom_val"));
        assert!(dumped.contains("[extra]\nfoo=bar"));
    }

    #[test]
    fn parse_bool_handles_truthy_and_falsy() {
        assert!(parse_bool("1"));
        assert!(parse_bool("true"));
        assert!(parse_bool("TRUE"));
        assert!(parse_bool("yes"));
        assert!(!parse_bool("0"));
        assert!(!parse_bool("false"));
        assert!(!parse_bool("no"));
        assert!(!parse_bool(""));
    }

    #[test]
    fn export_preferences_roundtrip_and_fallback_to_documents() {
        let defaults = Preferences::default();
        assert!(defaults.hide_full_path);
        assert!(defaults.show_detailed_description);
        assert_eq!(defaults.window_width, 800);
        assert_eq!(defaults.window_height, 600);
        assert_eq!(defaults.resolved_export_dir(), default_documents_dir());

        let disabled = Preferences::parse_ini("[general]\nhidepath=0\nshowdetails=0\n");
        assert!(!disabled.hide_full_path);
        assert!(!disabled.show_detailed_description);

        let ini = "[general]\nexportdir=/tmp/spectrograms\nexportname={artist} - {title}_{width}x{height}\nexportformat=webp\n";
        let parsed = Preferences::parse_ini(ini);
        assert_eq!(parsed.export_dir, "/tmp/spectrograms");
        assert_eq!(
            parsed.resolved_export_dir(),
            PathBuf::from("/tmp/spectrograms")
        );
        assert_eq!(
            parsed.export_name_template,
            "{artist} - {title}_{width}x{height}"
        );
        assert_eq!(parsed.export_format, ExportImageFormat::Webp);

        let dumped = parsed.to_ini();
        let reparsed = Preferences::parse_ini(&dumped);
        assert_eq!(reparsed.export_dir, parsed.export_dir);
        assert_eq!(reparsed.export_name_template, parsed.export_name_template);
        assert_eq!(reparsed.export_format, parsed.export_format);
    }

    #[test]
    fn format_export_filename_substitutes_sanitizes_and_switches_extension() {
        let path = PathBuf::from("/music/01 - Demo Track.flac");
        let ctx = ExportNameContext {
            source_path: Some(&path),
            title_tag: Some("Song: Part 1/2"),
            artist_tag: Some("The Band"),
            album_tag: Some("Live Album"),
            palette: "Spectrum",
            width: 1920,
            height: 1080,
            fft_size: 2048,
        };

        assert_eq!(
            format_export_filename("{stem}", &ctx, ExportImageFormat::Png),
            "01 - Demo Track.png"
        );
        assert_eq!(
            format_export_filename(
                "{artist} - {title} ({width}x{height})",
                &ctx,
                ExportImageFormat::Jpeg
            ),
            "The Band - Song_ Part 1_2 (1920x1080).jpg"
        );
        assert_eq!(
            ensure_export_extension("01 - Demo Track.png", ExportImageFormat::Webp),
            "01 - Demo Track.webp"
        );
        assert_eq!(
            ensure_export_extension("01 - Demo Track.flac", ExportImageFormat::Png),
            "01 - Demo Track.flac.png"
        );
    }
}
