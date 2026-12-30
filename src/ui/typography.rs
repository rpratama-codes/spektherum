use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use iced::widget::text;
use iced::widget::text::{IntoFragment, LineHeight, Text};
use iced::{Color, Font, font};

/// Semantic font sizes (in logical pixels) for Spektherum's UI hierarchy.
pub const SIZE_TITLE: f32 = 18.0;
pub const SIZE_HEADING: f32 = 13.5;
pub const SIZE_SUBHEADING: f32 = 12.0;
pub const SIZE_PARAGRAPH: f32 = 12.5;
pub const SIZE_CONTROL: f32 = 12.5;
pub const SIZE_MENU: f32 = 12.0;
pub const SIZE_INPUT: f32 = 12.0;
pub const SIZE_COMPACT_INPUT: f32 = 11.5;
pub const SIZE_LABEL: f32 = 11.5;
pub const SIZE_GROUP: f32 = 11.0;
pub const SIZE_MONO: f32 = 11.5;
pub const SIZE_CAPTION: f32 = 11.0;
pub const SIZE_BADGE: f32 = 10.5;

/// Semantic line heights distinguishing headings, UI controls, and multi-line paragraphs.
pub const LINE_HEIGHT_HEADING: LineHeight = LineHeight::Relative(1.25);
pub const LINE_HEIGHT_UI: LineHeight = LineHeight::Relative(1.3);
pub const LINE_HEIGHT_PARAGRAPH: LineHeight = LineHeight::Relative(1.45);

/// Semantic text color palette for the dark theme.
pub const COLOR_TITLE: Color = Color::from_rgb(0.96, 0.97, 0.99);
pub const COLOR_PRIMARY: Color = Color::from_rgb(0.90, 0.92, 0.95);
pub const COLOR_HEADING: Color = Color::from_rgb(0.86, 0.89, 0.94);
pub const COLOR_PARAGRAPH: Color = Color::from_rgb(0.78, 0.81, 0.86);
pub const COLOR_LABEL: Color = Color::from_rgb(0.70, 0.74, 0.80);
pub const COLOR_MUTED: Color = Color::from_rgb(0.56, 0.60, 0.66);
pub const COLOR_SUBTLE: Color = Color::from_rgb(0.48, 0.52, 0.58);
pub const COLOR_DISABLED: Color = Color::from_rgb(0.44, 0.47, 0.53);
pub const COLOR_GROUP: Color = Color::from_rgb(0.56, 0.67, 0.82);
pub const COLOR_ACCENT: Color = Color::from_rgb(0.68, 0.82, 0.96);
pub const COLOR_WARNING: Color = Color::from_rgb(0.96, 0.78, 0.36);
pub const COLOR_WARNING_BODY: Color = Color::from_rgb(0.90, 0.86, 0.78);
pub const COLOR_ERROR: Color = Color::from_rgb(0.94, 0.46, 0.45);

static OS_UI_FAMILY: OnceLock<Option<&'static str>> = OnceLock::new();
static OS_MONO_FAMILY: OnceLock<Option<&'static str>> = OnceLock::new();

fn leak_family(name: String) -> &'static str {
    Box::leak(name.into_boxed_str())
}

/// Returns the resolved OS UI sans-serif font family name (cached for the process lifetime).
pub fn os_ui_font_family() -> Option<&'static str> {
    *OS_UI_FAMILY.get_or_init(|| detect_os_ui_font_family().map(leak_family))
}

/// Returns the resolved OS monospace font family name (cached for the process lifetime).
pub fn os_mono_font_family() -> Option<&'static str> {
    *OS_MONO_FAMILY.get_or_init(|| detect_os_mono_font_family().map(leak_family))
}

fn ui_family() -> font::Family {
    match os_ui_font_family() {
        Some(name) => font::Family::Name(name),
        None => font::Family::SansSerif,
    }
}

fn mono_family() -> font::Family {
    match os_mono_font_family() {
        Some(name) => font::Family::Name(name),
        None => font::Family::Monospace,
    }
}

/// Regular OS theme UI font (also installed as Iced's `default_font`).
pub fn font_regular() -> Font {
    Font {
        family: ui_family(),
        weight: font::Weight::Normal,
        ..Font::DEFAULT
    }
}

/// Medium-weight OS theme UI font for field labels and subtle emphasis.
pub fn font_medium() -> Font {
    Font {
        family: ui_family(),
        weight: font::Weight::Medium,
        ..Font::DEFAULT
    }
}

/// Semibold OS theme UI font for section headings and panel headers.
pub fn font_semibold() -> Font {
    Font {
        family: ui_family(),
        weight: font::Weight::Semibold,
        ..Font::DEFAULT
    }
}

