mod input;
mod overlay;
mod renderer;

use anyhow::Result;

fn main() -> Result<()> {
    let image = input::load_from_stdin()?;

    println!("Loaded image: {}x{}", image.width(), image.height());
    overlay::run()
}
