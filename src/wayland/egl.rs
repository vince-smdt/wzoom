//! Connects OpenGL ES 3 to a Wayland surface with EGL.

use std::ffi::c_void;
use std::ptr;

use anyhow::{Context, Result};
use khronos_egl as egl;
use smithay_client_toolkit::reexports::client::{
    Connection, Proxy, backend::ObjectId, protocol::wl_surface::WlSurface,
};
use wayland_egl::WlEglSurface;

type Egl = egl::Instance<egl::Static>;

const EGL_PLATFORM_WAYLAND: egl::Enum = 0x31D8;
const CONFIG_ATTRIBUTES: [egl::Int; 11] = [
    egl::SURFACE_TYPE,
    egl::WINDOW_BIT,
    egl::RENDERABLE_TYPE,
    egl::OPENGL_ES3_BIT,
    egl::RED_SIZE,
    8,
    egl::GREEN_SIZE,
    8,
    egl::BLUE_SIZE,
    8,
    egl::NONE,
];
const CONTEXT_ATTRIBUTES: [egl::Int; 3] = [egl::CONTEXT_MAJOR_VERSION, 3, egl::NONE];
const SWAP_WITHOUT_WAITING: egl::Int = 0;

/// A Wayland surface that OpenGL can draw on.
pub struct EglSurface {
    egl: Egl,
    display: egl::Display,
    config: egl::Config,
    context: egl::Context,
    wl_surface: ObjectId,
    target: Option<Target>,
}

struct Target {
    surface: egl::Surface,
    window: WlEglSurface,
}

impl EglSurface {
    /// Creates an OpenGL context for `wl_surface` and makes it current on this thread. Drawing is
    /// possible after the first `resize`.
    ///
    /// The result must be dropped before `wl_surface` is destroyed.
    pub fn new(connection: &Connection, wl_surface: &WlSurface) -> Result<Self> {
        let egl = Egl::new(egl::Static);
        let wl_display = connection.backend().display_ptr().cast::<c_void>();
        // SAFETY: `wl_display` comes from an open connection.
        let display = unsafe {
            egl.get_platform_display(EGL_PLATFORM_WAYLAND, wl_display, &[egl::ATTRIB_NONE])
        }
        .context("could not get the EGL display")?;
        egl.initialize(display)
            .context("could not initialize EGL")?;
        egl.bind_api(egl::OPENGL_ES_API)
            .context("OpenGL ES is not available")?;

        let config = egl
            .choose_first_config(display, &CONFIG_ATTRIBUTES)
            .context("could not list EGL configs")?
            .context("no EGL config supports OpenGL ES 3")?;
        let context = egl
            .create_context(display, config, None, &CONTEXT_ATTRIBUTES)
            .context("could not create an OpenGL context")?;

        egl.make_current(display, None, None, Some(context))
            .context("could not activate the OpenGL context")?;

        Ok(Self {
            egl,
            display,
            config,
            context,
            wl_surface: wl_surface.id(),
            target: None,
        })
    }

    /// Looks up the OpenGL functions.
    pub fn load_opengl(&self) -> glow::Context {
        // SAFETY: the OpenGL context is current, and EGL returns its function pointers.
        unsafe {
            glow::Context::from_loader_function(|name| {
                self.egl
                    .get_proc_address(name)
                    .map_or(ptr::null(), |function| function as *const c_void)
            })
        }
    }

    /// Sets the size of the next frame.
    pub fn resize(&mut self, width: i32, height: i32) -> Result<()> {
        if let Some(target) = &self.target {
            target.window.resize(width, height, 0, 0);
        } else {
            self.target = Some(self.create_target(width, height)?);
        }
        Ok(())
    }

    fn create_target(&self, width: i32, height: i32) -> Result<Target> {
        let window = WlEglSurface::new(self.wl_surface.clone(), width, height)
            .context("could not create an EGL window")?;
        // SAFETY: `window` is valid and stored next to the surface created from it.
        let surface = unsafe {
            self.egl
                .create_window_surface(self.display, self.config, window.ptr().cast_mut(), None)
        }
        .context("could not create an EGL surface")?;
        self.egl
            .make_current(
                self.display,
                Some(surface),
                Some(surface),
                Some(self.context),
            )
            .context("could not activate the EGL surface")?;
        self.egl
            .swap_interval(self.display, SWAP_WITHOUT_WAITING)
            .context("could not turn off waiting for the screen")?;
        Ok(Target { surface, window })
    }

    /// Shows what was drawn since the last call.
    pub fn present(&self) -> Result<()> {
        let target = self
            .target
            .as_ref()
            .context("the surface has no size yet")?;
        self.egl
            .swap_buffers(self.display, target.surface)
            .context("could not present the frame")
    }
}

impl Drop for EglSurface {
    fn drop(&mut self) {
        let _ = self.egl.make_current(self.display, None, None, None);
        if let Some(target) = &self.target {
            let _ = self.egl.destroy_surface(self.display, target.surface);
        }
        let _ = self.egl.destroy_context(self.display, self.context);
        let _ = self.egl.terminate(self.display);
    }
}