/// Bold OS theme UI font for top-level dialog/spectrogram titles.
pub fn font_bold() -> Font {
    Font {
        family: ui_family(),
        weight: font::Weight::Bold,
        ..Font::DEFAULT
    }
}

/// OS theme monospace font for shortcuts, paths, and numeric readouts.
pub fn font_mono() -> Font {
    Font {
        family: mono_family(),
        weight: font::Weight::Normal,
        ..Font::DEFAULT
    }
}

/// Primary dialog or view title (`H1`: 18px Bold).
pub fn dialog_title<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    text(content)
        .size(SIZE_TITLE)
        .font(font_bold())
        .line_height(LINE_HEIGHT_HEADING)
        .color(COLOR_TITLE)
}

/// Section heading inside a dialog or panel (`H2`: 13.5px Semibold).
pub fn section_heading<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    text(content)
        .size(SIZE_HEADING)
        .font(font_semibold())
        .line_height(LINE_HEIGHT_HEADING)
        .color(COLOR_HEADING)
}

/// Panel bar title or dialog subtitle (`H3`: 12px Semibold).
pub fn panel_heading<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    text(content)
        .size(SIZE_SUBHEADING)
        .font(font_semibold())
        .line_height(LINE_HEIGHT_HEADING)
        .color(COLOR_HEADING)
}

/// Column or menu group heading (`H4`: 11px Semibold accent-muted).
pub fn group_heading<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    text(content)
        .size(SIZE_GROUP)
        .font(font_semibold())
        .line_height(LINE_HEIGHT_HEADING)
        .color(COLOR_GROUP)
}

/// Multi-line descriptive paragraph with relaxed `1.45` line height.
pub fn paragraph<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    text(content)
        .size(SIZE_PARAGRAPH)
        .font(font_regular())
        .line_height(LINE_HEIGHT_PARAGRAPH)
        .color(COLOR_PARAGRAPH)
}

/// Form field label (`11.5px` Medium).
pub fn field_label<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    text(content)
        .size(SIZE_LABEL)
        .font(font_medium())
        .line_height(LINE_HEIGHT_UI)
        .color(COLOR_LABEL)
}

/// Muted caption or helper text (`11px` Regular).
pub fn caption<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    text(content)
        .size(SIZE_CAPTION)
        .font(font_regular())
        .line_height(LINE_HEIGHT_UI)
        .color(COLOR_MUTED)
}

/// Monospace block text (`11.5px` OS mono, relaxed line height for shortcuts/paths).
pub fn mono_text<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    text(content)
        .size(SIZE_MONO)
        .font(font_mono())
        .line_height(LINE_HEIGHT_PARAGRAPH)
        .color(COLOR_PRIMARY)
}

/// Parses a Pango/GTK font description such as `'Ubuntu Sans 11'`, `"Cantarell Bold 10.5"`,
/// or `"Noto Sans, 10"` into its clean font family name.
pub fn parse_pango_font_family(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches(|c| c == '\'' || c == '"').trim();
    if trimmed.is_empty() {
        return None;
    }

    // Handle comma-separated Pango descriptions like "Inter, 11".
    let before_comma = trimmed.split(',').next().unwrap_or(trimmed).trim();
    let mut tokens: Vec<&str> = before_comma.split_whitespace().collect();

    // Strip trailing font size (e.g. "11", "10.5", "11px", "10pt").
    while let Some(last) = tokens.last() {
        let num_part = last
            .trim_end_matches("px")
            .trim_end_matches("pt")
            .trim_end_matches(',');
        if !num_part.is_empty() && num_part.parse::<f32>().is_ok() {
            tokens.pop();
        } else {
            break;
        }
    }

    // Strip trailing Pango style/weight/stretch keywords.
    const STYLE_KEYWORDS: &[&str] = &[
        "thin",
        "ultralight",
        "extralight",
        "light",
        "semilight",
        "book",
        "regular",
        "normal",
        "medium",
        "semibold",
        "demibold",
        "bold",
        "ultrabold",
        "extrabold",
        "heavy",
        "black",
        "italic",
        "oblique",
        "condensed",
        "semicondensed",
        "expanded",
        "semiexpanded",
    ];
    while tokens.len() > 1
        && let Some(last) = tokens.last()
        && STYLE_KEYWORDS.contains(&last.to_ascii_lowercase().as_str())
    {
        tokens.pop();
    }

    let family = tokens.join(" ");
    if family.is_empty() {
        None
    } else {
        Some(family)
    }
}

/// Parses a KDE `kdeglobals` font entry such as `"Noto Sans,10,-1,5,400,..."`.
pub fn parse_kde_font_family(raw: &str) -> Option<String> {
    let family = raw.split(',').next()?.trim();
    if family.is_empty() {
        None
    } else {
        Some(family.to_string())
    }
}

fn config_base_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(dirs::config_dir)
}

