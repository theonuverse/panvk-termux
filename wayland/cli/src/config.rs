//! The one config file, `~/.config/termux-wayland/config` (`key=value` lines, `#` comments). The command line, the text UI and the Android app all
//! read it, so there is one place for the few options. Every key has a default, so a missing file means "works without setup".

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// the desktop session `termux-wayland start` and the autostart bring up ("none" = only the compositor)
    pub session: String,
    /// opening the Termux:Wayland app starts the session by itself
    pub autostart: bool,
    /// GPU acceleration for programs (Vulkan driver, Zink OpenGL, zero-copy)
    pub gpu: bool,
    /// "trackpad" (a pointer on the screen), "direct" (touch is the pointer) or "auto"
    pub touch: String,
    /// "auto" or a percentage like 150
    pub scale: String,
    /// the compositor draws a default wallpaper (a gradient) behind the windows
    /// "on" (the built-in one), "off", or the path of a png / jpeg
    pub wallpaper: String,
    /// the floating menu button in the app
    pub menu: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { session: "xfce".into(), autostart: true, gpu: true, touch: "trackpad".into(), scale: "auto".into(), wallpaper: "on".into(), menu: true }
    }
}

pub const KEYS: &[&str] = &["session", "autostart", "gpu", "touch", "scale", "wallpaper", "menu"];

fn on_off(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" | "1" => Some(true),
        "off" | "false" | "no" | "0" => Some(false),
        _ => None,
    }
}

impl Config {
    pub fn path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
        let base = std::env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| format!("{home}/.config"));
        PathBuf::from(base).join("termux-wayland/config")
    }

    pub fn load() -> Config {
        std::fs::read_to_string(Self::path()).map(|t| Config::parse(&t)).unwrap_or_default()
    }

    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let _ = c.set(k.trim(), v.trim());
            }
        }
        c
    }

    /// Sets a key from text; the error says what is wrong.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        match key {
            "session" => {
                if value.is_empty() || value.contains(char::is_whitespace) && !value.starts_with("custom:") {
                    return Err("session is a name like xfce, plasma, none".into());
                }
                self.session = value.into();
            }
            "autostart" => self.autostart = on_off(value).ok_or("autostart is on or off")?,
            "gpu" => self.gpu = on_off(value).ok_or("gpu is on or off")?,
            "menu" => self.menu = on_off(value).ok_or("menu is on or off")?,
            "wallpaper" => {
                if value != "on" && value != "off" && !std::path::Path::new(value).is_file() {
                    return Err("wallpaper is on, off, or the path of an image file (png or jpeg) that exists".into());
                }
                self.wallpaper = value.into();
            }
            "touch" => match value {
                "trackpad" | "direct" | "auto" => self.touch = value.into(),
                _ => return Err("touch is trackpad, direct or auto".into()),
            },
            "scale" => {
                if value != "auto" && !value.parse::<u32>().map(|p| (100..=400).contains(&p)).unwrap_or(false) {
                    return Err("scale is auto or a percentage from 100 to 400".into());
                }
                self.scale = value.into();
            }
            _ => return Err(format!("unknown key {key:?} (keys: {})", KEYS.join(", "))),
        }
        Ok(())
    }

    pub fn get(&self, key: &str) -> Option<String> {
        Some(match key {
            "session" => self.session.clone(),
            "autostart" => if self.autostart { "on" } else { "off" }.into(),
            "gpu" => if self.gpu { "on" } else { "off" }.into(),
            "menu" => if self.menu { "on" } else { "off" }.into(),
            "wallpaper" => self.wallpaper.clone(),
            "touch" => self.touch.clone(),
            "scale" => self.scale.clone(),
            _ => return None,
        })
    }

    pub fn to_text(&self) -> String {
        let mut s = String::from("# termux-wayland: change with `termux-wayland config set <key> <value>` or in the text UI\n");
        for k in KEYS {
            s.push_str(&format!("{k}={}\n", self.get(k).unwrap()));
        }
        s
    }

    pub fn save(&self) -> std::io::Result<()> {
        let p = Self::path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(p, self.to_text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_need_no_file() {
        let c = Config::parse("");
        assert_eq!(c, Config::default());
        assert!(c.autostart && c.gpu);
        assert_eq!(c.session, "xfce");
    }

    #[test]
    fn a_file_overrides_defaults_and_ignores_comments_and_junk() {
        let c = Config::parse("# hi\nsession = plasma\nautostart=off\n\nbogus line\ntouch=direct\nscale=150\n");
        assert_eq!((c.session.as_str(), c.autostart, c.touch.as_str(), c.scale.as_str()), ("plasma", false, "direct", "150"));
    }

    #[test]
    fn bad_values_are_refused_with_a_reason() {
        let mut c = Config::default();
        assert!(c.set("autostart", "maybe").unwrap_err().contains("on or off"));
        assert!(c.set("scale", "50").is_err());
        assert!(c.set("scale", "auto").is_ok());
        assert!(c.set("nope", "1").unwrap_err().contains("keys:"));
        assert_eq!(c, Config::default(), "a refused value changes nothing");
    }

    #[test]
    fn text_round_trips() {
        let mut c = Config::default();
        c.set("session", "sway").unwrap();
        c.set("gpu", "off").unwrap();
        assert_eq!(Config::parse(&c.to_text()), c);
    }
}
