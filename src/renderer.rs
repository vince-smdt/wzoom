//! Draws on a Wayland surface with OpenGL ES 3, using EGL to connect the two.

use std::ffi::c_void;
use std::ptr;

use anyhow::{Context, Result};
use glow::HasContext;
use khronos_egl as egl;
use smithay_client_toolkit::reexports::client::{
    Connection, Proxy, protocol::wl_surface::WlSurface,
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
const SIZE_UNTIL_RESIZED: (i32, i32) = (1, 1);
const BACKGROUND_GRAY: f32 = 32.0 / 255.0;
const OPAQUE: f32 = 1.0;

pub struct Renderer {
    egl: Egl,
    display: egl::Display,
    context: egl::Context,
    surface: egl::Surface,
    window: WlEglSurface,
    gl: glow::Context,
}

impl Renderer {
    /// Creates an OpenGL context that draws on `wl_surface`, and makes it current on this thread.
    ///
    /// The renderer must be dropped before `wl_surface` is destroyed.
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

        let (width, height) = SIZE_UNTIL_RESIZED;
        let window = WlEglSurface::new(wl_surface.id(), width, height)
            .context("could not create an EGL window")?;
        // SAFETY: `window` is valid and stored next to the surface created from it.
        let surface =
            unsafe { egl.create_window_surface(display, config, window.ptr().cast_mut(), None) }
                .context("could not create an EGL surface")?;
        egl.make_current(display, Some(surface), Some(surface), Some(context))
            .context("could not activate the OpenGL context")?;

        // SAFETY: the OpenGL context is current, and EGL returns its function pointers.
        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                egl.get_proc_address(name)
                    .map_or(ptr::null(), |function| function as *const c_void)
            })
        };

        Ok(Self {
            egl,
            display,
            context,
            surface,
            window,
            gl,
        })
    }

    /// Sets the size used by the next `draw`.
    pub fn resize(&self, width: i32, height: i32) {
        self.window.resize(width, height, 0, 0);
        // SAFETY: the OpenGL context is current.
        unsafe { self.gl.viewport(0, 0, width, height) };
    }

    /// Fills the surface with the background color and presents it.
    pub fn draw(&self) -> Result<()> {
        // SAFETY: the OpenGL context is current.
        unsafe {
            self.gl
                .clear_color(BACKGROUND_GRAY, BACKGROUND_GRAY, BACKGROUND_GRAY, OPAQUE);
            self.gl.clear(glow::COLOR_BUFFER_BIT);
        }
        self.egl
            .swap_buffers(self.display, self.surface)
            .context("could not present the frame")
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        let _ = self.egl.make_current(self.display, None, None, None);
        let _ = self.egl.destroy_surface(self.display, self.surface);
        let _ = self.egl.destroy_context(self.display, self.context);
        let _ = self.egl.terminate(self.display);
    }
}
