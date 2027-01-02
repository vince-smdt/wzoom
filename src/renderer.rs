//! Draws the scene with OpenGL ES 3.

use anyhow::{Context, Result, anyhow, bail, ensure};
use glow::HasContext;
use image::{Rgb, RgbaImage};

use crate::view::ImageRect;
use crate::wayland::egl::EglSurface;

/// The color around the image and behind its transparent parts.
pub const BACKGROUND: Rgb<u8> = Rgb([32; 3]);

const SCREEN_CORNERS: i32 = 4;

/// Below this zoom, `LINEAR` filtering skips image pixels.
const SMALLEST_ZOOM_WITHOUT_COPIES: f64 = 0.5;

/// Texture slots, which let the shader use two images at once.
const IMAGE_SLOT: u32 = 0;
const LABEL_SLOT: u32 = 1;

/// Everything shown in one frame. Positions and sizes are in physical pixels.
pub struct Scene {
    /// Physical pixels per logical pixel.
    pub scale: f64,
    pub image: ImageRect,
    pub flashlight: Option<FlashlightCircle>,
    pub crosshair: Option<Crosshair>,
    pub label: Option<Label>,
}

/// An image drawn above everything else.
pub struct Label {
    pub top_left: [f64; 2],
    pub image: RgbaImage,
}

/// Two lines across the screen and an outline around one image pixel.
pub struct Crosshair {
    pub center: [f64; 2],
    /// Size of the outlined image pixel, or 0 for no outline.
    pub pixel_size: f64,
}

/// A bright circle with the area around it darkened.
pub struct FlashlightCircle {
    pub center: [f64; 2],
    pub radius: f64,
    /// Darkness ratio outside the circle, from 0 to 1.
    pub darkness: f64,
}

pub struct Renderer {
    surface: EglSurface,
    gl: glow::Context,
    uniforms: Uniforms,
    image_width: f64,
    /// Whether the graphics card has smaller copies of the image (mipmaps).
    has_smaller_copies: bool,
}

/// The shader inputs that change between frames.
struct Uniforms {
    image_top_left: glow::UniformLocation,
    image_size: glow::UniformLocation,
    screen_size: glow::UniformLocation,
    scale: glow::UniformLocation,
    flashlight_visible: glow::UniformLocation,
    flashlight_center: glow::UniformLocation,
    flashlight_radius: glow::UniformLocation,
    flashlight_darkness: glow::UniformLocation,
    crosshair_visible: glow::UniformLocation,
    crosshair_center: glow::UniformLocation,
    crosshair_pixel_size: glow::UniformLocation,
    label_visible: glow::UniformLocation,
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
            scale: find("scale")?,
            flashlight_visible: find("flashlight_visible")?,
            flashlight_center: find("flashlight_center")?,
            flashlight_radius: find("flashlight_radius")?,
            flashlight_darkness: find("flashlight_darkness")?,
            crosshair_visible: find("crosshair_visible")?,
            crosshair_center: find("crosshair_center")?,
            crosshair_pixel_size: find("crosshair_pixel_size")?,
            label_visible: find("label_visible")?,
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
        assign_color(&gl, program, "background_color", BACKGROUND);
        let uniforms = Uniforms::find(&gl, program)?;

        Ok(Self {
            surface,
            gl,
            uniforms,
            image_width: image.width().into(),
            has_smaller_copies: false,
        })
    }

    /// Sets the size used by the next `draw`.
    pub fn resize(&mut self, width: i32, height: i32) -> Result<()> {
        self.surface.resize(width, height)?;
        // SAFETY: the OpenGL context is current.
        unsafe {
            self.gl.draw_buffers(&[glow::BACK]);
            self.gl.viewport(0, 0, width, height);
        }
        self.set_pair(&self.uniforms.screen_size, [width, height].map(f64::from));
        Ok(())
    }

    /// Draws the scene and presents the frame.
    pub fn draw(&mut self, scene: Scene) -> Result<()> {
        self.choose_image_filter(scene.image.size[0] / self.image_width);
        let uniforms = &self.uniforms;
        self.set_number(&uniforms.scale, scene.scale);
        self.set_pair(&uniforms.image_top_left, scene.image.top_left);
        self.set_pair(&uniforms.image_size, scene.image.size);

        self.set_flag(&uniforms.flashlight_visible, scene.flashlight.is_some());
        if let Some(flashlight) = scene.flashlight {
            self.set_pair(&uniforms.flashlight_center, flashlight.center);
            self.set_number(&uniforms.flashlight_radius, flashlight.radius);
            self.set_number(&uniforms.flashlight_darkness, flashlight.darkness);
        }

        self.set_flag(&uniforms.crosshair_visible, scene.crosshair.is_some());
        if let Some(crosshair) = scene.crosshair {
            self.set_pair(&uniforms.crosshair_center, crosshair.center);
            self.set_number(&uniforms.crosshair_pixel_size, crosshair.pixel_size);
        }

        self.set_flag(&uniforms.label_visible, scene.label.is_some());
        if let Some(label) = scene.label {
            upload(&self.gl, LABEL_SLOT, &label.image)?;
            let size = [label.image.width(), label.image.height()];
            self.set_pair(&uniforms.label_top_left, label.top_left);
            self.set_pair(&uniforms.label_size, size.map(f64::from));
        }

        // SAFETY: the OpenGL context is current.
        unsafe { self.gl.draw_arrays(glow::TRIANGLE_STRIP, 0, SCREEN_CORNERS) };
        self.surface.present()
    }

    /// Draws the image from smaller copies when it is shown at less than half its size, so that thin
    /// lines stay visible. The copies are created the first time.
    fn choose_image_filter(&mut self, zoom: f64) {
        let use_smaller_copies = zoom < SMALLEST_ZOOM_WITHOUT_COPIES;
        let filter = if use_smaller_copies {
            glow::LINEAR_MIPMAP_LINEAR
        } else {
            glow::LINEAR
        };
        // SAFETY: the OpenGL context is current.
        unsafe {
            self.gl.active_texture(glow::TEXTURE0 + IMAGE_SLOT);
            if use_smaller_copies && !self.has_smaller_copies {
                self.gl.generate_mipmap(glow::TEXTURE_2D);
                self.has_smaller_copies = true;
            }
            self.gl
                .tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, filter as i32);
        }
    }

    fn set_pair(&self, uniform: &glow::UniformLocation, [x, y]: [f64; 2]) {
        // SAFETY: the OpenGL context is current.
        unsafe { self.gl.uniform_2_f32(Some(uniform), x as f32, y as f32) };
    }

    fn set_number(&self, uniform: &glow::UniformLocation, value: f64) {
        // SAFETY: the OpenGL context is current.
        unsafe { self.gl.uniform_1_f32(Some(uniform), value as f32) };
    }

    fn set_flag(&self, uniform: &glow::UniformLocation, value: bool) {
        // SAFETY: the OpenGL context is current.
        unsafe { self.gl.uniform_1_i32(Some(uniform), value.into()) };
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

/// Sets the shader's color `name`.
fn assign_color(gl: &glow::Context, program: glow::Program, name: &str, color: Rgb<u8>) {
    let [red, green, blue] = color.0.map(|channel| f32::from(channel) / 255.0);
    // SAFETY: the OpenGL context is current, and `program` is in use.
    unsafe {
        let uniform = gl.get_uniform_location(program, name);
        gl.uniform_3_f32(uniform.as_ref(), red, green, blue);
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
