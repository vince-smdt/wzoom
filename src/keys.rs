//! Maps keys to actions.

use anyhow::{Error, bail};
use serde::Deserialize;
use smithay_client_toolkit::seat::keyboard::Keysym;
use xkbcommon::xkb;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Quit,
}

/// The keys that trigger each action.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct KeyBindings {
    pub quit: Vec<Key>,
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            quit: vec![Key(Keysym::Escape), Key(Keysym::q)],
        }
    }
}

impl KeyBindings {
    pub fn action(&self, pressed: Keysym) -> Option<Action> {
        [(&self.quit, Action::Quit)]
            .into_iter()
            .find_map(|(keys, action)| keys.contains(&Key(pressed)).then_some(action))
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
    fn default_keys_quit() {
        let bindings = KeyBindings::default();

        assert_eq!(bindings.action(Keysym::Escape), Some(Action::Quit));
        assert_eq!(bindings.action(Keysym::q), Some(Action::Quit));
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
