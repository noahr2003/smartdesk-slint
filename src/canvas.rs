use std::ffi::c_void;

use femtovg::{Color, LineCap, LineJoin, Paint, Path, Transform2D, renderer::OpenGl};
use glow::Context;
use slint::Window;

use crate::{
    framebuffer::Framebuffer,
    model::{Board, Mark, SavedView},
};

pub enum BoardCanvas {
    Uninit(UninitCanvas),
    Init(InitCanvas),
}

impl BoardCanvas {
    pub fn new<F>(get_proc_address: F) -> Self
    where
        F: Fn(&std::ffi::CStr) -> *const c_void,
    {
        let renderer = unsafe { OpenGl::new_from_function_cstr(&get_proc_address).unwrap() };
        let gl = Box::new(unsafe { glow::Context::from_loader_function_cstr(&get_proc_address) });

        Self::Uninit(UninitCanvas { gl, renderer })
    }
}

pub struct UninitCanvas {
    gl: Box<Context>,
    renderer: OpenGl,
}

impl UninitCanvas {
    pub fn set_size(mut self, width: u32, height: u32, window: &Window) -> InitCanvas {
        let framebuffer = Framebuffer::new(self.gl, width as i32, height as i32);
        self.renderer.set_screen_target(Some(framebuffer.fbo));

        let mut canvas = femtovg::Canvas::new(self.renderer).unwrap();
        canvas.set_size(width, height, 1.0);

        let mut transform = Transform2D::translation(0.0, (window.size().height - height) as f32);
        transform.scale(1.0, height as f32 / window.size().height as f32);

        canvas.set_transform(&transform);

        InitCanvas {
            canvas,
            framebuffer,
        }
    }
}

pub struct InitCanvas {
    canvas: femtovg::Canvas<OpenGl>,
    pub framebuffer: Framebuffer,
}

impl InitCanvas {
    pub fn render(&mut self, board: &Board, dark: bool, _tick: usize) {
        let w = self.framebuffer.width as u32;
        let h = self.framebuffer.height as u32;
        self.canvas.clear_rect(0, 0, w, h, board_background(dark));
        self.canvas.save();

        self.canvas
            .translate(board.camera.offset.x, board.camera.offset.y);
        self.canvas.scale(board.camera.scale, board.camera.scale);
        for mark in &board.marks {
            self.draw_mark(mark);
        }
        if let Some(mark) = &board.draft {
            self.draw_mark(mark);
        }
        for view in &board.views {
            self.draw_view(view, dark);
        }
        self.canvas.restore();

        self.framebuffer.bind();
        self.canvas.flush();
        self.framebuffer.unbind();
    }

    fn draw_mark(&mut self, mark: &Mark) {
        let mut path = Path::new();
        match mark {
            Mark::Stroke {
                points,
                color,
                width,
                highlighter,
            } => {
                if points.is_empty() {
                    return;
                }
                path.move_to(points[0].x, points[0].y);
                if points.len() == 1 {
                    path.circle(points[0].x, points[0].y, width / 2.0);
                    self.canvas
                        .fill_path(&path, &Paint::color(ink_color(*color, *highlighter)));
                    return;
                }
                for point in &points[1..] {
                    path.line_to(point.x, point.y);
                }
                let paint = Paint::color(ink_color(*color, *highlighter))
                    .with_line_width(*width)
                    .with_line_cap(LineCap::Round)
                    .with_line_join(LineJoin::Round);
                self.canvas.stroke_path(&path, &paint);
            }
            Mark::Arrow {
                start,
                end,
                color,
                width,
            } => {
                let dx = end.x - start.x;
                let dy = end.y - start.y;
                let length = (dx * dx + dy * dy).sqrt();
                if length < 1.0 {
                    return;
                }
                let ux = dx / length;
                let uy = dy / length;
                let wing = (width * 4.0).max(12.0);
                path.move_to(start.x, start.y);
                path.line_to(end.x, end.y);
                path.move_to(
                    end.x - ux * wing - uy * wing * 0.5,
                    end.y - uy * wing + ux * wing * 0.5,
                );
                path.line_to(end.x, end.y);
                path.line_to(
                    end.x - ux * wing + uy * wing * 0.5,
                    end.y - uy * wing - ux * wing * 0.5,
                );
                self.canvas.stroke_path(
                    &path,
                    &Paint::color(ink_color(*color, false))
                        .with_line_width(*width)
                        .with_line_cap(LineCap::Round)
                        .with_line_join(LineJoin::Round),
                );
            }
        }
    }

    fn draw_view(&mut self, view: &SavedView, dark: bool) {
        let (x, y, w, h) = (view.position.x, view.position.y, view.size.x, view.size.y);
        let mut border = Path::new();
        border.rect(x, y, w, h);
        self.canvas.fill_path(
            &border,
            &Paint::color(if dark {
                Color::rgb(36, 36, 36)
            } else {
                Color::rgb(250, 250, 250)
            }),
        );
        self.canvas.stroke_path(
            &border,
            &Paint::color(if dark {
                Color::rgb(209, 209, 209)
            } else {
                Color::rgb(176, 176, 176)
            })
            .with_line_width(2.0),
        );

        let preview_x = x + 8.0;
        let preview_y = y + 8.0;
        let preview_w = w - 16.0;
        let preview_h = h - 31.0;
        let mut preview = Path::new();
        preview.rect(preview_x, preview_y, preview_w, preview_h);
        self.canvas
            .fill_path(&preview, &Paint::color(board_background(view.dark)));
        self.canvas.save();
        self.canvas
            .scissor(preview_x, preview_y, preview_w, preview_h);
        self.canvas.translate(preview_x, preview_y);
        let sx = preview_w / view.viewport.x;
        let sy = preview_h / view.viewport.y;
        self.canvas.scale(sx, sy);
        self.canvas
            .translate(view.camera.offset.x, view.camera.offset.y);
        self.canvas.scale(view.camera.scale, view.camera.scale);
        for mark in &view.snapshot {
            self.draw_mark(mark);
        }
        self.canvas.restore();
    }
}

fn board_background(dark: bool) -> Color {
    // Match UiPalette.canvas while retaining the theme captured by saved views.
    let gray = if dark { 237 } else { 252 };
    Color::rgb(gray, gray, gray)
}

fn ink_color(mut color: Color, highlighter: bool) -> Color {
    if highlighter {
        color.a = 0.35;
    }
    color
}
