//! Opens a normal window.

use std::num::NonZeroU32;

use anyhow::{Context, Result};
use smithay_client_toolkit::{
    output::OutputInfo,
    reexports::client::{
        Connection, QueueHandle, globals::GlobalList, protocol::wl_surface::WlSurface,
    },
    shell::xdg::{
        XdgShell,
        window::{Window, WindowConfigure, WindowDecorations, WindowHandler},
    },
};

use super::App;

const TITLE: &str = "wzoom";
const APP_ID: &str = "wzoom";

/// In logical pixels.
const MIN_STARTING_SIZE: [f64; 2] = [320.0, 240.0];

/// Turns `surface` into a window. The first commit opens it.
pub fn open(globals: &GlobalList, qh: &QueueHandle<App>, surface: WlSurface) -> Result<Window> {
    let shell = XdgShell::bind(globals, qh).context("xdg-shell is not available")?;
    let window = shell.create_window(surface, WindowDecorations::RequestServer, qh);
    window.set_title(TITLE);
    window.set_app_id(APP_ID);
    Ok(window)
}

impl WindowHandler for App {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.exit = true;
    }

    /// Called on opening and on each change. Uses the starting size where the compositor leaves the
    /// size open.
    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &Window,
        configure: WindowConfigure,
        _: u32,
    ) {
        let (width, height) = configure.new_size;
        let starting_size = self.starting_size(configure.suggested_bounds);
        let size = (
            width.map_or(starting_size.0, NonZeroU32::get),
            height.map_or(starting_size.1, NonZeroU32::get),
        );
        self.size_changed(size, qh);
    }
}

impl App {
    /// The window size that shows the image at actual size, or smaller if it does not fit in
    /// `bounds` or the output.
    fn starting_size(&self, bounds: Option<(u32, u32)>) -> (u32, u32) {
        let output = self
            .output_state
            .outputs()
            .find_map(|output| OutputSize::new(&self.output_state.info(&output)?));
        let scale = output.as_ref().map_or(1.0, |output| output.scale);
        let limits = bounds
            .map(|(width, height)| [width, height].map(f64::from))
            .or(output.map(|output| output.logical));
        fit(self.viewer.image_size(), scale, limits)
    }
}

struct OutputSize {
    logical: [f64; 2],
    /// Physical pixels per logical pixel.
    scale: f64,
}

impl OutputSize {
    fn new(info: &OutputInfo) -> Option<Self> {
        let (width, height) = info.logical_size?;
        let mode = info.modes.iter().find(|mode| mode.current)?;
        let (physical_width, physical_height) = mode.dimensions;
        // The longest sides match even if the output is rotated.
        let scale = f64::from(physical_width.max(physical_height)) / f64::from(width.max(height));
        Some(Self {
            logical: [width, height].map(f64::from),
            scale,
        })
    }
}

/// Converts the image size to logical pixels, shrinking it to fit in `limits`.
fn fit(image: [u32; 2], scale: f64, limits: Option<[f64; 2]>) -> (u32, u32) {
    let size = image.map(|length| f64::from(length) / scale);
    let shrink = limits.map_or(1.0, |limits| {
        (limits[0] / size[0]).min(limits[1] / size[1]).min(1.0)
    });
    let [width, height] =
        [0, 1].map(|axis| (size[axis] * shrink).max(MIN_STARTING_SIZE[axis]).round() as u32);
    (width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Option<[f64; 2]> = Some([2560.0, 1440.0]);

    #[test]
    fn small_image_gets_a_window_of_its_size() {
        assert_eq!(fit([1200, 900], 1.5, LIMITS), (800, 600));
    }

    #[test]
    fn large_image_is_shrunk_to_the_limits() {
        assert_eq!(fit([12000, 8000], 1.5, LIMITS), (2160, 1440));
        assert_eq!(fit([12000, 3000], 1.5, LIMITS), (2560, 640));
    }

    #[test]
    fn tiny_image_gets_the_minimum_size() {
        assert_eq!(fit([16, 16], 1.5, LIMITS), (320, 240));
    }

    #[test]
    fn image_keeps_its_size_without_limits() {
        assert_eq!(fit([6000, 4000], 1.0, None), (6000, 4000));
    }
}
