use std::{
    cell::Cell,
    ffi::c_void,
    mem,
    rc::Rc,
    sync::mpsc::{Receiver, Sender},
    time::{Duration, Instant},
};

use slint::{BorrowedOpenGLTextureBuilder, ComponentHandle};

use crate::{
    App, CredentialField, MessageDispatch, PointerPhase, canvas::BoardCanvas,
    handwriting::InputEvent, message::*, model::Model, ocr::OcrWorker, util::*, view,
};

pub struct Runtime {
    pub app: App,
    pub app_canvas: Option<BoardCanvas>,
    pub model: Model,
    pub receiver: Receiver<Message>,
    pub ocr: OcrWorker<Credential>,
    pub handwriting_pause: Duration,
}

impl Runtime {
    pub fn tick(&mut self, tick: usize) {
        let mut changed = false;
        let mut board_changed = false;

        if self.model.tab == Tab::Board {
            let width = self.app.get_requested_texture_width().max(1) as u32;
            let height = self.app.get_requested_texture_height().max(1) as u32;

            match mem::take(&mut self.app_canvas) {
                None => panic!("pass_proc_address should have been called by now"),
                Some(BoardCanvas::Uninit(uninit_canvas)) => {
                    let init = uninit_canvas.set_size(width, height, self.app.window());
                    let canvas_image = unsafe {
                        BorrowedOpenGLTextureBuilder::new_gl_2d_rgba_texture(
                            init.framebuffer.color.0,
                            (width, height).into(),
                        )
                        .origin(slint::BorrowedOpenGLTextureOrigin::BottomLeft)
                        .build()
                    };

                    self.app.set_canvas_image(canvas_image);
                    self.app_canvas = Some(BoardCanvas::Init(init));
                    board_changed = true;
                }
                Some(b) => self.app_canvas = Some(b),
            };

            self.model.board.viewport = Point {
                x: width as f32,
                y: height as f32,
            };
        }
        for message in self.receiver.try_iter() {
            if matches!(
                &message,
                Message::SelectTab(Tab::Board)
                    | Message::SelectTool(_)
                    | Message::ToggleTheme
                    | Message::ToggleFingerMode
                    | Message::CreateView
                    | Message::OpenView(_)
                    | Message::Zoom { .. }
                    | Message::PointerDown(_)
                    | Message::PointerMove(_)
                    | Message::PointerUp(_)
                    | Message::PointerCancel
                    | Message::PinchStart(_)
                    | Message::PinchUpdate { .. }
                    | Message::PinchEnd
                    | Message::Undo
                    | Message::Redo
            ) {
                board_changed = true;
            }
            match self.model.update(message) {
                // TODO
                _ => {}
            }
            changed = true;
        }

        let now = Instant::now();
        for credential in Credential::ALL {
            let input = self.model.account.input_mut(credential);
            if let Some(request) = input.take_request(now, self.handwriting_pause) {
                let revision = request.revision;
                if !self.ocr.submit(credential, request) {
                    input.finish(revision, Err(()));
                }
                changed = true;
            }
        }

        if changed {
            view(&self.app, &self.model);
        }
        if board_changed && let Some(BoardCanvas::Init(canvas)) = &mut self.app_canvas {
            canvas.render(&self.model.board, self.model.dark, tick);
        }
        if changed || board_changed {
            self.app.window().request_redraw();
        }
    }

    pub fn pass_proc_address<F>(&mut self, get_proc_address: F)
    where
        F: Fn(&std::ffi::CStr) -> *const c_void,
    {
        assert!(self.app_canvas.is_none());

        self.app_canvas = Some(BoardCanvas::new(get_proc_address));
    }
}

