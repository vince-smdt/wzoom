mod input;
mod mouse_focus;
mod overlay;
mod renderer;
mod scaling;
mod view;

use anyhow::Result;

fn main() -> Result<()> {
    let image = input::load_from_stdin()?;
    overlay::run(&image)
}
