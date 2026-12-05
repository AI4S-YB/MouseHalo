//! Portable settings stored next to the executable, without external crates.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const FILE_NAME: &str = "MouseHalo.ini";
static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub diameter: u32,
    pub opacity: u32,
    /// An RGB color, encoded as 0xRRGGBB.
    pub color: u32,
    pub ring_enabled: bool,
    pub click_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            diameter: 48,
            opacity: 100,
            color: 0xFFD84D,
            ring_enabled: true,
            click_enabled: true,
        }
    }
}

impl Settings {
    /// Missing, unreadable, or non-UTF-8 configuration uses the defaults.
    pub fn load() -> Self {
        settings_path()
            .ok()
            .and_then(|path| fs::read_to_string(path).ok())
            .map_or_else(Self::default, |text| Self::parse(&text))
    }

    /// Unknown keys and malformed values are ignored; the last valid value wins.
    /// Signed or arbitrarily large integer values are clamped without overflow.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key.trim() {
                "diameter" => {
                    if let Some(value) = bounded_integer(value, 24, 96) {
                        settings.diameter = value;
                    }
                }
                "opacity" => {
                    if let Some(value) = bounded_integer(value, 20, 100) {
                        settings.opacity = value;
                    }
                }
                "color" => {
                    let value = value.trim();
                    if let Some(digits) = value.strip_prefix('#') {
                        if digits.len() == 6
                            && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
                        {
                            settings.color = u32::from_str_radix(digits, 16).unwrap();
                        }
                    }
                }
                "ring_enabled" => {
                    if let Ok(enabled) = value.trim().parse::<bool>() {
                        settings.ring_enabled = enabled;
                    }
                }
                "click_enabled" => {
                    if let Ok(enabled) = value.trim().parse::<bool>() {
                        settings.click_enabled = enabled;
                    }
                }
                _ => {}
            }
        }
        settings
    }

    /// The final pulse diameter is three times the configured ring diameter.
    pub fn pulse_diameter(self) -> u32 {
        self.diameter.clamp(24, 96) * 3
    }

    pub fn any_enabled(self) -> bool {
        self.ring_enabled || self.click_enabled
    }

    /// Appearance and independent effect preferences are persisted.
    pub fn serialize(&self) -> String {
        format!(
            "diameter={}\nopacity={}\ncolor=#{:06X}\nring_enabled={}\nclick_enabled={}\n",
            self.diameter.clamp(24, 96),
            self.opacity.clamp(20, 100),
            self.color & 0xFFFFFF,
            self.ring_enabled,
            self.click_enabled
        )
    }

    /// Write and flush a unique sibling file before replacing the configuration.
    /// A failed write leaves the previous configuration intact.
    pub fn save(&self) -> Result<(), String> {
        let destination = settings_path()?;
        let (temporary_path, mut temporary_file) = create_temporary_file(&destination)?;
        let result = (|| {
            temporary_file
                .write_all(self.serialize().as_bytes())
                .map_err(|error| format!("无法写入设置文件：{error}"))?;
            temporary_file
                .sync_all()
                .map_err(|error| format!("无法完成设置文件写入：{error}"))?;
            // Windows must be able to rename the closed file. Both paths are
            // siblings, so this is a same-filesystem replacement, not a copy.
            drop(temporary_file);
            fs::rename(&temporary_path, &destination)
                .map_err(|error| format!("无法替换 MouseHalo.ini 设置文件：{error}"))
        })();
        if result.is_err() {
            // This uniquely named file was created by this save operation.
            // Cleanup failure must not mask the original save error.
            let _ = fs::remove_file(&temporary_path);
        }
        result
    }
}

fn settings_path() -> Result<PathBuf, String> {
    let executable = std::env::current_exe()
        .map_err(|error| format!("无法定位程序以读取或保存设置：{error}"))?;
    let directory = executable
        .parent()
        .ok_or_else(|| "无法确定程序所在目录，不能读取或保存设置。".to_owned())?;
    Ok(directory.join(FILE_NAME))
}

fn create_temporary_file(destination: &Path) -> Result<(PathBuf, File), String> {
    for _ in 0..32 {
        let sequence = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
        let temporary_path = destination
            .with_file_name(format!("{FILE_NAME}.{}.{sequence}.tmp", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary_path)
        {
            Ok(file) => return Ok((temporary_path, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "无法在程序目录创建设置临时文件，请确认目录可写：{error}"
                ));
            }
        }
    }
    Err("无法创建设置临时文件：同名临时文件过多，请稍后重试。".to_owned())
}

