//! Converts between logical and physical pixels, and tracks the scale of the output.

use anyhow::{Context, Result};
use smithay_client_toolkit::{
    dispatch2::Dispatch2,
    reexports::{
        client::{Connection, QueueHandle, globals::GlobalList, protocol::wl_surface::WlSurface},
        protocols::wp::{
            fractional_scale::v1::client::{
                wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
                wp_fractional_scale_v1::{Event, WpFractionalScaleV1},
            },
            viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
        },
    },
};

use crate::overlay::{NoEvents, Overlay};

const UNITS_PER_SCALE_1: u32 = 120;

/// Physical pixels per logical pixel, in units of 1/120.
#[derive(Clone, Copy)]
pub struct Scale(u32);

impl Default for Scale {
    fn default() -> Self {
        Self(UNITS_PER_SCALE_1)
    }
}

impl Scale {
    /// Converts a logical position to physical pixels.
    pub fn position_to_physical(self, logical: (f64, f64)) -> [f64; 2] {
        [logical.0 * self.factor(), logical.1 * self.factor()]
    }

    /// Physical pixels per logical pixel.
    pub fn factor(self) -> f64 {
        f64::from(self.0) / f64::from(UNITS_PER_SCALE_1)
    }

    /// Converts a logical length to physical pixels, rounding half up.
    pub fn to_physical(self, logical: u32) -> u32 {
        (logical * self.0 + UNITS_PER_SCALE_1 / 2) / UNITS_PER_SCALE_1
    }
}

/// Reports scale changes of `surface` to `Overlay::scale_changed`.
///
/// Returns the viewport that sets the logical size of `surface`.
pub fn track(
    globals: &GlobalList,
    qh: &QueueHandle<Overlay>,
    surface: &WlSurface,
) -> Result<WpViewport> {
    let scale_manager: WpFractionalScaleManagerV1 = globals
        .bind(qh, 1..=1, NoEvents)
        .context("wp_fractional_scale is not available")?;
    let viewporter: WpViewporter = globals
        .bind(qh, 1..=1, NoEvents)
        .context("wp_viewporter is not available")?;

    scale_manager.get_fractional_scale(surface, qh, ScaleEvents);
    Ok(viewporter.get_viewport(surface, qh, NoEvents))
}

struct ScaleEvents;

impl Dispatch2<WpFractionalScaleV1, Overlay> for ScaleEvents {
    fn event(
        &self,
        overlay: &mut Overlay,
        _: &WpFractionalScaleV1,
        event: Event,
        _: &Connection,
        qh: &QueueHandle<Overlay>,
    ) {
        if let Event::PreferredScale { scale } = event {
            overlay.scale_changed(Scale(scale), qh);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_logical_to_physical() {
        assert_eq!(Scale::default().to_physical(2560), 2560);
        assert_eq!(Scale(180).to_physical(2560), 3840);
        assert_eq!(Scale(180).to_physical(1440), 2160);
    }

    #[test]
    fn converts_positions() {
        assert_eq!(
            Scale(180).position_to_physical((100.0, 50.5)),
            [150.0, 75.75]
        );
    }

    #[test]
    fn rounds_half_up() {
        assert_eq!(Scale(180).to_physical(3), 5);
        assert_eq!(Scale(150).to_physical(3), 4);
    }
}
