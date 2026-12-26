//! Requests the mouse position from the compositor without waiting for the mouse to move.

use anyhow::{Context, Result};
use smithay_client_toolkit::reexports::{
    client::{QueueHandle, globals::GlobalList},
    protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
};

use crate::overlay::{NoEvents, Overlay};

pub struct MouseFocus {
    virtual_pointers: ZwlrVirtualPointerManagerV1,
}

impl MouseFocus {
    pub fn bind(globals: &GlobalList, qh: &QueueHandle<Overlay>) -> Result<Self> {
        let virtual_pointers = globals
            .bind(qh, 1..=1, NoEvents)
            .context("wlr-virtual-pointer is not available")?;
        Ok(Self { virtual_pointers })
    }

    /// Sends a mouse movement of zero distance. The compositor responds with a pointer `Enter`
    /// event for the surface under the cursor.
    pub fn refresh(&self, qh: &QueueHandle<Overlay>) {
        let pointer = self
            .virtual_pointers
            .create_virtual_pointer(None, qh, NoEvents);
        pointer.motion(0, 0.0, 0.0);
        pointer.frame();
        pointer.destroy();
    }
}
