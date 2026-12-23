//! User settings, stored as `key=value` lines in `~/.config/image-compare/settings`
//! or `%APPDATA%\image-compare\settings`.

use std::{env, fs, io, path::PathBuf};

pub const ORIGINALS: usize = 0;
pub const EDITS: usize = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// The folders with [`ORIGINALS`] and [`EDITS`].
    pub folders: [Option<PathBuf>; 2],
    /// Number of images side by side, 2 or 3.
    pub panels: usize,
    /// Leading characters that make two names belong together; 0 turns the rule off.
    pub prefix_len: usize,
    /// Minimum confidence (0-100) for showing a match automatically.
    pub min_score: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self { folders: [None, None], panels: 2, prefix_len: 8, min_score: 50 }
    }
}

impl Settings {
    pub fn load() -> Self {
        file()
            .and_then(|file| fs::read_to_string(file).ok())
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        let file = file().ok_or(io::ErrorKind::NotFound)?;
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(file, self.serialize())
    }

    /// Unknown keys and invalid values are ignored in favour of the defaults.
    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match key {
                "originals" => settings.folders[ORIGINALS] = Some(value.into()),
                "edits" => settings.folders[EDITS] = Some(value.into()),
                "panels" if value == "3" => settings.panels = 3,
                "prefix_len" => {
                    settings.prefix_len =
                        value.parse().map_or(settings.prefix_len, |n: usize| n.min(64));
                }
                "min_score" => {
                    settings.min_score =
                        value.parse().map_or(settings.min_score, |n: u8| n.min(100));
                }
                _ => {}
            }
        }
        settings
    }

    fn serialize(&self) -> String {
        let mut text = format!(
            "panels={}\nprefix_len={}\nmin_score={}\n",
            self.panels, self.prefix_len, self.min_score
        );
        for (key, folder) in ["originals", "edits"].iter().zip(&self.folders) {
            if let Some(folder) = folder {
                text += &format!("{key}={}\n", folder.display());
            }
        }
        text
    }
}

fn file() -> Option<PathBuf> {
    let config = env::var_os(if cfg!(windows) { "APPDATA" } else { "XDG_CONFIG_HOME" })
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(env::home_dir()?.join(".config")))?;
    Some(config.join("image-compare/settings"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let settings = Settings {
            folders: [Some("/photos/a = b/original".into()), None],
            panels: 3,
            prefix_len: 0,
            min_score: 75,
        };
        assert_eq!(Settings::parse(&settings.serialize()), settings);
    }

    #[test]
    fn invalid_values_fall_back_to_defaults() {
        let text = "panels=7\nprefix_len=-3\nmin_score=abc\nunknown=1\ngarbage\n";
        assert_eq!(Settings::parse(text), Settings::default());
        assert_eq!(Settings::parse("min_score=200").min_score, 100);
    }
}
