//! Draws an image on a Wayland surface with OpenGL ES 3, using EGL to connect the two.

use std::ffi::c_void;
use std::ptr;

use anyhow::{Context, Result, anyhow, bail};
use glow::HasContext;
use image::RgbaImage;
use khronos_egl as egl;
use smithay_client_toolkit::reexports::client::{
    Connection, Proxy, protocol::wl_surface::WlSurface,
};
use wayland_egl::WlEglSurface;

use crate::view::ImageRect;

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
const SIZE_UNTIL_RESIZED: (i32, i32) = (1, 1);
const SCREEN_CORNERS: i32 = 4;

/// Everything shown in one frame.
pub struct Scene {
    pub image: ImageRect,
    pub flashlight: Option<Spotlight>,
    pub crosshair: Option<Crosshair>,
}

/// Two lines across the screen and an outline around one image pixel, in physical pixels.
pub struct Crosshair {
    pub center: [f32; 2],
    /// Size of the outlined image pixel, or 0 for no outline.
    pub pixel_size: f32,
}

/// A bright circle, in physical pixels, with the area around it darkened.
#[derive(Default)]
pub struct Spotlight {
    pub center: [f32; 2],
    pub radius: f32,
    /// Darkness ratio outside the circle, from 0 to 1.
    pub darkness: f32,
}

pub struct Renderer {
    egl: Egl,
    display: egl::Display,
    context: egl::Context,
    surface: egl::Surface,
    window: WlEglSurface,
    gl: glow::Context,
    uniforms: Uniforms,
}

/// The shader inputs that change between frames.
struct Uniforms {
    image_top_left: glow::UniformLocation,
    image_size: glow::UniformLocation,
    screen_size: glow::UniformLocation,
    flashlight_center: glow::UniformLocation,
    flashlight_radius: glow::UniformLocation,
    flashlight_darkness: glow::UniformLocation,
    crosshair_visible: glow::UniformLocation,
    crosshair_center: glow::UniformLocation,
    crosshair_pixel_size: glow::UniformLocation,
}

impl Uniforms {
    fn find(gl: &glow::Context, program: glow::Program) -> Result<Self> {
        // SAFETY: the OpenGL context is current, and `program` belongs to it.
        let find = |name| unsafe {
            gl.get_uniform_location(program, name)
                .with_context(|| format!("the shaders have no uniform {name}"))
        };
        Ok(Self {
            image_top_left: find("image_top_left")?,
            image_size: find("image_size")?,
            screen_size: find("screen_size")?,
            flashlight_center: find("flashlight_center")?,
            flashlight_radius: find("flashlight_radius")?,
            flashlight_darkness: find("flashlight_darkness")?,
            crosshair_visible: find("crosshair_visible")?,
            crosshair_center: find("crosshair_center")?,
            crosshair_pixel_size: find("crosshair_pixel_size")?,
        })
    }
}

impl Renderer {
    /// Creates an OpenGL context for `wl_surface`, makes it current on this thread, and uploads
    /// `image` to the GPU.
    ///
    /// The renderer must be dropped before `wl_surface` is destroyed.
    pub fn new(connection: &Connection, wl_surface: &WlSurface, image: &RgbaImage) -> Result<Self> {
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
        egl.swap_interval(display, SWAP_WITHOUT_WAITING)
            .context("could not turn off waiting for the screen")?;

        // SAFETY: the OpenGL context is current, and EGL returns its function pointers.
        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                egl.get_proc_address(name)
                    .map_or(ptr::null(), |function| function as *const c_void)
            })
        };

        upload_image(&gl, image)?;
        let program = activate_program(&gl)?;
        let uniforms = Uniforms::find(&gl, program)?;

        Ok(Self {
            egl,
            display,
            context,
            surface,
            window,
            gl,
            uniforms,
        })
    }

    /// Sets the size used by the next `draw`.
    pub fn resize(&self, width: i32, height: i32) {
        self.window.resize(width, height, 0, 0);
        // SAFETY: the OpenGL context is current.
        unsafe {
            self.gl.viewport(0, 0, width, height);
            self.gl.uniform_2_f32(
                Some(&self.uniforms.screen_size),
                width as f32,
                height as f32,
            );
        }
    }

    /// Draws the scene and presents the frame.
    pub fn draw(&self, scene: Scene) -> Result<()> {
        let flashlight = scene.flashlight.unwrap_or_default();
        let (gl, uniforms) = (&self.gl, &self.uniforms);
        let set_pair = |location, [x, y]: [f32; 2]| {
            // SAFETY: the OpenGL context is current.
            unsafe { gl.uniform_2_f32(Some(location), x, y) };
        };
        let set_number = |location, value| {
            // SAFETY: the OpenGL context is current.
            unsafe { gl.uniform_1_f32(Some(location), value) };
        };
        set_pair(&uniforms.image_top_left, scene.image.top_left);
        set_pair(&uniforms.image_size, scene.image.size);
        set_pair(&uniforms.flashlight_center, flashlight.center);
        set_number(&uniforms.flashlight_radius, flashlight.radius);
        set_number(&uniforms.flashlight_darkness, flashlight.darkness);

        // SAFETY: the OpenGL context is current.
        unsafe {
            gl.uniform_1_i32(
                Some(&uniforms.crosshair_visible),
                scene.crosshair.is_some().into(),
            );
        }
        if let Some(crosshair) = scene.crosshair {
            set_pair(&uniforms.crosshair_center, crosshair.center);
            set_number(&uniforms.crosshair_pixel_size, crosshair.pixel_size);
        }

        // SAFETY: the OpenGL context is current.
        unsafe { gl.draw_arrays(glow::TRIANGLE_STRIP, 0, SCREEN_CORNERS) };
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

/// Copies `image` into a new texture and binds it for drawing.
fn upload_image(gl: &glow::Context, image: &RgbaImage) -> Result<()> {
    let (width, height) = (
        i32::try_from(image.width())?,
        i32::try_from(image.height())?,
    );
    // SAFETY: the OpenGL context is current, and `image` holds width x height RGBA pixels.
    unsafe {
        let texture = gl.create_texture().map_err(|error| anyhow!(error))?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            width,
            height,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(image.as_raw())),
        );
        for (parameter, value) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, value as i32);
        }
    }
    Ok(())
}

/// Compiles the shaders, links them into a program, and uses it for drawing.
fn activate_program(gl: &glow::Context) -> Result<glow::Program> {
    // SAFETY: the OpenGL context is current.
    unsafe {
        let program = gl.create_program().map_err(|error| anyhow!(error))?;
        for (kind, source) in [
            (glow::VERTEX_SHADER, include_str!("shaders/screen.vert")),
            (glow::FRAGMENT_SHADER, include_str!("shaders/screen.frag")),
        ] {
            let shader = gl.create_shader(kind).map_err(|error| anyhow!(error))?;
            gl.shader_source(shader, source);
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                bail!(
                    "could not compile a shader: {}",
                    gl.get_shader_info_log(shader)
                );
            }
            gl.attach_shader(program, shader);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            bail!(
                "could not link the shaders: {}",
                gl.get_program_info_log(program)
            );
        }
        gl.use_program(Some(program));
        Ok(program)
    }
}
