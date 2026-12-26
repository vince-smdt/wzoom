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

use super::{App, NoEvents};
use crate::scaling::Scale;

/// Reports scale changes of `surface` to `App::scale_changed`.
///
/// Returns the viewport that sets the logical size of `surface`.
pub fn track(
    globals: &GlobalList,
    qh: &QueueHandle<App>,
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

impl Dispatch2<WpFractionalScaleV1, App> for ScaleEvents {
    fn event(
        &self,
        app: &mut App,
        _: &WpFractionalScaleV1,
        event: Event,
        _: &Connection,
        qh: &QueueHandle<App>,
    ) {
        if let Event::PreferredScale { scale } = event {
            app.scale_changed(Scale::from_units(scale), qh);
        }
    }
}
