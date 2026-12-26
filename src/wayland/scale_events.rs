//! Tracks the scale of the output.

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

use super::{NoEvents, Overlay};
use crate::scaling::Scale;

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
            overlay.scale_changed(Scale::from_units(scale), qh);
        }
    }
}
