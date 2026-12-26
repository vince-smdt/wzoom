//! Maps keys to actions.

use std::collections::HashSet;

use anyhow::{Error, Result, bail, ensure};
use serde::Deserialize;
use smithay_client_toolkit::seat::keyboard::Keysym;
use xkbcommon::xkb;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Quit,
    ResetZoom,
    ToggleFlashlight,
    TogglePicker,
}

/// The keys that trigger each action.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct KeyBindings {
    pub quit: Vec<Key>,
    pub reset_zoom: Vec<Key>,
    pub flashlight: Vec<Key>,
    pub picker: Vec<Key>,
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            quit: vec![Key(Keysym::Escape), Key(Keysym::q)],
            reset_zoom: vec![Key(Keysym::r)],
            flashlight: vec![Key(Keysym::f)],
            picker: vec![Key(Keysym::p)],
        }
    }
}

impl KeyBindings {
    pub fn action(&self, pressed: Keysym) -> Option<Action> {
        self.bindings()
            .find_map(|(key, action)| (key.0 == pressed).then_some(action))
    }

    /// Checks that there is a key to quit, and that no key is used twice.
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.quit.is_empty(),
            "keys.quit must have at least one key"
        );
        let mut used = HashSet::new();
        for (key, _) in self.bindings() {
            ensure!(
                used.insert(key.0),
                "key `{}` is used more than once",
                xkb::keysym_get_name(key.0)
            );
        }
        Ok(())
    }

    fn bindings(&self) -> impl Iterator<Item = (&Key, Action)> {
        [
            (&self.quit, Action::Quit),
            (&self.reset_zoom, Action::ResetZoom),
            (&self.flashlight, Action::ToggleFlashlight),
            (&self.picker, Action::TogglePicker),
        ]
        .into_iter()
        .flat_map(|(keys, action)| keys.iter().map(move |key| (key, action)))
    }
}

/// A key, written in the config as its XKB name, such as `Escape` or `q`.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(try_from = "String")]
pub struct Key(Keysym);

impl TryFrom<String> for Key {
    type Error = Error;

    fn try_from(name: String) -> Result<Self, Error> {
        let keysym = xkb::keysym_from_name(&name, xkb::KEYSYM_NO_FLAGS);
        if keysym == Keysym::NoSymbol {
            bail!("unknown key `{name}`; key names are the same as for bindsym in Sway");
        }
        Ok(Self(keysym))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_keys_trigger_their_actions() {
        let bindings = KeyBindings::default();

        assert_eq!(bindings.action(Keysym::Escape), Some(Action::Quit));
        assert_eq!(bindings.action(Keysym::q), Some(Action::Quit));
        assert_eq!(bindings.action(Keysym::f), Some(Action::ToggleFlashlight));
        assert_eq!(bindings.action(Keysym::p), Some(Action::TogglePicker));
        assert_eq!(bindings.action(Keysym::r), Some(Action::ResetZoom));
        assert_eq!(bindings.action(Keysym::x), None);
    }

    #[test]
    fn configured_keys_replace_the_defaults() {
        let bindings: KeyBindings = toml::from_str(r#"quit = ["x", "F1"]"#).unwrap();

        assert_eq!(bindings.action(Keysym::x), Some(Action::Quit));
        assert_eq!(bindings.action(Keysym::F1), Some(Action::Quit));
        assert_eq!(bindings.action(Keysym::Escape), None);
    }
}
