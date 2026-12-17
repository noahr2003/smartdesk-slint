use std::time::Instant;

use femtovg::Color;

use crate::{effect::Effect, handwriting::HandwritingInput, message::*};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub offset: Point,
    pub scale: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            offset: Point::default(),
            scale: 1.0,
        }
    }
}

impl Camera {
    pub fn world(self, screen: Point) -> Point {
        Point {
            x: (screen.x - self.offset.x) / self.scale,
            y: (screen.y - self.offset.y) / self.scale,
        }
    }

    fn zoom_at(&mut self, factor: f32, anchor: Point) {
        let world = self.world(anchor);
        self.scale = (self.scale * factor).clamp(0.2, 6.0);
        self.offset = Point {
            x: anchor.x - world.x * self.scale,
            y: anchor.y - world.y * self.scale,
        };
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Stroke {
        points: Vec<Point>,
        color: Color,
        width: f32,
        highlighter: bool,
    },
    Arrow {
        start: Point,
        end: Point,
        color: Color,
        width: f32,
    },
}

#[derive(Clone, Debug)]
pub struct SavedView {
    pub camera: Camera,
    pub viewport: Point,
    pub position: Point,
    pub size: Point,
    pub dark: bool,
    /// The preview is frozen when the view is created.
    pub snapshot: Vec<Mark>,
}

#[derive(Clone, Copy, Debug)]
enum Gesture {
    Pan { last: Point },
    Draw,
    DragView { index: usize, last: Point },
    Erase { changed: bool, pointer: Point },
}

pub struct Board {
    pub camera: Camera,
    pub marks: Vec<Mark>,
    pub draft: Option<Mark>,
    pub views: Vec<SavedView>,
    pub viewport: Point,
    gesture: Option<Gesture>,
    history: Vec<Vec<Mark>>,
    cursor: usize,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            camera: Camera::default(),
            marks: Vec::new(),
            draft: None,
            views: Vec::new(),
            viewport: Point { x: 800.0, y: 500.0 },
            gesture: None,
            history: vec![Vec::new()],
            cursor: 0,
        }
    }
}

impl Board {
    fn is_empty(&self) -> bool {
        self.marks.is_empty() && self.views.is_empty() && self.draft.is_none()
    }

    pub fn can_undo(&self) -> bool {
        self.cursor > 0
    }
    pub fn can_redo(&self) -> bool {
        self.cursor + 1 < self.history.len()
    }

    fn commit(&mut self) {
        self.history.truncate(self.cursor + 1);
        self.history.push(self.marks.clone());
        self.cursor += 1;
    }

    fn undo(&mut self) {
        if self.can_undo() {
            self.cursor -= 1;
            self.marks = self.history[self.cursor].clone();
        }
    }

    fn redo(&mut self) {
        if self.can_redo() {
            self.cursor += 1;
            self.marks = self.history[self.cursor].clone();
        }
    }

    fn hit_view(&self, point: Point) -> Option<usize> {
        self.views.iter().rposition(|view| {
            point.x >= view.position.x
                && point.x <= view.position.x + view.size.x
                && point.y >= view.position.y
                && point.y <= view.position.y + view.size.y
        })
    }

    fn create_view(&mut self, dark: bool) {
        let position = self.camera.world(Point { x: 28.0, y: 28.0 });
        let width = 220.0 / self.camera.scale;
        let size = Point {
            x: width,
            y: (width - 16.0) * self.viewport.y / self.viewport.x + 31.0,
        };
        self.views.push(SavedView {
            camera: self.camera,
            viewport: self.viewport,
            position,
            size,
            dark,
            snapshot: self.marks.clone(),
        });
    }

    fn pointer_down(&mut self, screen: Point, tool: Tool, color: Color, width: f32) {
        let world = self.camera.world(screen);
        if let Some(index) = self.hit_view(world) {
            self.gesture = Some(Gesture::DragView { index, last: world });
            return;
        }
        self.gesture = Some(match tool {
            Tool::Navigate => Gesture::Pan { last: screen },
            Tool::Pen | Tool::Highlighter => {
                self.draft = Some(Mark::Stroke {
                    points: vec![world],
                    color,
                    width,
                    highlighter: tool == Tool::Highlighter,
                });
                Gesture::Draw
            }
            Tool::Arrow => {
                self.draft = Some(Mark::Arrow {
                    start: world,
                    end: world,
                    color,
                    width,
                });
                Gesture::Draw
            }
            Tool::Eraser => {
                let changed = self.erase_at(world, width);
                Gesture::Erase {
                    changed,
                    pointer: screen,
                }
            }
        });
    }

