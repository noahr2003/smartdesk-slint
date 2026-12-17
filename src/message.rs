use crate::handwriting::InputEvent;

pub enum Message {
    SelectTab(Tab),
    SelectTool(Tool),
    SelectColor(i32),
    SelectSize(SizeChoice),
    OpenSizeEditor(SizeChoice),
    CloseSizeEditor,
    SetSizeNormalized(f32),
    ToggleTheme,
    ToggleFingerMode,
    ShowNavigation,
    ToggleColorPicker,
    SetPickerHue(f32),
    SetPickerSv(f32, f32),
    AddColor,
    CreateView,
    OpenView(Point),
    Zoom { factor: f32, anchor: Point },
    PointerDown(Point),
    PointerMove(Point),
    PointerUp(Point),
    PointerCancel,
    PinchStart(Point),
    PinchUpdate { scale: f32, center: Point },
    PinchEnd,
    Undo,
    Redo,
    CredentialInput(Credential, InputEvent),
    CredentialRecognized(Credential, u64, Result<String, ()>),
    SignIn,
    SignOut,
    CancelSignOut,
    ClearAndSignOut,
}

#[derive(Clone, Copy)]
pub enum Credential {
    Username,
    Password,
}

impl Credential {
    pub const ALL: [Self; 2] = [Self::Username, Self::Password];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Navigate,
    Pen,
    Highlighter,
    Eraser,
    Arrow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Home,
    Board,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeChoice {
    Small,
    Medium,
    Large,
}

impl SizeChoice {
    pub fn index(self) -> i32 {
        match self {
            Self::Small => 0,
            Self::Medium => 1,
            Self::Large => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub fn distance(self, other: Self) -> f32 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}