/// Maps events on slint side to runtime messages
pub fn bind_dispatch(app: &App, sender: Sender<Message>) {
    let dispatch = app.global::<MessageDispatch>();
    let active_finger = Rc::new(Cell::new(None::<i32>));

    let tx = sender.clone();
    dispatch.on_select_tab(move |tab| {
        let _ = tx.send(Message::SelectTab(tab_from_ui(tab)));
    });
    let tx = sender.clone();
    dispatch.on_select_tool(move |tool| {
        let _ = tx.send(Message::SelectTool(tool_from_ui(tool)));
    });
    let tx = sender.clone();
    dispatch.on_select_color(move |index| {
        let _ = tx.send(Message::SelectColor(index));
    });
    let tx = sender.clone();
    dispatch.on_select_size(move |size| {
        let _ = tx.send(Message::SelectSize(size_from_ui(size)));
    });
    let tx = sender.clone();
    dispatch.on_open_size_editor(move |size| {
        let _ = tx.send(Message::OpenSizeEditor(size_from_ui(size)));
    });
    let tx = sender.clone();
    dispatch.on_close_size_editor(move || {
        let _ = tx.send(Message::CloseSizeEditor);
    });
    let tx = sender.clone();
    dispatch.on_set_size_normalized(move |value| {
        let _ = tx.send(Message::SetSizeNormalized(value));
    });
    let tx = sender.clone();
    dispatch.on_toggle_theme(move || {
        let _ = tx.send(Message::ToggleTheme);
    });
    let tx = sender.clone();
    dispatch.on_toggle_finger_mode(move || {
        let _ = tx.send(Message::ToggleFingerMode);
    });
    let tx = sender.clone();
    dispatch.on_show_navigation(move || {
        let _ = tx.send(Message::ShowNavigation);
    });
    let tx = sender.clone();
    dispatch.on_toggle_color_picker(move || {
        let _ = tx.send(Message::ToggleColorPicker);
    });
    let tx = sender.clone();
    dispatch.on_set_picker_hue(move |hue| {
        let _ = tx.send(Message::SetPickerHue(hue));
    });
    let tx = sender.clone();
    dispatch.on_set_picker_sv(move |saturation, value| {
        let _ = tx.send(Message::SetPickerSv(saturation, value));
    });
    let tx = sender.clone();
    dispatch.on_add_color(move || {
        let _ = tx.send(Message::AddColor);
    });
    let tx = sender.clone();
    dispatch.on_create_view(move || {
        let _ = tx.send(Message::CreateView);
    });
    let tx = sender.clone();
    dispatch.on_open_view(move |x, y| {
        let _ = tx.send(Message::OpenView(Point { x, y }));
    });
    let tx = sender.clone();
    let finger = active_finger.clone();
    dispatch.on_pointer(move |phase, id, x, y| {
        let point = Point { x, y };
        if phase == PointerPhase::Down {
            if finger.get().is_some() {
                return;
            }
            finger.set(Some(id));
        } else if finger.get().is_none()
            || (phase != PointerPhase::Cancel && finger.get() != Some(id))
        {
            return;
        }
        let message = match phase {
            PointerPhase::Down => Message::PointerDown(point),
            PointerPhase::Move => Message::PointerMove(point),
            PointerPhase::Up => Message::PointerUp(point),
            PointerPhase::Cancel => Message::PointerCancel,
        };
        if matches!(phase, PointerPhase::Up | PointerPhase::Cancel) {
            finger.set(None);
        }
        let _ = tx.send(message);
    });
    let tx = sender.clone();
    let finger = active_finger.clone();
    dispatch.on_pinch_start(move |x, y| {
        finger.set(None);
        let _ = tx.send(Message::PinchStart(Point { x, y }));
    });
    let tx = sender.clone();
    dispatch.on_pinch_update(move |scale, x, y| {
        let _ = tx.send(Message::PinchUpdate {
            scale,
            center: Point { x, y },
        });
    });
    let tx = sender.clone();
    dispatch.on_pinch_end(move || {
        let _ = tx.send(Message::PinchEnd);
    });
    let tx = sender.clone();
    dispatch.on_wheel(move |delta, x, y| {
        let factor = (-delta / 300.0).exp().clamp(0.5, 2.0);
        let _ = tx.send(Message::Zoom {
            factor,
            anchor: Point { x, y },
        });
    });
    let tx = sender.clone();
    dispatch.on_undo(move || {
        let _ = tx.send(Message::Undo);
    });
    let tx = sender.clone();
    dispatch.on_redo(move || {
        let _ = tx.send(Message::Redo);
    });
    let tx = sender.clone();
    dispatch.on_credential_pointer(move |field, phase, id, x, y| {
        let point = Point { x, y };
        let event = match phase {
            PointerPhase::Down => InputEvent::Start(id, point),
            PointerPhase::Move => InputEvent::Move(id, point),
            PointerPhase::Up => InputEvent::End(id, point),
            PointerPhase::Cancel => InputEvent::Cancel,
        };
        let _ = tx.send(Message::CredentialInput(credential_from_ui(field), event));
    });
    let tx = sender.clone();
    dispatch.on_clear_credential(move |field| {
        let _ = tx.send(Message::CredentialInput(
            credential_from_ui(field),
            InputEvent::Clear,
        ));
    });
    let tx = sender.clone();
    dispatch.on_sign_in(move || {
        let _ = tx.send(Message::SignIn);
    });
    let tx = sender.clone();
    dispatch.on_sign_out(move || {
        let _ = tx.send(Message::SignOut);
    });
    let tx = sender.clone();
    dispatch.on_cancel_sign_out(move || {
        let _ = tx.send(Message::CancelSignOut);
    });
    dispatch.on_clear_and_sign_out(move || {
        let _ = sender.send(Message::ClearAndSignOut);
    });
}

fn credential_from_ui(field: CredentialField) -> Credential {
    match field {
        CredentialField::Username => Credential::Username,
        CredentialField::Password => Credential::Password,
    }
}
