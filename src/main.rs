mod canvas;
mod effect;
mod framebuffer;
mod handwriting;
mod message;
mod model;
mod ocr;
mod runtime;
mod util;

use std::{cell::RefCell, rc::Rc, sync::mpsc};

use message::Message;
use model::Model;
use slint::{ComponentHandle, Model as SlintModel};
use util::*;

use crate::runtime::bind_dispatch;

slint::include_modules!();

fn view(app: &App, model: &Model) {
    let state = app.global::<AppState>();
    state.set_tab(tab_to_ui(model.tab));
    state.set_tool(tool_to_ui(model.tool));
    state.set_color_index(model.color_index);
    state.set_size_index(size_to_ui(model.size_index));
    let sizes = model.active_sizes();
    state.set_size_small(sizes[0]);
    state.set_size_medium(sizes[1]);
    state.set_size_large(sizes[2]);
    state.set_size_editor_open(model.size_editor.is_some());
    if let Some(index) = model.size_editor {
        let (min, max) = model.size_limits();
        state.set_size_editor_fraction((sizes[index] - min) / (max - min));
        state.set_size_editor_label(format!("{:.2} mm", sizes[index]).into());
        state.set_size_min_label(format!("{min:.1} mm").into());
        state.set_size_max_label(format!("{max:.1} mm").into());
    }
    state.set_dark(model.dark);
    state.set_finger_mode(model.finger_mode);
    let (pointer, diameter) = model.eraser_preview().unwrap_or_default();
    state.set_eraser_preview(EraserPreview {
        x: pointer.x,
        y: pointer.y,
        diameter,
    });
    state.set_nav_visible(model.nav_visible);
    state.set_picker_open(model.picker_open);
    state.set_can_undo(model.board.can_undo());
    state.set_can_redo(model.board.can_redo());
    let colors = model
        .colors()
        .iter()
        .copied()
        .map(ui_color)
        .collect::<Vec<_>>();
    let existing_colors = state.get_colors();
    if existing_colors.row_count() != colors.len()
        || colors
            .iter()
            .enumerate()
            .any(|(index, color)| existing_colors.row_data(index) != Some(*color))
    {
        state.set_colors(slint::ModelRc::new(slint::VecModel::from(colors)));
    }
    state.set_selected_color(ui_color(
        model
            .colors()
            .get(model.color_index as usize)
            .copied()
            .unwrap_or(femtovg::Color::rgb(0, 0, 0)),
    ));
    state.set_hue_color(ui_color(model.hue_color()));
    state.set_picker_color(ui_color(model.picker_color()));
    state.set_picker_hue(model.picker_hue);
    state.set_picker_saturation(model.picker_saturation);
    state.set_picker_value(model.picker_value);
    let account = &model.account;
    let account_state = app.global::<AccountState>();
    account_state.set_signed_in(account.session_username.is_some());
    account_state.set_session_username(
        account
            .session_username
            .as_deref()
            .unwrap_or_default()
            .into(),
    );
    account_state.set_can_sign_in(account.can_sign_in());
    account_state.set_sign_out_warning(account.sign_out_warning);
    account_state.set_username(handwriting_view(&account.username, false));
    account_state.set_password(handwriting_view(&account.password, true));
    app.global::<MaterialPalette>()
        .set_dark_override(model.dark);
}

fn handwriting_view(input: &handwriting::HandwritingInput, masked: bool) -> HandwritingState {
    use handwriting::InputStatus;

    HandwritingState {
        ink: input.ink_path().into(),
        text: if masked {
            "•".repeat(input.text.chars().count()).into()
        } else {
            input.text.as_str().into()
        },
        status: match input.status {
            InputStatus::Ready => HandwritingStatus::Ready,
            InputStatus::Recognizing => HandwritingStatus::Recognizing,
            InputStatus::NoText => HandwritingStatus::NoText,
            InputStatus::Unavailable => HandwritingStatus::Unavailable,
        },
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if cfg!(not(target_os = "linux")) {
        slint::BackendSelector::new().require_opengl_es().select()?;
    }

    let app = App::new()?;
    let model = Model::default();
    let (sender, receiver) = mpsc::channel();
    let ocr_results = sender.clone();
    let ocr = ocr::OcrWorker::start(move |field, revision, result| {
        let _ = ocr_results.send(Message::CredentialRecognized(field, revision, result));
    })?;
    bind_dispatch(&app, sender);
    view(&app, &model);
    update_status(&app);

    let runtime = Rc::new(RefCell::new(runtime::Runtime {
        app: app.clone_strong(),
        app_canvas: None,
        model,
        receiver,
        ocr,
        handwriting_pause: handwriting::configured_pause(),
    }));

    // Timers
    let status_timer = slint::Timer::default();
    let status_weak = app.as_weak();
    status_timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(30),
        move || {
            if let Some(app) = status_weak.upgrade() {
                update_status(&app);
            }
        },
    );

    let runtime_timer = slint::Timer::default();
    let runtime_clone = runtime.clone();
    let mut tick = 0;
    runtime_timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(16),
        move || {
            runtime_clone.borrow_mut().tick(tick);
            tick += 1;
        },
    );

    app.window()
        .set_rendering_notifier(move |state, graphics_api| {
            if let slint::RenderingState::RenderingSetup = state {
                let slint::GraphicsAPI::NativeOpenGL { get_proc_address } = graphics_api else {
                    panic!("The board requires Slint's OpenGL renderer");
                };

                runtime.borrow_mut().pass_proc_address(get_proc_address);
            }
        })?;

    app.run()?;
    Ok(())
}