    fn pointer_move(&mut self, screen: Point, width: f32) {
        let world = self.camera.world(screen);
        match self.gesture {
            Some(Gesture::Pan { last }) => {
                self.camera.offset.x += screen.x - last.x;
                self.camera.offset.y += screen.y - last.y;
                self.gesture = Some(Gesture::Pan { last: screen });
            }
            Some(Gesture::DragView { index, last }) => {
                if let Some(view) = self.views.get_mut(index) {
                    view.position.x += world.x - last.x;
                    view.position.y += world.y - last.y;
                }
                self.gesture = Some(Gesture::DragView { index, last: world });
            }
            Some(Gesture::Draw) => match self.draft.as_mut() {
                Some(Mark::Stroke { points, .. }) => {
                    if points
                        .last()
                        .is_none_or(|point| point.distance(world) > 0.5 / self.camera.scale)
                    {
                        points.push(world);
                    }
                }
                Some(Mark::Arrow { end, .. }) => *end = world,
                None => {}
            },
            Some(Gesture::Erase { changed, .. }) => {
                self.gesture = Some(Gesture::Erase {
                    changed: self.erase_at(world, width) || changed,
                    pointer: screen,
                });
            }
            None => {}
        }
    }

    fn pointer_up(&mut self, screen: Point, width: f32) {
        self.pointer_move(screen, width);
        match self.gesture.take() {
            Some(Gesture::Draw) => {
                if let Some(mark) = self.draft.take()
                    && !matches!(&mark, Mark::Arrow { start, end, .. } if start.distance(*end) < 4.0)
                {
                    self.marks.push(mark);
                    self.commit();
                }
            }
            Some(Gesture::Erase { changed: true, .. }) => self.commit(),
            _ => {}
        }
    }

    fn erase_at(&mut self, world: Point, diameter: f32) -> bool {
        let radius = diameter / 2.0;
        let before = self.marks.len();
        self.marks.retain(|mark| !mark_hit(mark, world, radius));
        self.marks.len() != before
    }
}

fn segment_distance(point: Point, start: Point, end: Point) -> f32 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let denominator = dx * dx + dy * dy;
    if denominator == 0.0 {
        return point.distance(start);
    }
    let t = (((point.x - start.x) * dx + (point.y - start.y) * dy) / denominator).clamp(0.0, 1.0);
    point.distance(Point {
        x: start.x + t * dx,
        y: start.y + t * dy,
    })
}

fn mark_hit(mark: &Mark, point: Point, radius: f32) -> bool {
    match mark {
        Mark::Stroke { points, width, .. } => {
            points
                .iter()
                .any(|p| point.distance(*p) <= radius + width / 2.0)
                || points
                    .windows(2)
                    .any(|pair| segment_distance(point, pair[0], pair[1]) <= radius + width / 2.0)
        }
        Mark::Arrow {
            start, end, width, ..
        } => segment_distance(point, *start, *end) <= radius + width / 2.0,
    }
}

pub struct Model {
    pub board: Board,
    pub account: Account,
    pub tab: Tab,
    pub tool: Tool,
    pub dark: bool,
    pub color_index: i32,
    pub size_index: i32,
    pub finger_mode: bool,
    pub nav_visible: bool,
    pub picker_open: bool,
    pub picker_hue: f32,
    pub picker_saturation: f32,
    pub picker_value: f32,
    pub ink_colors: Vec<Color>,
    pub highlight_colors: Vec<Color>,
    pub ink_sizes: [f32; 3],
    pub highlight_sizes: [f32; 3],
    pub eraser_sizes: [f32; 3],
    pub size_editor: Option<usize>,
    ink_color_index: i32,
    highlight_color_index: i32,
    ink_size_index: i32,
    highlight_size_index: i32,
    eraser_size_index: i32,
    pinch: Option<(Camera, Point)>,
}

#[derive(Default)]
pub struct Account {
    pub username: HandwritingInput,
    pub password: HandwritingInput,
    pub session_username: Option<String>,
    pub sign_out_warning: bool,
}

impl Account {
    pub fn input_mut(&mut self, credential: Credential) -> &mut HandwritingInput {
        match credential {
            Credential::Username => &mut self.username,
            Credential::Password => &mut self.password,
        }
    }

    pub fn can_sign_in(&self) -> bool {
        self.session_username.is_none()
            && !self.username.text.is_empty()
            && !self.password.text.is_empty()
    }

