use glow::HasContext;

/// slint draws over the whole screen every frame, so need a framebuffer to render to a image
pub struct Framebuffer {
    pub fbo: glow::Framebuffer,
    pub color: glow::Texture,
    pub depth_stencil: glow::Renderbuffer,
    pub width: i32,
    pub height: i32,
    pub gl: Box<glow::Context>,
}

impl Framebuffer {
    pub fn new(gl: Box<glow::Context>, width: i32, height: i32) -> Self {
        unsafe {
            let fbo = gl.create_framebuffer().expect("create framebuffer");
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));

            let color = gl.create_texture().expect("create texture");
            gl.bind_texture(glow::TEXTURE_2D, Some(color));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA as i32,
                width,
                height,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as i32,
            );
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(color),
                0,
            );

            // packed depth+stencil
            let depth_stencil = gl.create_renderbuffer().expect("create renderbuffer");
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth_stencil));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH24_STENCIL8, width, height);

            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::DEPTH_ATTACHMENT,
                glow::RENDERBUFFER,
                Some(depth_stencil),
            );
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::STENCIL_ATTACHMENT,
                glow::RENDERBUFFER,
                Some(depth_stencil),
            );

            let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            assert!(
                status == glow::FRAMEBUFFER_COMPLETE,
                "Framebuffer incomplete: {status}"
            );

            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_renderbuffer(glow::RENDERBUFFER, None);

            Framebuffer {
                fbo,
                color,
                depth_stencil,
                width,
                height,
                gl,
            }
        }
    }

    pub fn bind(&self) {
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
        }
    }

    pub fn unbind(&self) {
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
    }
}

impl Drop for Framebuffer {
    fn drop(&mut self) {
        unsafe {
            self.gl.delete_framebuffer(self.fbo);
            self.gl.delete_renderbuffer(self.depth_stencil);
            self.gl.delete_texture(self.color);
        }
    }
}
