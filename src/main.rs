mod clipboard;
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
Shows an image in a fullscreen overlay and lets you zoom into it.

Usage: wzoom [SECTION.SETTING=VALUE]... < IMAGE

Example: grim -t ppm - | wzoom zoom.max=20 picker.close_after_copy=true

Options replace settings from the config file. This is a config file with all settings:

",
    include_str!("../config.example.toml")
);

fn main() -> Result<()> {
    let options: Vec<String> = env::args().skip(1).collect();
    if options
        .iter()
        .any(|option| option == "--help" || option == "-h")
    {
        print!("{HELP}");
        return Ok(());
    }

    let config = config::load(&options)?;
    let image = thread::spawn(input::load_from_stdin);
    wayland::run(image, config)
}
