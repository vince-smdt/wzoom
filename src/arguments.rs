//! Splits the command line into the image file and the settings.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Result, bail};

#[derive(Debug, Default, PartialEq)]
pub struct Arguments {
    pub help: bool,
    /// The image to open, or `None` to read it from stdin.
    pub image: Option<PathBuf>,
    /// Settings such as `zoom.max=20`.
    pub options: Vec<String>,
}

/// Arguments like `section.setting=value` or starting with `-` are options. Anything else is the
/// image file.
pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Arguments> {
    let mut parsed = Arguments::default();
    for argument in arguments {
        match argument.to_str() {
            Some("--help" | "-h") => parsed.help = true,
            Some(option) if is_setting(option) || option.starts_with('-') => {
                parsed.options.push(option.to_string());
            }
            _ if parsed.image.is_some() => bail!("only one image can be opened"),
            _ => parsed.image = Some(argument.into()),
        }
    }
    Ok(parsed)
}

/// Whether the part before the first `=` has a dot and no slash.
fn is_setting(argument: &str) -> bool {
    argument
        .split_once('=')
        .is_some_and(|(name, _)| name.contains('.') && !name.contains('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_all(arguments: &[&str]) -> Result<Arguments> {
        parse(arguments.iter().map(OsString::from))
    }

    #[test]
    fn reads_stdin_without_arguments() {
        assert_eq!(parse_all(&[]).unwrap(), Arguments::default());
    }

    #[test]
    fn separates_the_image_from_the_options() {
        let expected = Arguments {
            help: false,
            image: Some("my image.png".into()),
            options: vec!["zoom.max=20".to_string(), "pan.glide_ms=0".to_string()],
        };

        let arguments = ["zoom.max=20", "my image.png", "pan.glide_ms=0"];
        assert_eq!(parse_all(&arguments).unwrap(), expected);
    }

    #[test]
    fn image_names_can_contain_an_equals_sign() {
        for image in ["a=b.png", "/home/a=b/c.png", "./photo.v=2.png"] {
            let arguments = parse_all(&[image]).unwrap();

            assert_eq!(arguments.image, Some(image.into()));
            assert!(arguments.options.is_empty());
        }
    }

    #[test]
    fn setting_values_can_contain_a_slash() {
        let option = "picker.copy_command=[\"/usr/bin/wl-copy\"]";

        assert_eq!(parse_all(&[option]).unwrap().options, [option]);
    }

    #[test]
    fn unknown_flags_are_not_images() {
        let arguments = parse_all(&["--picker"]).unwrap();

        assert_eq!(arguments.image, None);
        assert_eq!(arguments.options, ["--picker"]);
    }

    #[test]
    fn recognizes_help() {
        assert!(parse_all(&["--help"]).unwrap().help);
        assert!(parse_all(&["-h"]).unwrap().help);
    }

    #[test]
    fn rejects_a_second_image() {
        let error = parse_all(&["a.png", "b.png"]).unwrap_err();

        assert_eq!(error.to_string(), "only one image can be opened");
    }
}
