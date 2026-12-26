//! Opens a fullscreen Wayland layer-shell surface above all windows, and draws the image on it
//! until the user quits.

mod controls;

use anyhow::{Context, Result};
use image::RgbaImage;
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_dispatch2, delegate_registry,
    dispatch2::Dispatch2,
    output::{OutputHandler, OutputState},
    reexports::{
        client::{
            Connection, Proxy, QueueHandle,
            globals::registry_queue_init,
            protocol::{
                wl_keyboard::WlKeyboard, wl_output, wl_output::WlOutput, wl_pointer::WlPointer,
                wl_surface::WlSurface,
            },
        },
        protocols::wp::viewporter::client::wp_viewport::WpViewport,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{SeatState, pointer::cursor_shape::CursorShapeManager},
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
};

use crate::mouse_focus::MouseFocus;
use crate::renderer::Renderer;
use crate::scaling::{self, Scale};
use crate::view::View;

const FULL_OUTPUT_SIZE: (u32, u32) = (0, 0);
const IGNORE_SPACE_RESERVED_BY_BARS: i32 = -1;

/// Shows `image` in the overlay and blocks until Esc or q is pressed, or the compositor closes it.
pub fn run(image: &RgbaImage) -> Result<()> {
    let connection = Connection::connect_to_env().context("could not connect to Wayland")?;
    let (globals, mut events) =
        registry_queue_init(&connection).context("could not list Wayland globals")?;
    let qh = events.handle();

    let compositor =
        CompositorState::bind(&globals, &qh).context("wl_compositor is not available")?;
    let layer_shell =
        LayerShell::bind(&globals, &qh).context("wlr-layer-shell is not available")?;

    let cursor_shapes =
        CursorShapeManager::bind(&globals, &qh).context("wp_cursor_shape is not available")?;

    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("wzoom"), None);
    layer.set_anchor(Anchor::all());
    layer.set_size(FULL_OUTPUT_SIZE.0, FULL_OUTPUT_SIZE.1);
    layer.set_exclusive_zone(IGNORE_SPACE_RESERVED_BY_BARS);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    let viewport = scaling::track(&globals, &qh, layer.wl_surface())?;
    layer.commit();

    let mut overlay = Overlay {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        viewport,
        logical_size: None,
        scale: Scale::default(),
        view: View::new([image.width(), image.height()]),
        renderer: Renderer::new(&connection, layer.wl_surface(), image)?,
        keyboard: None,
        pointer: None,
        cursor_shapes,
        mouse_focus: MouseFocus::bind(&globals, &qh)?,
        result: Ok(()),
        exit: false,
    };
    while !overlay.exit {
        events
            .blocking_dispatch(&mut overlay)
            .context("lost the Wayland connection")?;
    }
    overlay.result
}

pub struct Overlay {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    viewport: WpViewport,
    /// Set by the first `configure`.
    logical_size: Option<(u32, u32)>,
    scale: Scale,
    view: View,
    renderer: Renderer,
    keyboard: Option<WlKeyboard>,
    pointer: Option<WlPointer>,
    cursor_shapes: CursorShapeManager,
    mouse_focus: MouseFocus,
    result: Result<()>,
    exit: bool,
}

impl Overlay {
    /// Stores the new scale and redraws.
    pub fn scale_changed(&mut self, scale: Scale) {
        self.scale = scale;
        self.redraw();
    }

    /// Draws at the current size and scale. Does nothing before the first `configure`.
    fn redraw(&mut self) {
        if let Some((width, height)) = self.logical_size
            && let Err(error) = self.draw(width, height)
        {
            self.fail(error);
        }
    }

    /// Draws in physical pixels and shows the result at the given logical size.
    fn draw(&mut self, width: u32, height: u32) -> Result<()> {
        self.viewport
            .set_destination(i32::try_from(width)?, i32::try_from(height)?);
        let screen = [width, height].map(|length| self.scale.to_physical(length));
        self.view.set_screen(screen);
        self.renderer
            .resize(i32::try_from(screen[0])?, i32::try_from(screen[1])?);
        self.renderer.draw(self.view.image_rect())
    }

    /// Stops the event loop and makes `run` return `error`.
    fn fail(&mut self, error: anyhow::Error) {
        self.result = Err(error);
        self.exit = true;
    }
}

impl LayerShellHandler for Overlay {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.exit = true;
    }

    /// Called with the surface size in logical pixels, first on opening and then on each change.
    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        self.logical_size = Some(configure.new_size);
        self.redraw();
    }
}

impl CompositorHandler for Overlay {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: i32,
    ) {
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: wl_output::Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: u32) {}

    /// Called when the surface becomes visible on an output.
    fn surface_enter(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
        self.mouse_focus.refresh(qh);
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}

impl OutputHandler for Overlay {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
}

impl ProvidesRegistryState for Overlay {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }

    registry_handlers![OutputState, SeatState];
}

/// For Wayland objects that never send events.
pub struct NoEvents;

impl<I: Proxy> Dispatch2<I, Overlay> for NoEvents {
    fn event(&self, _: &mut Overlay, _: &I, _: I::Event, _: &Connection, _: &QueueHandle<Overlay>) {
    }
}

delegate_registry!(Overlay);
delegate_dispatch2!(Overlay);