    fn clear_inputs(&mut self) {
        self.username.clear();
        self.password.clear();
    }
}

impl Default for Model {
    fn default() -> Self {
        Self {
            board: Board::default(),
            account: Account::default(),
            tab: Tab::Home,
            tool: Tool::Pen,
            dark: false,
            color_index: 1,
            size_index: 1,
            finger_mode: false,
            nav_visible: true,
            picker_open: false,
            picker_hue: 0.0,
            picker_saturation: 1.0,
            picker_value: 1.0,
            ink_colors: vec![
                Color::rgb(255, 255, 255),
                Color::rgb(0, 0, 0),
                Color::rgb(255, 59, 48),
                Color::rgb(10, 132, 255),
            ],
            highlight_colors: vec![
                Color::rgb(255, 255, 255),
                Color::rgb(255, 214, 10),
                Color::rgb(255, 69, 58),
                Color::rgb(17, 17, 17),
            ],
            ink_sizes: [0.3, 0.9, 1.5],
            highlight_sizes: [2.3, 4.6, 6.95],
            eraser_sizes: [14.0, 24.0, 34.0],
            size_editor: None,
            ink_color_index: 1,
            highlight_color_index: 1,
            ink_size_index: 1,
            highlight_size_index: 1,
            eraser_size_index: 1,
            pinch: None,
        }
    }
}

impl Model {
    fn sign_out(&mut self) {
        self.account.session_username = None;
        self.account.sign_out_warning = false;
        self.account.clear_inputs();
        self.board = Board {
            viewport: self.board.viewport,
            ..Board::default()
        };
        self.pinch = None;
    }

    fn color(&self) -> Color {
        self.colors()
            .get(self.color_index as usize)
            .copied()
            .unwrap_or(Color::rgb(0, 0, 0))
    }

    pub fn colors(&self) -> &[Color] {
        if self.tool == Tool::Highlighter {
            &self.highlight_colors
        } else {
            &self.ink_colors
        }
    }

    fn hsv_color(h: f32, saturation: f32, value: f32) -> Color {
        let hue = h.rem_euclid(1.0) * 6.0;
        let chroma = value * saturation;
        let x = chroma * (1.0 - ((hue % 2.0) - 1.0).abs());
        let (r, g, b) = match hue as i32 {
            0 => (chroma, x, 0.0),
            1 => (x, chroma, 0.0),
            2 => (0.0, chroma, x),
            3 => (0.0, x, chroma),
            4 => (x, 0.0, chroma),
            _ => (chroma, 0.0, x),
        };
        let m = value - chroma;
        Color::rgb(
            ((r + m) * 255.0).round() as u8,
            ((g + m) * 255.0).round() as u8,
            ((b + m) * 255.0).round() as u8,
        )
    }

    pub fn picker_color(&self) -> Color {
        Self::hsv_color(self.picker_hue, self.picker_saturation, self.picker_value)
    }

    pub fn hue_color(&self) -> Color {
        Self::hsv_color(self.picker_hue, 1.0, 1.0)
    }

    pub fn active_sizes(&self) -> &[f32; 3] {
        match self.tool {
            Tool::Highlighter => &self.highlight_sizes,
            Tool::Eraser => &self.eraser_sizes,
            _ => &self.ink_sizes,
        }
    }

    pub fn size_limits(&self) -> (f32, f32) {
        match self.tool {
            Tool::Highlighter => (1.0, 8.0),
            Tool::Eraser => (4.0, 48.0),
            _ => (0.1, 2.0),
        }
    }

    fn width(&self) -> f32 {
        let index = self.size_index.clamp(0, 2) as usize;
        match self.tool {
            Tool::Highlighter => self.highlight_sizes[index] * 5.0,
            Tool::Eraser => self.eraser_sizes[index] * 4.0,
            _ => self.ink_sizes[index] * 5.0,
        }
    }

    pub fn eraser_preview(&self) -> Option<(Point, f32)> {
        match self.board.gesture {
            Some(Gesture::Erase { pointer, .. }) if self.tab == Tab::Board => {
                Some((pointer, self.width() * self.board.camera.scale))
            }
            _ => None,
        }
    }

