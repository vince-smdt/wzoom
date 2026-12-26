//! Reads settings from `$XDG_CONFIG_HOME/wzoom/config.toml`, or `~/.config/wzoom/config.toml` when
//! `XDG_CONFIG_HOME` is not set.

use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, fs, io};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

use crate::keys::KeyBindings;

#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub zoom: ZoomConfig,
    pub flashlight: FlashlightConfig,
    pub keys: KeyBindings,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ZoomConfig {
    /// Zoom factor per scroll step.
    pub step: f64,
    /// Each time this passes, the remaining zoom distance shrinks to about a third.
    pub smoothing_ms: u32,
    /// Maximum zoom factor.
    pub max: f64,
}

impl Default for ZoomConfig {
    fn default() -> Self {
        Self {
            step: 1.25,
            smoothing_ms: 40,
            max: 64.0,
        }
    }
}

impl ZoomConfig {
    pub fn smoothing(&self) -> Duration {
        Duration::from_millis(self.smoothing_ms.into())
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FlashlightConfig {
    /// Radius of the bright circle in logical pixels.
    pub radius: f64,
    /// Radius factor per scroll step.
    pub step: f64,
    /// Each time this passes, the remaining radius change shrinks to about a third.
    pub smoothing_ms: u32,
    /// Darkness ratio outside the circle, from 0 to 1.
    pub darkness: f64,
}

impl Default for FlashlightConfig {
    fn default() -> Self {
        Self {
            radius: 150.0,
            step: 1.25,
            smoothing_ms: 40,
            darkness: 0.8,
        }
    }
}

impl FlashlightConfig {
    pub fn smoothing(&self) -> Duration {
        Duration::from_millis(self.smoothing_ms.into())
    }
}

/// Reads the config file. Settings that are missing, or the whole file, get their defaults.
pub fn load() -> Result<Config> {
    load_from(&path()?)
}

fn path() -> Result<PathBuf> {
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::home_dir().map(|home| home.join(".config")))
        .context("could not find the home directory")?;
    Ok(config_home.join("wzoom/config.toml"))
}

fn load_from(path: &Path) -> Result<Config> {
    let text = match fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Config::default()),
        result => result.with_context(|| format!("could not read {}", path.display()))?,
    };
    parse(&text).with_context(|| format!("invalid config in {}", path.display()))
}

fn parse(text: &str) -> Result<Config> {
    let config: Config = toml::from_str(text)?;

    let ZoomConfig { step, max, .. } = config.zoom;
    ensure!(
        step.is_finite() && step > 1.0,
        "zoom.step must be greater than 1, but is {step}"
    );
    ensure!(
        max.is_finite() && max >= 1.0,
        "zoom.max must be at least 1, but is {max}"
    );
    let FlashlightConfig {
        radius,
        step,
        darkness,
        ..
    } = config.flashlight;
    ensure!(
        radius.is_finite() && radius > 0.0,
        "flashlight.radius must be greater than 0, but is {radius}"
    );
    ensure!(
        step.is_finite() && step > 1.0,
        "flashlight.step must be greater than 1, but is {step}"
    );
    ensure!(
        (0.0..=1.0).contains(&darkness),
        "flashlight.darkness must be between 0 and 1, but is {darkness}"
    );
    config.keys.validate()?;
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_gives_the_defaults() {
        let config = load_from(Path::new("/nonexistent/config.toml")).unwrap();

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
        assert_eq!(config.zoom.max, ZoomConfig::default().max);
    }

    #[test]
    fn rejects_bad_settings() {
        for (text, expected) in [
            ("[zoom]\nstep = 1", "zoom.step must be greater than 1"),
            ("[zoom]\nstep = nan", "zoom.step must be greater than 1"),
            ("[zoom]\nmax = 0.5", "zoom.max must be at least 1"),
            ("[zoom]\nsmoothing_ms = -5", "smoothing_ms"),
            ("[zoom]\nspeed = 2", "unknown field `speed`"),
            (
                "[flashlight]\nradius = 0",
                "flashlight.radius must be greater",
            ),
            (
                "[flashlight]\nstep = 1",
                "flashlight.step must be greater than 1",
            ),
            (
                "[flashlight]\ndarkness = 80",
                "flashlight.darkness must be between",
            ),
            (
                "[keys]\nflashlight = [\"q\"]",
                "key `q` is used more than once",
            ),
            ("[keys]\nquit = []", "keys.quit must have at least one key"),
            ("[keys]\nquit = [\"Esc\"]", "unknown key `Esc`"),
            ("[zom]\nstep = 2", "unknown field `zom`"),
        ] {
            let error = parse(text).unwrap_err().to_string();
            assert!(error.contains(expected), "{text:?} gave: {error}");
        }
    }
}
