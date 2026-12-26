//! Opens a fullscreen Wayland layer-shell surface above all windows, and
//! handles its events until the user quits.

use anyhow::{Context, Result};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_dispatch2, delegate_registry,
    output::{OutputHandler, OutputState},
    reexports::client::{
        Connection, QueueHandle,
        globals::registry_queue_init,
        protocol::{
            wl_keyboard::WlKeyboard, wl_output, wl_output::WlOutput, wl_seat::WlSeat, wl_shm,
            wl_surface::WlSurface,
        },
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
    shm::{Shm, ShmHandler, slot::SlotPool},
};

const BACKGROUND_XRGB: u32 = 0x0020_2020;
const BYTES_PER_PIXEL: usize = size_of::<u32>();
const INITIAL_POOL_BYTES: usize = 1;
const FULL_OUTPUT_SIZE: (u32, u32) = (0, 0);
const IGNORE_SPACE_RESERVED_BY_BARS: i32 = -1;

/// Shows the overlay and blocks until Esc or q is pressed, or the compositor closes it.
pub fn run() -> Result<()> {
    let connection = Connection::connect_to_env().context("could not connect to Wayland")?;
    let (globals, mut events) =
        registry_queue_init(&connection).context("could not list Wayland globals")?;
    let qh = events.handle();

    let compositor =
        CompositorState::bind(&globals, &qh).context("wl_compositor is not available")?;
    let layer_shell =
        LayerShell::bind(&globals, &qh).context("wlr-layer-shell is not available")?;
    let shm = Shm::bind(&globals, &qh).context("wl_shm is not available")?;
    let pool =
        SlotPool::new(INITIAL_POOL_BYTES, &shm).context("could not create a shared memory pool")?;

    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("wzoom"), None);
    layer.set_anchor(Anchor::all());
    layer.set_size(FULL_OUTPUT_SIZE.0, FULL_OUTPUT_SIZE.1);
    layer.set_exclusive_zone(IGNORE_SPACE_RESERVED_BY_BARS);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.commit();

    let mut overlay = Overlay {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        pool,
        layer,
        keyboard: None,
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

struct Overlay {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    pool: SlotPool,
    layer: LayerSurface,
    keyboard: Option<WlKeyboard>,
    result: Result<()>,
    exit: bool,
}

impl Overlay {
    /// Fills a new shared memory buffer with the background color and presents it.
    fn draw(&mut self, width: u32, height: u32) -> Result<()> {
        let (width, height) = (i32::try_from(width)?, i32::try_from(height)?);
        let bytes_per_row = width * i32::try_from(BYTES_PER_PIXEL)?;
        let (buffer, pixels) = self
            .pool
            .create_buffer(width, height, bytes_per_row, wl_shm::Format::Xrgb8888)
            .context("could not create a buffer")?;
        for pixel in pixels.as_chunks_mut::<BYTES_PER_PIXEL>().0 {
            *pixel = BACKGROUND_XRGB.to_le_bytes();
        }

        let surface = self.layer.wl_surface();
        surface.damage_buffer(0, 0, width, height);
        buffer
            .attach_to(surface)
            .context("could not attach the buffer")?;
        self.layer.commit();
        Ok(())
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
        let (width, height) = configure.new_size;
        if let Err(error) = self.draw(width, height) {
            self.fail(error);
        }
    }
}

impl KeyboardHandler for Overlay {
    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        if matches!(event.keysym, Keysym::Escape | Keysym::q) {
            self.exit = true;
        }
    }

    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: &WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: &WlSurface,
        _: u32,
    ) {
    }

    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        _: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
    }
}

impl SeatHandler for Overlay {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            match self.seat_state.get_keyboard(qh, &seat, None) {
                Ok(keyboard) => self.keyboard = Some(keyboard),
                Err(error) => {
                    self.fail(anyhow::Error::new(error).context("could not open the keyboard"));
                }
            }
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard
            && let Some(keyboard) = self.keyboard.take()
        {
            keyboard.release();
        }
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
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

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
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

impl ShmHandler for Overlay {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Overlay {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }

    registry_handlers![OutputState, SeatState];
}

delegate_registry!(Overlay);
delegate_dispatch2!(Overlay);