    pub fn update(&mut self, message: Message) -> Effect<Message> {
        match message {
            Message::SelectTab(tab) => {
                if self.tab == Tab::Home && tab != Tab::Home {
                    self.account.clear_inputs();
                    self.account.sign_out_warning = false;
                }
                self.tab = tab;
                self.nav_visible = self.tab != Tab::Board;
                self.picker_open = false;
                self.size_editor = None;
                self.board.gesture = None;
                self.board.draft = None;
                self.pinch = None;
            }
            Message::SelectTool(tool) => {
                self.board.gesture = None;
                self.board.draft = None;
                match self.tool {
                    Tool::Highlighter => {
                        self.highlight_color_index = self.color_index;
                        self.highlight_size_index = self.size_index;
                    }
                    Tool::Eraser => self.eraser_size_index = self.size_index,
                    _ => {
                        self.ink_color_index = self.color_index;
                        self.ink_size_index = self.size_index;
                    }
                }
                self.tool = tool;
                self.color_index = if self.tool == Tool::Highlighter {
                    self.highlight_color_index
                } else {
                    self.ink_color_index
                };
                self.size_index = match self.tool {
                    Tool::Highlighter => self.highlight_size_index,
                    Tool::Eraser => self.eraser_size_index,
                    _ => self.ink_size_index,
                };
                self.picker_open = false;
                self.size_editor = None;
            }
            Message::SelectColor(value) => {
                self.color_index = value.clamp(0, self.colors().len() as i32 - 1)
            }
            Message::SelectSize(value) => self.size_index = value.index(),
            Message::OpenSizeEditor(index) => {
                self.size_index = index.index();
                self.size_editor = Some(self.size_index as usize);
                self.picker_open = false;
            }
            Message::CloseSizeEditor => self.size_editor = None,
            Message::SetSizeNormalized(value) => {
                if let Some(index) = self.size_editor {
                    let (min, max) = self.size_limits();
                    let mm = ((min + value.clamp(0.0, 1.0) * (max - min)) * 20.0).round() / 20.0;
                    match self.tool {
                        Tool::Highlighter => self.highlight_sizes[index] = mm,
                        Tool::Eraser => self.eraser_sizes[index] = mm,
                        _ => self.ink_sizes[index] = mm,
                    }
                }
            }
            Message::ToggleTheme => self.dark = !self.dark,
            Message::ToggleFingerMode => {
                self.finger_mode = !self.finger_mode;
                self.board.gesture = None;
                self.board.draft = None;
            }
            Message::ShowNavigation => self.nav_visible = true,
            Message::ToggleColorPicker => {
                self.picker_open = !self.picker_open;
                self.size_editor = None;
            }
            Message::SetPickerHue(value) => self.picker_hue = value.clamp(0.0, 1.0),
            Message::SetPickerSv(saturation, value) => {
                self.picker_saturation = saturation.clamp(0.0, 1.0);
                self.picker_value = value.clamp(0.0, 1.0);
            }
            Message::AddColor => {
                let color = self.picker_color();
                let colors = if self.tool == Tool::Highlighter {
                    &mut self.highlight_colors
                } else {
                    &mut self.ink_colors
                };
                if let Some(index) = colors.iter().position(|item| *item == color) {
                    self.color_index = index as i32;
                } else {
                    colors.push(color);
                    self.color_index = colors.len() as i32 - 1;
                }
                if self.tool == Tool::Highlighter {
                    self.highlight_color_index = self.color_index;
                } else {
                    self.ink_color_index = self.color_index;
                }
                self.picker_open = false;
            }
            Message::CreateView => self.board.create_view(self.dark),
            Message::OpenView(screen) => {
                let world = self.board.camera.world(screen);
                if let Some(index) = self.board.hit_view(world) {
                    self.board.camera = self.board.views[index].camera;
                }
            }
            Message::Zoom { factor, anchor } => self.board.camera.zoom_at(factor, anchor),
            Message::PointerDown(point) => {
                if self.pinch.is_none() {
                    let tool = if self.finger_mode {
                        Tool::Navigate
                    } else {
                        self.tool
                    };
                    self.board
                        .pointer_down(point, tool, self.color(), self.width());
                }
            }
            Message::PointerMove(point) => {
                if self.pinch.is_none() {
                    self.board.pointer_move(point, self.width());
                }
            }
            Message::PointerUp(point) => {
                if self.pinch.is_none() {
                    self.board.pointer_up(point, self.width());
                }
            }
            Message::PointerCancel => {
                self.board.gesture = None;
                self.board.draft = None;
            }
            Message::PinchStart(center) => {
                self.board.gesture = None;
                self.board.draft = None;
                self.pinch = Some((self.board.camera, self.board.camera.world(center)));
            }
            Message::PinchUpdate { scale, center } => {
                if let Some((start, world)) = self.pinch {
                    let zoom = (start.scale * scale).clamp(0.2, 6.0);
                    self.board.camera = Camera {
                        scale: zoom,
                        offset: Point {
                            x: center.x - world.x * zoom,
                            y: center.y - world.y * zoom,
                        },
                    };
                }
            }
            Message::PinchEnd => self.pinch = None,
            Message::Undo => self.board.undo(),
            Message::Redo => self.board.redo(),
            Message::CredentialInput(credential, event) => {
                if self.tab == Tab::Home && self.account.session_username.is_none() {
                    self.account
                        .input_mut(credential)
                        .update(event, Instant::now());
                }
            }
            Message::CredentialRecognized(credential, revision, result) => {
                self.account.input_mut(credential).finish(revision, result);
            }
            Message::SignIn => {
                if self.tab == Tab::Home && self.account.can_sign_in() {
                    // Temporary local session until server authentication is wired up.
                    self.account.session_username =
                        Some(std::mem::take(&mut self.account.username.text));
                    self.account.clear_inputs();
                }
            }
            Message::SignOut => {
                if self.account.session_username.is_some() {
                    if self.board.is_empty() {
                        self.sign_out();
                    } else {
                        self.account.sign_out_warning = true;
                    }
                }
            }
            Message::CancelSignOut => self.account.sign_out_warning = false,
            Message::ClearAndSignOut => {
                if self.account.sign_out_warning {
                    self.sign_out();
                }
            }
        }

        Effect::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_out_requires_confirmation_and_leaves_a_blank_guest_board() {
        let mut model = Model::default();
        assert_eq!(model.tab, Tab::Home);
        model.account.username.text = "desk-user".into();
        model.account.password.text = "fixture-password".into();
        model.update(Message::SignIn);
        assert_eq!(model.account.session_username.as_deref(), Some("desk-user"));
        assert!(model.account.password.text.is_empty());

        model.update(Message::SelectTab(Tab::Board));
        model.update(Message::CreateView);
        model.update(Message::SelectTab(Tab::Home));
        model.update(Message::SignOut);
        assert!(model.account.sign_out_warning);
        assert!(!model.board.is_empty());

        model.update(Message::CancelSignOut);
        assert!(!model.account.sign_out_warning);
        assert!(model.account.session_username.is_some());
        model.update(Message::SignOut);
        model.update(Message::ClearAndSignOut);
        assert!(!model.account.sign_out_warning);
        assert!(model.account.session_username.is_none());
        model.update(Message::SelectTab(Tab::Board));
        assert_eq!(model.tab, Tab::Board);
        assert!(model.board.is_empty());
        assert!(!model.board.can_undo());
        assert!(!model.board.can_redo());
    }

    #[test]
    fn camera_zoom_keeps_anchor_and_world_is_unbounded() {
        let mut camera = Camera {
            offset: Point {
                x: -1000.0,
                y: 2000.0,
            },
            ..Camera::default()
        };
        let anchor = Point { x: 270.0, y: 140.0 };
        let before = camera.world(anchor);
        camera.zoom_at(2.0, anchor);
        assert_eq!(before, camera.world(anchor));
    }

    #[test]
    fn eraser_preview_tracks_the_pointer_and_uses_the_zoomed_diameter() {
        let mut model = Model::default();
        model.update(Message::SelectTab(Tab::Board));
        model.update(Message::SelectTool(Tool::Eraser));
        let start = Point { x: 210.0, y: 170.0 };
        let end = Point { x: 250.0, y: 180.0 };
        model.update(Message::Zoom {
            factor: 2.0,
            anchor: start,
        });
        let diameter = model.active_sizes()[1] * 4.0 * 2.0;

        assert_eq!(model.eraser_preview(), None);
        model.update(Message::PointerDown(start));
        assert_eq!(model.eraser_preview(), Some((start, diameter)));
        model.update(Message::PointerMove(end));
        assert_eq!(model.eraser_preview(), Some((end, diameter)));
        model.update(Message::PointerUp(end));
        assert_eq!(model.eraser_preview(), None);

        model.update(Message::PointerDown(start));
        model.update(Message::PinchStart(end));
        assert_eq!(model.eraser_preview(), None);
    }

    #[test]
    fn saved_view_keeps_camera_and_preview_after_edit_and_move() {
        let mut model = Model::default();
        model.board.viewport = Point { x: 640.0, y: 400.0 };
        model.update(Message::Zoom {
            factor: 1.5,
            anchor: Point { x: 300.0, y: 200.0 },
        });
        model.update(Message::CreateView);
        let saved = model.board.views[0].camera;
        model.board.marks.push(Mark::Stroke {
            points: vec![Point::default()],
            color: Color::rgb(0, 0, 0),
            width: 2.0,
            highlighter: false,
        });
        let original_position = model.board.views[0].position;
        model.update(Message::PointerDown(Point { x: 40.0, y: 40.0 }));
        model.update(Message::PointerMove(Point { x: 140.0, y: 40.0 }));
        model.update(Message::PointerUp(Point { x: 140.0, y: 40.0 }));
        assert_eq!(
            model.board.views[0].position.x,
            original_position.x + 100.0 / saved.scale
        );
        assert!(model.board.views[0].snapshot.is_empty());
        model.board.camera.offset.x += 500.0;
        let screen = Point {
            x: (model.board.views[0].position.x * model.board.camera.scale)
                + model.board.camera.offset.x
                + 1.0,
            y: (model.board.views[0].position.y * model.board.camera.scale)
                + model.board.camera.offset.y
                + 1.0,
        };
        model.update(Message::OpenView(screen));
        assert_eq!(model.board.camera, saved);
    }

    #[test]
    fn drawing_eraser_and_undo_work_in_world_coordinates() {
        let mut model = Model::default();
        model.update(Message::PointerDown(Point { x: 10.0, y: 10.0 }));
        model.update(Message::PointerMove(Point { x: 100.0, y: 10.0 }));
        model.update(Message::PointerUp(Point { x: 100.0, y: 10.0 }));
        assert_eq!(model.board.marks.len(), 1);
        model.update(Message::SelectTool(Tool::Eraser));
        model.update(Message::PointerDown(Point { x: 50.0, y: 10.0 }));
        model.update(Message::PointerUp(Point { x: 50.0, y: 10.0 }));
        assert!(model.board.marks.is_empty());
        model.update(Message::Undo);
        assert_eq!(model.board.marks.len(), 1);
    }

    #[test]
    fn pinch_zooms_about_fingers_and_discards_the_active_stroke() {
        let mut model = Model::default();
        model.update(Message::SelectTab(Tab::Board));
        model.update(Message::PointerDown(Point { x: 40.0, y: 40.0 }));
        model.update(Message::PointerMove(Point { x: 60.0, y: 40.0 }));
        assert!(model.board.draft.is_some());
        model.update(Message::PinchStart(Point { x: 100.0, y: 100.0 }));
        model.update(Message::PinchUpdate {
            scale: 2.0,
            center: Point { x: 120.0, y: 110.0 },
        });
        assert_eq!(model.board.camera.scale, 2.0);
        assert_eq!(
            model.board.camera.world(Point { x: 120.0, y: 110.0 }),
            Point { x: 100.0, y: 100.0 }
        );
        assert!(model.board.draft.is_none());
        model.update(Message::PinchEnd);
        assert!(model.board.marks.is_empty());
    }

    #[test]
    fn custom_color_is_added_to_the_active_palette() {
        let mut model = Model::default();
        model.update(Message::SelectTool(Tool::Highlighter));
        model.update(Message::SetPickerHue(0.5));
        model.update(Message::SetPickerSv(1.0, 1.0));
        model.update(Message::AddColor);
        assert_eq!(
            model.highlight_colors.last(),
            Some(&Color::rgb(0, 255, 255))
        );
        assert_eq!(model.highlight_colors.len(), 5);
        assert_eq!(model.ink_colors.len(), 4);
        assert_eq!(model.color_index, 4);
    }

    #[test]
    fn navigation_and_tool_presets_follow_the_old_toolbar() {
        let mut model = Model::default();
        assert_eq!(model.tab, Tab::Home);
        model.update(Message::SelectTab(Tab::Board));
        assert!(!model.nav_visible);
        model.update(Message::ShowNavigation);
        assert!(model.nav_visible);

        model.update(Message::SelectSize(SizeChoice::Large));
        assert_eq!(model.width(), 7.5);
        model.update(Message::SelectTool(Tool::Highlighter));
        assert_eq!(model.width(), 23.0);
        model.update(Message::SelectSize(SizeChoice::Small));
        model.update(Message::SelectTool(Tool::Pen));
        assert_eq!(model.size_index, 2);
        assert_eq!(model.width(), 7.5);
        model.update(Message::SelectTool(Tool::Eraser));
        assert_eq!(model.width(), 96.0);
    }
}
