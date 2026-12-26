//! Draws the scene with OpenGL ES 3.

use anyhow::{Context, Result, anyhow, bail, ensure};
use glow::HasContext;
use image::RgbaImage;

use crate::view::ImageRect;
use crate::wayland::egl::EglSurface;

const HIDDEN: [f32; 2] = [0.0, 0.0];
const SCREEN_CORNERS: i32 = 4;

/// Texture slots, which let the shader use two images at once.
const IMAGE_SLOT: u32 = 0;
const LABEL_SLOT: u32 = 1;

/// Everything shown in one frame.
pub struct Scene {
    pub image: ImageRect,
    pub flashlight: Option<Spotlight>,
    pub crosshair: Option<Crosshair>,
    pub label: Option<Label>,
}

/// An image drawn above everything else, at a position in physical pixels.
pub struct Label {
    pub top_left: [f32; 2],
    pub image: RgbaImage,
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
    surface: EglSurface,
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
    label_top_left: glow::UniformLocation,
    label_size: glow::UniformLocation,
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
            label_top_left: find("label_top_left")?,
            label_size: find("label_size")?,
        })
    }
}

impl Renderer {
    /// Prepares to draw on `surface`, and uploads `image` to the GPU.
    pub fn new(surface: EglSurface, image: &RgbaImage) -> Result<Self> {
        let gl = surface.load_opengl();
        ensure_size_is_supported(&gl, image)?;
        create_texture(&gl, IMAGE_SLOT)?;
        create_texture(&gl, LABEL_SLOT)?;
        upload(&gl, IMAGE_SLOT, image)?;
        let program = activate_program(&gl)?;
        assign_slot(&gl, program, "image", IMAGE_SLOT);
        assign_slot(&gl, program, "label", LABEL_SLOT);
        let uniforms = Uniforms::find(&gl, program)?;

        Ok(Self {
            surface,
            gl,
            uniforms,
        })
    }

    /// Sets the size used by the next `draw`.
    pub fn resize(&self, width: i32, height: i32) {
        self.surface.resize(width, height);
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

        if let Some(label) = scene.label {
            upload(gl, LABEL_SLOT, &label.image)?;
            let size = [label.image.width(), label.image.height()];
            set_pair(&uniforms.label_top_left, label.top_left);
            set_pair(&uniforms.label_size, size.map(|length| length as f32));
        } else {
            set_pair(&uniforms.label_size, HIDDEN);
        }

        // SAFETY: the OpenGL context is current.
        unsafe { gl.draw_arrays(glow::TRIANGLE_STRIP, 0, SCREEN_CORNERS) };
        self.surface.present()
    }
}

fn ensure_size_is_supported(gl: &glow::Context, image: &RgbaImage) -> Result<()> {
    // SAFETY: the OpenGL context is current.
    let max = unsafe { gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) };
    let (width, height) = image.dimensions();
    ensure!(
        width.max(height) <= max.unsigned_abs(),
        "the image is {width}x{height}, but the graphics card supports at most {max}x{max}"
    );
    Ok(())
}

/// Creates an empty texture in `slot`.
fn create_texture(gl: &glow::Context, slot: u32) -> Result<()> {
    // SAFETY: the OpenGL context is current.
    unsafe {
        let texture = gl.create_texture().map_err(|error| anyhow!(error))?;
        gl.active_texture(glow::TEXTURE0 + slot);
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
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

/// Connects the shader's sampler `name` to the texture in `slot`.
fn assign_slot(gl: &glow::Context, program: glow::Program, name: &str, slot: u32) {
    // SAFETY: the OpenGL context is current, and `program` is in use.
    unsafe {
        let sampler = gl.get_uniform_location(program, name);
        gl.uniform_1_i32(sampler.as_ref(), slot as i32);
    }
}

/// Replaces the contents of the texture in `slot` with `image`.
fn upload(gl: &glow::Context, slot: u32, image: &RgbaImage) -> Result<()> {
    let (width, height) = (
        i32::try_from(image.width())?,
        i32::try_from(image.height())?,
    );
    // SAFETY: the OpenGL context is current, and `image` holds width x height RGBA pixels.
    unsafe {
        gl.active_texture(glow::TEXTURE0 + slot);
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
