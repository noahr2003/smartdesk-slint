use slint::ComponentHandle;

use crate::{
    App, AppState, AppTab, BoardTool, StrokeSize,
    message::{SizeChoice, Tab, Tool},
};

pub fn tab_from_ui(tab: AppTab) -> Tab {
    match tab {
        AppTab::Home => Tab::Home,
        AppTab::Board => Tab::Board,
    }
}

pub fn tab_to_ui(tab: Tab) -> AppTab {
    match tab {
        Tab::Home => AppTab::Home,
        Tab::Board => AppTab::Board,
    }
}

pub fn tool_from_ui(tool: BoardTool) -> Tool {
    match tool {
        BoardTool::Pen => Tool::Pen,
        BoardTool::Eraser => Tool::Eraser,
        BoardTool::Highlighter => Tool::Highlighter,
        BoardTool::Arrow => Tool::Arrow,
    }
}

pub fn tool_to_ui(tool: Tool) -> BoardTool {
    match tool {
        Tool::Navigate | Tool::Pen => BoardTool::Pen,
        Tool::Eraser => BoardTool::Eraser,
        Tool::Highlighter => BoardTool::Highlighter,
        Tool::Arrow => BoardTool::Arrow,
    }
}

pub fn size_from_ui(size: StrokeSize) -> SizeChoice {
    match size {
        StrokeSize::Small => SizeChoice::Small,
        StrokeSize::Medium => SizeChoice::Medium,
        StrokeSize::Large => SizeChoice::Large,
    }
}

pub fn size_to_ui(index: i32) -> StrokeSize {
    match index {
        0 => StrokeSize::Small,
        2 => StrokeSize::Large,
        _ => StrokeSize::Medium,
    }
}

pub fn ui_color(color: femtovg::Color) -> slint::Color {
    slint::Color::from_rgb_u8(
        (color.r * 255.0).round() as u8,
        (color.g * 255.0).round() as u8,
        (color.b * 255.0).round() as u8,
    )
}

pub fn update_status(app: &App) {
    use chrono::Local;
    let now = Local::now();
    let state = app.global::<AppState>();
    state.set_time_label(now.format("%-I:%M %p").to_string().into());
    state.set_date_label(now.format("%a, %b %-d").to_string().into());
    let capacity = [
        "/sys/class/power_supply/BAT0/capacity",
        "/sys/class/power_supply/BAT1/capacity",
    ]
    .iter()
    .find_map(|path| {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| text.trim().parse::<u8>().ok())
    });
    state.set_battery_label(
        capacity
            .map_or("--%".to_string(), |level| format!("{level}%"))
            .into(),
    );
    state.set_battery_level(capacity.unwrap_or(0) as f32 / 100.0);
}
