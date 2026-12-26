//! Reads settings from `$XDG_CONFIG_HOME/wzoom/config.toml`, or `~/.config/wzoom/config.toml` when
//! `XDG_CONFIG_HOME` is not set.

use std::fmt::Display;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, fs, io};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Deserializer};
use toml::{Table, Value};

use crate::flashlight::RADIUS_LIMITS;
use crate::keys::KeyBindings;
use crate::text;

const MIN_ZOOM_LIMITS: RangeInclusive<f64> = 0.01..=1.0;

#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub window: WindowConfig,
    pub zoom: ZoomConfig,
    pub pan: PanConfig,
    pub flashlight: FlashlightConfig,
    pub picker: PickerConfig,
    pub keys: KeyBindings,
}

#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WindowConfig {
    pub mode: WindowMode,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowMode {
    /// Covers the whole screen, above all windows.
    #[default]
    Overlay,
    /// A normal window.
    Window,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ZoomConfig {
    /// Zoom factor per scroll step.
    pub step: f64,
    /// Duration of the zoom animation. 0 turns it off.
    #[serde(rename = "smoothing_ms", deserialize_with = "milliseconds")]
    pub smoothing: Duration,
    /// Minimum zoom, relative to the starting size.
    pub min: f64,
    /// Maximum zoom factor.
    pub max: f64,
}

impl Default for ZoomConfig {
    fn default() -> Self {
        Self {
            step: 1.25,
            smoothing: Duration::from_millis(150),
            min: 0.5,
            max: 64.0,
        }
    }
}

impl ZoomConfig {
    fn validate(&self) -> Result<()> {
        let Self { step, min, max, .. } = self;
        ensure_step("zoom.step", *step)?;
        ensure_between("zoom.min", *min, &MIN_ZOOM_LIMITS)?;
        ensure!(
            max.is_finite() && *max >= 1.0,
            "zoom.max must be at least 1, but is {max}"
        );
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PanConfig {
    /// How long the image keeps moving after a drag. 0 turns it off.
    #[serde(rename = "glide_ms", deserialize_with = "milliseconds")]
    pub glide: Duration,
}

impl Default for PanConfig {
    fn default() -> Self {
        Self {
            glide: Duration::from_millis(300),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FlashlightConfig {
    /// Radius of the bright circle in logical pixels.
    pub radius: f64,
    /// Radius factor per scroll step.
    pub step: f64,
    /// Duration of the resize animation. 0 turns it off.
    #[serde(rename = "smoothing_ms", deserialize_with = "milliseconds")]
    pub smoothing: Duration,
    /// Duration of opening and closing. 0 turns the animation off.
    #[serde(rename = "toggle_ms", deserialize_with = "milliseconds")]
    pub toggle: Duration,
    /// Darkness ratio outside the circle, from 0 to 1.
    pub darkness: f64,
}

impl Default for FlashlightConfig {
    fn default() -> Self {
        Self {
            radius: 150.0,
            step: 1.25,
            smoothing: Duration::from_millis(150),
            toggle: Duration::from_millis(250),
            darkness: 0.8,
        }
    }
}

impl FlashlightConfig {
    fn validate(&self) -> Result<()> {
        ensure_between("flashlight.radius", self.radius, &RADIUS_LIMITS)?;
        ensure_step("flashlight.step", self.step)?;
        ensure_between("flashlight.darkness", self.darkness, &(0.0..=1.0))
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PickerConfig {
    /// Program and arguments that receive the color on stdin.
    pub copy_command: Vec<String>,
    /// Whether to quit after copying a color.
    pub close_after_copy: bool,
    /// Font family, as Fontconfig knows it.
    pub font: String,
    /// In pixels.
    pub font_size: f32,
}

impl Default for PickerConfig {
    fn default() -> Self {
        Self {
            copy_command: vec!["wl-copy".to_string()],
            close_after_copy: false,
            font: "monospace".to_string(),
            font_size: 16.0,
        }
    }
}

impl PickerConfig {
    fn validate(&self) -> Result<()> {
        ensure!(
            !self.copy_command.is_empty(),
            "picker.copy_command must name a program"
        );
        ensure!(!self.font.trim().is_empty(), "picker.font must name a font");
        ensure_between("picker.font_size", self.font_size, &text::SIZE_LIMITS)
    }
}

fn milliseconds<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Duration, D::Error> {
    let milliseconds = u32::deserialize(deserializer)?;
    Ok(Duration::from_millis(milliseconds.into()))
}

/// Checks a factor per scroll step.
fn ensure_step(name: &str, step: f64) -> Result<()> {
    ensure!(
        step.is_finite() && step > 1.0,
        "{name} must be greater than 1, but is {step}"
    );
    Ok(())
}

fn ensure_between<T: PartialOrd + Display>(
    name: &str,
    value: T,
    limits: &RangeInclusive<T>,
) -> Result<()> {
    ensure!(
        limits.contains(&value),
        "{name} must be between {} and {}, but is {value}",
        limits.start(),
        limits.end()
    );
    Ok(())
}

/// Reads the config file, then applies `options` such as `zoom.max=20`. Settings that are missing,
/// or the whole file, get their defaults.
pub fn load(options: &[String]) -> Result<Config> {
    load_from(&path()?, options)
}

fn path() -> Result<PathBuf> {
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::home_dir().map(|home| home.join(".config")))
        .context("could not find the home directory")?;
    Ok(config_home.join("wzoom/config.toml"))
}

fn load_from(path: &Path, options: &[String]) -> Result<Config> {
    let text = match fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        result => result.with_context(|| format!("could not read {}", path.display()))?,
    };
    let config = parse(&text).with_context(|| format!("invalid config in {}", path.display()))?;
    if options.is_empty() {
        Ok(config)
    } else {
        parse_with_options(&text, options).context("invalid options")
    }
}

fn parse(text: &str) -> Result<Config> {
    validated(toml::from_str(text)?)
}

fn parse_with_options(text: &str, options: &[String]) -> Result<Config> {
    let mut settings: Table = toml::from_str(text)?;
    for option in options {
        apply(option, &mut settings)?;
    }
    validated(settings.try_into()?)
}

/// Sets one `section.setting=value` in `settings`.
fn apply(option: &str, settings: &mut Table) -> Result<()> {
    let (section, setting, value) = option
        .split_once('=')
        .and_then(|(name, value)| {
            let (section, setting) = name.split_once('.')?;
            Some((section, setting, value))
        })
        .with_context(|| format!("expected section.setting=value, but got `{option}`"))?;

    settings
        .entry(section)
        .or_insert_with(|| Table::new().into())
        .as_table_mut()
        .with_context(|| format!("`{section}` is not a section"))?
        .insert(setting.to_string(), parse_value(value));
    Ok(())
}

/// Reads a TOML value. Anything else is text, so that text needs no quotes.
fn parse_value(value: &str) -> Value {
    toml::from_str::<Table>(&format!("value = {value}"))
        .ok()
        .and_then(|mut table| table.remove("value"))
        .unwrap_or_else(|| value.into())
}

fn validated(config: Config) -> Result<Config> {
    config.zoom.validate()?;
    config.flashlight.validate()?;
    config.picker.validate()?;
    config.keys.validate()?;
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_gives_the_defaults() {
        let config = load_from(Path::new("/nonexistent/config.toml"), &[]).unwrap();

        assert_eq!(config, Config::default());
    }

    #[test]
    fn example_file_matches_the_defaults() {
        let config = parse(include_str!("../config.example.toml")).unwrap();

        assert_eq!(config, Config::default());
    }

    #[test]
    fn missing_settings_get_their_defaults() {
        let config = parse("[zoom]\nstep = 2").unwrap();

        assert_eq!(config.zoom.step, 2.0);
        assert_eq!(config.zoom.smoothing, ZoomConfig::default().smoothing);
        assert_eq!(config.zoom.max, ZoomConfig::default().max);
    }

    #[test]
    fn smoothing_is_in_milliseconds() {
        let config = parse("[flashlight]\nsmoothing_ms = 250").unwrap();

        assert_eq!(config.flashlight.smoothing, Duration::from_millis(250));
    }

    #[test]
    fn accepts_values_at_the_limits() {
        for text in [
            "[window]\nmode = \"overlay\"",
            "[window]\nmode = \"window\"",
            "[zoom]\nstep = 1.01",
            "[zoom]\nmin = 0.01",
            "[zoom]\nmin = 1",
            "[zoom]\nmax = 1",
            "[zoom]\nsmoothing_ms = 0",
            "[pan]\nglide_ms = 0",
            "[flashlight]\nradius = 10",
            "[flashlight]\nradius = 3000",
            "[flashlight]\nstep = 1.01",
            "[flashlight]\nsmoothing_ms = 0",
            "[flashlight]\ntoggle_ms = 0",
            "[flashlight]\ndarkness = 0",
            "[flashlight]\ndarkness = 1",
            "[picker]\ncopy_command = [\"tee\", \"/tmp/color\"]",
            "[picker]\nclose_after_copy = true",
            "[picker]\nfont = \"Iosevka\"",
            "[picker]\nfont_size = 6",
            "[picker]\nfont_size = 200",
            "[keys]\nquit = [\"x\"]",
            "[keys]\nflashlight = []",
        ] {
            assert!(parse(text).is_ok(), "{text:?} gave: {:?}", parse(text));
        }
    }

    #[test]
    fn rejects_invalid_values() {
        let zoom_step = "zoom.step must be greater than 1";
        let zoom_min = "zoom.min must be between 0.01 and 1";
        let zoom_max = "zoom.max must be at least 1";
        let radius = "flashlight.radius must be between 10 and 3000";
        let flashlight_step = "flashlight.step must be greater than 1";
        let darkness = "flashlight.darkness must be between 0 and 1";

        for (section, setting, expected) in [
            ("window", "mode = \"tab\"", "unknown variant `tab`"),
            ("zoom", "step = 1", zoom_step),
            ("zoom", "step = -2", zoom_step),
            ("zoom", "step = nan", zoom_step),
            ("zoom", "step = inf", zoom_step),
            ("zoom", "step = \"fast\"", "expected f64"),
            ("zoom", "min = 0", zoom_min),
            ("zoom", "min = 1.01", zoom_min),
            ("zoom", "min = nan", zoom_min),
            ("zoom", "max = 0.99", zoom_max),
            ("zoom", "max = nan", zoom_max),
            ("zoom", "max = inf", zoom_max),
            ("zoom", "smoothing_ms = -1", "expected u32"),
            ("zoom", "smoothing_ms = 1.5", "expected u32"),
            ("pan", "glide_ms = -1", "expected u32"),
            ("flashlight", "radius = 9.99", radius),
            ("flashlight", "radius = 3000.01", radius),
            ("flashlight", "radius = -150", radius),
            ("flashlight", "radius = nan", radius),
            ("flashlight", "step = 1", flashlight_step),
            ("flashlight", "step = inf", flashlight_step),
            ("flashlight", "smoothing_ms = -1", "expected u32"),
            ("flashlight", "toggle_ms = -1", "expected u32"),
            ("flashlight", "darkness = -0.01", darkness),
            ("flashlight", "darkness = 1.01", darkness),
            ("flashlight", "darkness = nan", darkness),
            (
                "picker",
                "copy_command = []",
                "picker.copy_command must name a program",
            ),
            (
                "picker",
                "copy_command = \"wl-copy\"",
                "expected a sequence",
            ),
            ("picker", "close_after_copy = 1", "expected a boolean"),
            ("picker", "font = \" \"", "picker.font must name a font"),
            (
                "picker",
                "font_size = 5",
                "picker.font_size must be between 6 and 200",
            ),
            (
                "picker",
                "font_size = 201",
                "picker.font_size must be between 6 and 200",
            ),
            (
                "picker",
                "font_size = nan",
                "picker.font_size must be between 6 and 200",
            ),
        ] {
            assert_rejected(&format!("[{section}]\n{setting}"), expected);
        }
    }

    #[test]
    fn rejects_unknown_names() {
        assert_rejected("[zom]\nstep = 2", "unknown field `zom`");
        assert_rejected("[zoom]\nspeed = 2", "unknown field `speed`");
        assert_rejected("[flashlight]\nsize = 2", "unknown field `size`");
        assert_rejected("[keys]\nexit = [\"q\"]", "unknown field `exit`");
    }

    #[test]
    fn rejects_invalid_keys() {
        assert_rejected("[keys]\nquit = []", "keys.quit must have at least one key");
        assert_rejected("[keys]\nquit = [\"Esc\"]", "unknown key `Esc`");
        assert_rejected("[keys]\nquit = \"q\"", "expected a sequence");
        assert_rejected(
            "[keys]\nflashlight = [\"q\"]",
            "key `q` is used more than once",
        );
    }

    fn assert_rejected(text: &str, expected: &str) {
        let error = parse(text).expect_err(text).to_string();
        assert!(error.contains(expected), "{text:?} gave: {error}");
    }

    fn with_options(text: &str, options: &[&str]) -> Result<Config> {
        let options: Vec<_> = options.iter().map(ToString::to_string).collect();
        parse_with_options(text, &options)
    }

    #[test]
    fn options_replace_settings() {
        let file = "[zoom]\nstep = 2\nmax = 10";
        let config = with_options(
            file,
            &[
                "window.mode=window",
                "zoom.max=20",
                "pan.glide_ms=0",
                "picker.close_after_copy=true",
                "picker.font=Fira Code",
                "keys.quit=[\"x\", \"F1\"]",
            ],
        )
        .unwrap();

        let expected = "[window]\nmode = \"window\"\n[zoom]\nstep = 2\nmax = 20\n[pan]\nglide_ms = 0\n[picker]\n\
            close_after_copy = true\nfont = \"Fira Code\"\n[keys]\nquit = [\"x\", \"F1\"]";
        assert_eq!(config, parse(expected).unwrap());
    }

    #[test]
    fn last_option_wins() {
        let config = with_options("", &["zoom.max=20", "zoom.max=30"]).unwrap();

        assert_eq!(config.zoom.max, 30.0);
    }

    #[test]
    fn rejects_invalid_options() {
        for (option, expected) in [
            (
                "--picker",
                "expected section.setting=value, but got `--picker`",
            ),
            ("zoom=2", "expected section.setting=value, but got `zoom=2`"),
            (
                "zoom.max",
                "expected section.setting=value, but got `zoom.max`",
            ),
            ("zoom.max=0", "zoom.max must be at least 1"),
            ("zoom.max=big", "expected f64"),
            ("zoom.speed=2", "unknown field `speed`"),
            ("zom.max=2", "unknown field `zom`"),
            ("keys.quit=[]", "keys.quit must have at least one key"),
        ] {
            let error = with_options("", &[option]).expect_err(option).to_string();
            assert!(error.contains(expected), "{option:?} gave: {error}");
        }
    }
}