fn read_gsettings_font(key: &str) -> Option<String> {
    let out = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", key])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_pango_font_family(&String::from_utf8_lossy(&out.stdout))
}

fn read_gtk_ini_font() -> Option<String> {
    let base = config_base_dir()?;
    for sub in ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"] {
        let Ok(content) = fs::read_to_string(base.join(sub)) else {
            continue;
        };
        for line in content.lines() {
            let trimmed = line.trim();
            if let Some((k, v)) = trimmed.split_once('=')
                && k.trim().eq_ignore_ascii_case("gtk-font-name")
                && let Some(family) = parse_pango_font_family(v)
            {
                return Some(family);
            }
        }
    }
    None
}

fn read_kde_font(key: &str) -> Option<String> {
    let path = config_base_dir()?.join("kdeglobals");
    let content = fs::read_to_string(path).ok()?;
    let mut in_general = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_general = trimmed.eq_ignore_ascii_case("[General]");
            continue;
        }
        if in_general
            && let Some((k, v)) = trimmed.split_once('=')
            && k.trim() == key
        {
            return parse_kde_font_family(v);
        }
    }
    None
}

fn read_fc_match_family(pattern: &str) -> Option<String> {
    let out = Command::new("fc-match")
        .args([pattern, "--format=%{family[0]}"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let family = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if family.is_empty() {
        None
    } else {
        Some(family)
    }
}

fn is_kde_desktop() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .map(|v| v.to_ascii_lowercase().contains("kde"))
        .unwrap_or(false)
}

fn is_gnome_like_desktop() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .map(|v| {
            let lower = v.to_ascii_lowercase();
            lower.contains("gnome")
                || lower.contains("unity")
                || lower.contains("cinnamon")
                || lower.contains("pantheon")
                || lower.contains("budgie")
        })
        .unwrap_or(false)
}

/// Detects the current OS desktop UI theme font family across GNOME, GTK, KDE, and fontconfig.
/// Avoids spawning `gsettings` on non-GNOME desktops (e.g. KDE/wlroots) to keep startup fast.
pub fn detect_os_ui_font_family() -> Option<String> {
    if is_kde_desktop() {
        return read_kde_font("font")
            .or_else(read_gtk_ini_font)
            .or_else(|| read_fc_match_family("sans-serif"));
    }
    if is_gnome_like_desktop() {
        return read_gsettings_font("font-name")
            .or_else(read_gtk_ini_font)
            .or_else(|| read_fc_match_family("sans-serif"));
    }
    read_gtk_ini_font()
        .or_else(|| read_kde_font("font"))
        .or_else(|| read_gsettings_font("font-name"))
        .or_else(|| read_fc_match_family("sans-serif"))
}

/// Detects the current OS desktop monospace theme font family across GNOME, KDE, and fontconfig.
pub fn detect_os_mono_font_family() -> Option<String> {
    if is_kde_desktop() {
        return read_kde_font("fixed").or_else(|| read_fc_match_family("monospace"));
    }
    if is_gnome_like_desktop() {
        return read_gsettings_font("monospace-font-name")
            .or_else(|| read_fc_match_family("monospace"));
    }
    read_kde_font("fixed")
        .or_else(|| read_gsettings_font("monospace-font-name"))
        .or_else(|| read_fc_match_family("monospace"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pango_and_kde_font_descriptions() {
        assert_eq!(
            parse_pango_font_family("'Ubuntu Sans 11'"),
            Some("Ubuntu Sans".to_string())
        );
        assert_eq!(
            parse_pango_font_family("\"Cantarell Bold 10.5\""),
            Some("Cantarell".to_string())
        );
        assert_eq!(
            parse_pango_font_family("Inter Medium 10pt"),
            Some("Inter".to_string())
        );
        assert_eq!(
            parse_pango_font_family("Noto Sans, 11"),
            Some("Noto Sans".to_string())
        );
        assert_eq!(parse_pango_font_family("   "), None);

        assert_eq!(
            parse_kde_font_family("Noto Sans,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"),
            Some("Noto Sans".to_string())
        );
        assert_eq!(parse_kde_font_family(""), None);
    }

    #[test]
    fn typography_scale_preserves_visual_hierarchy() {
        const {
            assert!(SIZE_TITLE > SIZE_HEADING);
            assert!(SIZE_HEADING > SIZE_SUBHEADING);
            assert!(SIZE_PARAGRAPH >= SIZE_LABEL);
            assert!(SIZE_LABEL >= SIZE_CAPTION);
        }

        // Verify font constructors resolve cleanly using the current OS theme font.
        let regular = font_regular();
        let bold = font_bold();
        let mono = font_mono();
        assert_eq!(regular.family, bold.family);
        assert_eq!(bold.weight, font::Weight::Bold);
        assert_eq!(mono.weight, font::Weight::Normal);
    }
}
