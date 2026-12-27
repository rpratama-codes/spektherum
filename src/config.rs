use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

pub const DEFAULT_WIDTH: u32 = 640;
pub const DEFAULT_HEIGHT: u32 = 480;

#[derive(Debug, Clone)]
pub struct Preferences {
    pub language: String,
    pub hide_full_path: bool,
    pub show_detailed_description: bool,
    pub window_width: u32,
    pub window_height: u32,
    extra_sections: BTreeMap<String, BTreeMap<String, String>>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: String::new(),
            hide_full_path: false,
            show_detailed_description: false,
            window_width: DEFAULT_WIDTH,
            window_height: DEFAULT_HEIGHT,
            extra_sections: BTreeMap::new(),
        }
    }
}

impl Preferences {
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
}
