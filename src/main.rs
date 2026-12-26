mod clipboard;
mod config;
mod flashlight;
mod glide;
mod input;
mod keys;
mod mouse_focus;
mod overlay;
mod picker;
mod renderer;
mod scaling;
mod text;
mod view;
mod viewer;

use anyhow::Result;

fn main() -> Result<()> {
    let config = config::load()?;
    let image = input::load_from_stdin()?;
    overlay::run(image, config)
}