fn bounded_integer(text: &str, minimum: u32, maximum: u32) -> Option<u32> {
    let text = text.trim();
    let (negative, digits) = if let Some(digits) = text.strip_prefix('-') {
        (true, digits)
    } else {
        (false, text.strip_prefix('+').unwrap_or(text))
    };
    if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    let number = digits.bytes().fold(0u32, |value, digit| {
        value
            .saturating_mul(10)
            .saturating_add(u32::from(digit - b'0'))
    });
    Some(if negative {
        minimum
    } else {
        number.clamp(minimum, maximum)
    })
}

#[cfg(test)]
mod tests {
    use super::Settings;

    #[test]
    fn damaged_and_unknown_entries_keep_defaults() {
        assert_eq!(
            Settings::parse(
                "[MouseHalo]\nunknown=70\nenabled=false\ndiameter=nope\nopacity=NaN\n\
                 diameter=48.5\nopacity=\nmissing separator\n# diameter=70\n"
            ),
            Settings::default()
        );
    }

    #[test]
    fn signed_and_oversized_integers_are_clamped() {
        assert_eq!(
            Settings::parse("diameter=-1\nopacity=99999999999999999999999999999999999999"),
            Settings {
                diameter: 24,
                opacity: 100,
                ..Settings::default()
            }
        );
        assert_eq!(
            Settings::parse("diameter=4294967296\nopacity=0"),
            Settings {
                diameter: 96,
                opacity: 20,
                ..Settings::default()
            }
        );
    }

    #[test]
    fn whitespace_bom_and_last_valid_value_are_supported() {
        assert_eq!(
            Settings::parse(
                "\u{feff}diameter = +24\r\nopacity=20\r\ndiameter=96\r\n\
                 diameter=broken\r\nopacity=100\r\n"
            ),
            Settings {
                diameter: 96,
                opacity: 100,
                ..Settings::default()
            }
        );
    }

    #[test]
    fn serialization_persists_only_bounded_appearance_and_round_trips() {
        let text = Settings {
            diameter: u32::MAX,
            opacity: 0,
            ..Settings::default()
        }
        .serialize();
        assert_eq!(
            text,
            "diameter=96\nopacity=20\ncolor=#FFD84D\nring_enabled=true\nclick_enabled=true\n"
        );
        assert_eq!(
            Settings::parse(&text),
            Settings {
                diameter: 96,
                opacity: 20,
                ..Settings::default()
            }
        );
        let settings = Settings {
            diameter: 60,
            opacity: 65,
            color: 0x60A5FA,
            ring_enabled: false,
            click_enabled: true,
        };
        assert_eq!(Settings::parse(&settings.serialize()), settings);
    }

    #[test]
    fn old_ini_preserves_color_size_and_opacity_but_ignores_retired_glow_fields() {
        let settings = Settings::parse("diameter=72\nopacity=65\n");
        assert_eq!(
            settings,
            Settings {
                diameter: 72,
                opacity: 65,
                ..Settings::default()
            }
        );
        assert_eq!(
            Settings::parse("diameter=72\nopacity=65\nstyle=glow\nglow_strength=100\n"),
            settings
        );
    }

    #[test]
    fn invalid_new_fields_keep_defaults_and_valid_duplicates_win() {
        assert_eq!(
            Settings::parse(
                "color=blue\ncolor=#12345\ncolor=#12345G\nstyle=neon\nglow_strength=no\n"
            ),
            Settings::default()
        );
        let settings = Settings::parse(
            "color=#60a5fa\nstyle=glow\nglow_strength=99999999999999999999\ncolor=#bad\nstyle=unknown\n",
        );
        assert_eq!(settings.color, 0x60A5FA);
    }

    #[test]
    fn independent_effect_preferences_round_trip_and_old_ini_enables_both() {
        let original = Settings::parse("diameter=63\nopacity=65\ncolor=#FF8000\n");
        assert!(original.ring_enabled && original.click_enabled);
        for ring_enabled in [false, true] {
            for click_enabled in [false, true] {
                let settings = Settings {
                    ring_enabled,
                    click_enabled,
                    ..original
                };
                assert_eq!(Settings::parse(&settings.serialize()), settings);
                assert_eq!(settings.any_enabled(), ring_enabled || click_enabled);
            }
        }
        let settings = Settings::parse(
            "ring_enabled=false\nring_enabled=bad\nclick_enabled=false\nclick_enabled=1\n",
        );
        assert!(!settings.ring_enabled && !settings.click_enabled);
    }

    #[test]
    fn pulse_maximum_is_three_times_ring_size() {
        for (diameter, expected) in [
            (0, 72),
            (24, 72),
            (48, 144),
            (63, 189),
            (96, 288),
            (u32::MAX, 288),
        ] {
            assert_eq!(
                Settings {
                    diameter,
                    ..Settings::default()
                }
                .pulse_diameter(),
                expected
            );
        }
    }
}
