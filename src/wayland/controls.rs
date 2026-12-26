//! Handles the keyboard and mouse.

use smithay_client_toolkit::{
    reexports::{
        client::{
            Connection, QueueHandle,
            protocol::{
                wl_keyboard::WlKeyboard, wl_pointer::WlPointer, wl_seat::WlSeat,
                wl_surface::WlSurface,
            },
        },
        protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::Shape,
    },
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers},
        pointer::{AxisScroll, BTN_LEFT, PointerEvent, PointerEventKind, PointerHandler},
    },
};

use super::Overlay;

const WHEEL_UNITS_PER_SCROLL_STEP: f64 = 120.0;
const TOUCHPAD_PIXELS_PER_SCROLL_STEP: f64 = 15.0;

impl KeyboardHandler for Overlay {
    fn press_key(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        if let Some(action) = self.key_bindings.action(event.keysym) {
            self.perform(action, qh);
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
        modifiers: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        self.viewer.set_ctrl_held(modifiers.ctrl);
    }
}

impl PointerHandler for Overlay {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            match &event.kind {
                PointerEventKind::Enter { serial } => {
                    self.enter_serial = *serial;
                    self.update_cursor(qh);
                    let position = self.scale.position_to_physical(event.position);
                    if self.viewer.mouse_entered(position) {
                        self.request_redraw(qh);
                    }
                }
                PointerEventKind::Axis { vertical, .. } => {
                    self.viewer.scrolled(scroll_steps_up(vertical));
                    self.request_redraw(qh);
                }
                PointerEventKind::Press {
                    button: BTN_LEFT, ..
                } => self.viewer.button_pressed(),
                PointerEventKind::Release {
                    button: BTN_LEFT,
                    time,
                    ..
                } => {
                    if let Some(color) = self.viewer.button_released(*time) {
                        self.copy(&color, qh);
                    } else if self.viewer.is_moving() {
                        self.request_redraw(qh);
                    }
                }
                PointerEventKind::Leave { .. } => self.viewer.mouse_left(),
                PointerEventKind::Motion { time } => {
                    let position = self.scale.position_to_physical(event.position);
                    if self.viewer.mouse_moved(position, *time) {
                        self.request_redraw(qh);
                    }
                }
                _ => {}
            }
        }
    }
}

impl Overlay {
    /// Shows the normal cursor, or hides it while the picker draws its crosshair.
    pub(super) fn update_cursor(&self, qh: &QueueHandle<Self>) {
        let Some(pointer) = &self.pointer else {
            return;
        };
        if self.viewer.picker_is_on() {
            pointer.set_cursor(self.enter_serial, None, 0, 0);
        } else {
            let shape_device = self.cursor_shapes.get_shape_device(pointer, qh);
            shape_device.set_shape(self.enter_serial, Shape::Default);
            shape_device.destroy();
        }
    }
}

fn scroll_steps_up(scroll: &AxisScroll) -> f64 {
    let steps_down = if scroll.value120 == 0 {
        scroll.absolute / TOUCHPAD_PIXELS_PER_SCROLL_STEP
    } else {
        f64::from(scroll.value120) / WHEEL_UNITS_PER_SCROLL_STEP
    };
    -steps_down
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
        if capability == Capability::Pointer && self.pointer.is_none() {
            match self.seat_state.get_pointer(qh, &seat) {
                Ok(pointer) => self.pointer = Some(pointer),
                Err(error) => {
                    self.fail(anyhow::Error::new(error).context("could not open the mouse"));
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
        if capability == Capability::Pointer
            && let Some(pointer) = self.pointer.take()
        {
            pointer.release();
        }
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}
