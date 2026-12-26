//! Opens a fullscreen Wayland layer-shell surface above all windows, and draws the image on it
//! until the user quits.

mod controls;
pub mod egl;
mod mouse_focus;
mod scale_events;

use std::thread::JoinHandle;
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use image::RgbaImage;
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData},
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

use crate::clipboard;
use crate::config::{Config, PickerConfig};
use crate::keys::{Action, KeyBindings};
use crate::renderer::Renderer;
use crate::scaling::Scale;
use crate::viewer::Viewer;
use egl::EglSurface;
use mouse_focus::MouseFocus;

const FULL_OUTPUT_SIZE: (u32, u32) = (0, 0);
const IGNORE_SPACE_RESERVED_BY_BARS: i32 = -1;

/// Prepares the overlay while `image` loads, then shows it and blocks until the user quits, or the
/// compositor closes it.
pub fn run(image: JoinHandle<Result<RgbaImage>>, config: Config) -> Result<()> {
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
    let viewport = scale_events::track(&globals, &qh, layer.wl_surface())?;
    layer.commit();

    let egl_surface = EglSurface::new(&connection, layer.wl_surface())?;
    let image = image
        .join()
        .map_err(|_| anyhow!("loading the image crashed"))??;
    let renderer = Renderer::new(egl_surface, &image)?;
    let mut overlay = Overlay {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        surface: layer.wl_surface().clone(),
        viewport,
        logical_size: None,
        scale: Scale::default(),
        viewer: Viewer::new(
            image,
            config.zoom,
            config.pan,
            config.flashlight,
            config.picker.clone(),
        ),
        picker: config.picker,
        renderer,
        key_bindings: config.keys,
        keyboard: None,
        pointer: None,
        enter_serial: 0,
        cursor_shapes,
        mouse_focus: MouseFocus::bind(&globals, &qh)?,
        result: Ok(()),
        frame_requested: false,
        redraw_needed: false,
        previous_frame: None,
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
    surface: WlSurface,
    viewport: WpViewport,
    /// Set by the first `configure`.
    logical_size: Option<(u32, u32)>,
    scale: Scale,
    viewer: Viewer,
    picker: PickerConfig,
    renderer: Renderer,
    key_bindings: KeyBindings,
    keyboard: Option<WlKeyboard>,
    pointer: Option<WlPointer>,
    /// Identifies the mouse entering the overlay, needed to change the cursor.
    enter_serial: u32,
    cursor_shapes: CursorShapeManager,
    mouse_focus: MouseFocus,
    result: Result<()>,
    /// Set until the compositor is ready for the next frame.
    frame_requested: bool,
    redraw_needed: bool,
    /// When the previous frame was drawn or the movement started, if something is still moving.
    previous_frame: Option<Instant>,
    exit: bool,
}

impl Overlay {
    /// Stores the new scale and redraws.
    pub fn scale_changed(&mut self, scale: Scale, qh: &QueueHandle<Self>) {
        self.scale = scale;
        self.request_redraw(qh);
    }

    /// Draws now, or as soon as the compositor is ready for the next frame.
    fn request_redraw(&mut self, qh: &QueueHandle<Self>) {
        if self.viewer.is_moving() {
            self.previous_frame.get_or_insert_with(Instant::now);
        }
        if self.frame_requested {
            self.redraw_needed = true;
        } else {
            self.redraw(qh);
        }
    }

    /// Draws at the current size and scale. Does nothing before the first `configure`.
    fn redraw(&mut self, qh: &QueueHandle<Self>) {
        if let Some((width, height)) = self.logical_size
            && let Err(error) = self.draw(width, height, qh)
        {
            self.fail(error);
        }
    }

    /// Draws in physical pixels, shows the result at the given logical size, and asks the
    /// compositor to call `frame` when it is ready for the next one.
    fn draw(&mut self, width: u32, height: u32, qh: &QueueHandle<Self>) -> Result<()> {
        self.viewport
            .set_destination(i32::try_from(width)?, i32::try_from(height)?);
        let screen = [width, height].map(|length| self.scale.to_physical(length));
        self.viewer.set_screen(screen, self.scale);
        self.advance_animations();
        self.renderer
            .resize(i32::try_from(screen[0])?, i32::try_from(screen[1])?);

        self.surface
            .frame(qh, FrameCallbackData(self.surface.clone()));
        self.frame_requested = true;
        self.redraw_needed = false;
        self.renderer.draw(self.viewer.scene())
    }

    /// Moves the animations by the time passed since the previous frame.
    fn advance_animations(&mut self) {
        let now = Instant::now();
        if let Some(previous) = self.previous_frame {
            self.viewer.advance(now - previous);
        }
        self.previous_frame = self.viewer.is_moving().then_some(now);
    }

    fn perform(&mut self, action: Action, qh: &QueueHandle<Self>) {
        match action {
            Action::Quit => self.exit = true,
            Action::ResetZoom => self.viewer.reset_zoom(),
            Action::ToggleFlashlight => self.viewer.toggle_flashlight(),
            Action::TogglePicker => match self.viewer.toggle_picker() {
                Ok(()) => self.update_cursor(qh),
                Err(error) => self.fail(error),
            },
        }
        if !self.exit {
            self.request_redraw(qh);
        }
    }

    fn copy(&mut self, color: &str, qh: &QueueHandle<Self>) {
        match clipboard::copy(&self.picker.copy_command, color) {
            Ok(()) => {
                self.exit |= self.picker.close_after_copy;
                self.viewer.show_copied();
                self.request_redraw(qh);
            }
            Err(error) => self.fail(error.context(format!("could not copy {color}"))),
        }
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
        qh: &QueueHandle<Self>,
        _: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        self.logical_size = Some(configure.new_size);
        self.request_redraw(qh);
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

    /// Called when the compositor is ready for the next frame.
    fn frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &WlSurface, _: u32) {
        self.frame_requested = false;
        if self.redraw_needed || self.viewer.is_moving() {
            self.redraw(qh);
        } else {
            self.previous_frame = None;
        }
    }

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
