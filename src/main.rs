#![allow(dead_code)]
use std::ffi::c_void;

use femtovg::{Canvas, Color, Paint, Path, renderer::OpenGl};
use slint::{BorrowedOpenGLTextureBuilder, Window};

use crate::framebuffer::Framebuffer;

slint::include_modules!();

mod framebuffer;

struct DrawingContext {
    canvas: Canvas<OpenGl>,
    paint: Paint,
    prev_touch_info: TouchInfo,
    framebuffer: Framebuffer,
}

impl DrawingContext {
    fn new<F>(get_proc_address: F, width: u32, height: u32, window: &Window) -> Self
    where
        F: Fn(&std::ffi::CStr) -> *const c_void,
    {
        let paint = Paint::color(Color::white())
            .with_anti_alias(true)
            .with_line_join(femtovg::LineJoin::Round)
            .with_stencil_strokes(false)
            .with_line_width(10.0)
            .with_line_cap(femtovg::LineCap::Round);

        let renderer = unsafe { OpenGl::new_from_function_cstr(&get_proc_address).unwrap() };
        let gl = unsafe { glow::Context::from_loader_function_cstr(&get_proc_address) };

        let framebuffer = Framebuffer::new(gl, width as i32, height as i32);

        let mut canvas = Canvas::new(renderer).unwrap();

        // canvas uses screen position regardless of framebuffer dimensions/position
        canvas.set_size(
            window.size().width,
            window.size().height,
            window.scale_factor(),
        );

        Self {
            canvas,
            paint,
            prev_touch_info: TouchInfo::default(),
            framebuffer,
        }
    }

    fn render(&mut self, app: &App) {
        let touch_info = app.get_touch_info();
        if !touch_info.pressed {
            self.prev_touch_info = touch_info;
            return;
        }

        let mut path = Path::new();
        if !self.prev_touch_info.pressed {
            path.circle(touch_info.x, touch_info.y, self.paint.line_width() / 2.0);

            self.canvas.fill_path(&path, &self.paint);
        } else {
            path.move_to(self.prev_touch_info.x, self.prev_touch_info.y);
            path.line_to(touch_info.x, touch_info.y);

            self.canvas.stroke_path(&path, &self.paint);
        }

        self.framebuffer.bind();
        self.canvas.flush();
        self.framebuffer.unbind();

        self.prev_touch_info = touch_info;
    }
}

fn main() {
    if cfg!(not(target_os = "linux")) {
        slint::BackendSelector::new()
            .require_opengl_es()
            .select()
            .expect("Unable to create Slint backend with OpenGL ES renderer");
    }

    let app = App::new().unwrap();
    let mut drawing_context = None;

    let app_handle = app.clone_strong();
    app.window()
        .set_rendering_notifier(move |state, graphics_api| match state {
            slint::RenderingState::RenderingSetup => {
                let slint::GraphicsAPI::NativeOpenGL { get_proc_address } = graphics_api else {
                    panic!("graphics api should be opengl");
                };
                let width = app_handle.get_requested_texture_width() as u32;
                let height = app_handle.get_requested_texture_height() as u32;
                println!("Setting up rendering: width = {width}, height = {height}");

                let context =
                    DrawingContext::new(get_proc_address, width, height, app_handle.window());
                let canvas_image = unsafe {
                    BorrowedOpenGLTextureBuilder::new_gl_2d_rgba_texture(
                        context.framebuffer.color.0,
                        (width, height).into(),
                    )
                    .origin(slint::BorrowedOpenGLTextureOrigin::BottomLeft)
                    .build()
                };
                app_handle.set_canvas_image(canvas_image);
                drawing_context = Some(context);
            }
            slint::RenderingState::BeforeRendering => {
                if let Some(drawing_context) = drawing_context.as_mut() {
                    drawing_context.render(&app_handle);
                    app_handle.window().request_redraw();
                }
            }
            slint::RenderingState::AfterRendering => {}
            slint::RenderingState::RenderingTeardown => {
                drop(drawing_context.take());
            }
            _ => {}
        })
        .expect("Unable to set rendering notifier");

    app.run().unwrap();
}
