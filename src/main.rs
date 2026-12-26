mod clipboard;
mod config;
mod flashlight;
mod glide;
mod input;
mod keys;
mod picker;
mod renderer;
mod scaling;
mod text;
mod transition;
mod view;
mod viewer;
mod wayland;

use anyhow::Result;

fn main() -> Result<()> {
    let config = config::load()?;
    let image = input::load_from_stdin()?;
    wayland::run(image, config)
}
