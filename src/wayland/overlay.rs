//! Opens a fullscreen layer-shell surface above all windows.

use anyhow::{Context, Result};
use smithay_client_toolkit::{
    reexports::client::{
        Connection, QueueHandle, globals::GlobalList, protocol::wl_surface::WlSurface,
    },
    shell::wlr_layer::{
        Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
        LayerSurfaceConfigure,
    },
};

use super::App;

const FULL_OUTPUT_SIZE: (u32, u32) = (0, 0);
const IGNORE_SPACE_RESERVED_BY_BARS: i32 = -1;

/// Turns `surface` into an overlay. The first commit opens it.
pub fn open(
    globals: &GlobalList,
    qh: &QueueHandle<App>,
    surface: WlSurface,
) -> Result<LayerSurface> {
    let layer_shell = LayerShell::bind(globals, qh).context("wlr-layer-shell is not available")?;
    let layer = layer_shell.create_layer_surface(qh, surface, Layer::Overlay, Some("wzoom"), None);
    layer.set_anchor(Anchor::all());
    layer.set_size(FULL_OUTPUT_SIZE.0, FULL_OUTPUT_SIZE.1);
    layer.set_exclusive_zone(IGNORE_SPACE_RESERVED_BY_BARS);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    Ok(layer)
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.exit = true;
    }

    /// Called with the surface size in logical pixels, first on opening and then on each change.
    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        self.size_changed(configure.new_size, qh);
    }
}
