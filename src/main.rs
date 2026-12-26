mod arguments;
mod clipboard;
mod color;
mod config;
mod flashlight;
mod glide;
mod input;
mod keys;
mod momentum;
mod picker;
mod renderer;
mod scaling;
mod text;
mod transition;
mod view;
mod viewer;
mod wayland;

use std::{env, thread};

use anyhow::Result;

const HELP: &str = concat!(
    "\
A configurable screen zoomer for Wayland.

Supports smooth panning/zooming, includes a color picker and flashlight effect.

Usage: wzoom [IMAGE] [SECTION.SETTING=VALUE]...

Opens a PNG, PPM, JPEG, WebP or GIF (1st frame only) image from stdin or a file.

Example: grim -t ppm - | wzoom zoom.max=20 picker.close_after_copy=true

Settings passed as section.setting=value override the config file. This is a config file with all
settings:

",
    include_str!("../config.example.toml")
);

fn main() -> Result<()> {
    let arguments = arguments::parse(env::args_os().skip(1))?;
    if arguments.help {
        print!("{HELP}");
        return Ok(());
    }

    let config = config::load(&arguments.options)?;
    let image = thread::spawn(move || input::load(arguments.image.as_deref()));
    wayland::run(image, config)
}
