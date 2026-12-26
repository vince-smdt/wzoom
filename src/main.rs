mod input;
mod overlay;
mod renderer;

use anyhow::Result;

fn main() -> Result<()> {
    let image = input::load_from_stdin()?;
    overlay::run(&image)
}
