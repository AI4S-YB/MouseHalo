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
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            diameter: 48,
            opacity: 100,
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
                _ => {}
            }
        }
        settings
    }

    /// Only appearance is persisted. Directly constructed values are bounded too.
    pub fn serialize(&self) -> String {
        format!(
            "diameter={}\nopacity={}\n",
            self.diameter.clamp(24, 96),
            self.opacity.clamp(20, 100)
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
            }
        );
        assert_eq!(
            Settings::parse("diameter=4294967296\nopacity=0"),
            Settings {
                diameter: 96,
                opacity: 20,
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
            }
        );
    }

    #[test]
    fn serialization_persists_only_bounded_appearance_and_round_trips() {
        let text = Settings {
            diameter: u32::MAX,
            opacity: 0,
        }
        .serialize();
        assert_eq!(text, "diameter=96\nopacity=20\n");
        assert_eq!(
            Settings::parse(&text),
            Settings {
                diameter: 96,
                opacity: 20,
            }
        );
        let settings = Settings {
            diameter: 60,
            opacity: 65,
        };
        assert_eq!(Settings::parse(&settings.serialize()), settings);
    }
}
