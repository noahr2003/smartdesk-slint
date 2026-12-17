use std::fmt::Write;
use std::time::{Duration, Instant};

use tiny_skia::{Color, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

use crate::message::Point;

const INK_WIDTH: f32 = 3.0;
const DEFAULT_PAUSE_MS: u64 = 1_200;

pub fn configured_pause() -> Duration {
    let millis = std::env::var("SMARTDESK_HANDWRITING_PAUSE_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|&value| value > 0)
        .unwrap_or(DEFAULT_PAUSE_MS);
    Duration::from_millis(millis)
}

pub enum InputEvent {
    Start(i32, Point),
    Move(i32, Point),
    End(i32, Point),
    Cancel,
    Clear,
}

#[derive(Default)]
pub struct HandwritingInput {
    strokes: Vec<Vec<Point>>,
    pointer: Option<i32>,
    last_release: Option<Instant>,
    revision: u64,
    in_flight: Option<u64>,
    pub text: String,
    pub status: InputStatus,
}

#[derive(Default, Clone, Copy)]
pub enum InputStatus {
    #[default]
    Ready,
    Recognizing,
    NoText,
    Unavailable,
}

impl HandwritingInput {
    pub fn update(&mut self, event: InputEvent, now: Instant) {
        match event {
            InputEvent::Start(id, point) if self.pointer.is_none() => {
                self.revision += 1;
                self.pointer = Some(id);
                self.last_release = None;
                self.text.clear();
                self.status = InputStatus::Ready;
                self.strokes.push(vec![point]);
            }
            InputEvent::Move(id, point) if self.pointer == Some(id) => self.push_point(point),
            InputEvent::End(id, point) if self.pointer == Some(id) => {
                self.push_point(point);
                self.pointer = None;
                self.last_release = Some(now);
            }
            InputEvent::Cancel if self.pointer.is_some() => {
                self.strokes.pop();
                self.pointer = None;
                self.last_release = (!self.strokes.is_empty()).then_some(now);
            }
            InputEvent::Clear => self.clear(),
            _ => {}
        }
    }

    fn push_point(&mut self, point: Point) {
        if let Some(stroke) = self.strokes.last_mut()
            && stroke.last() != Some(&point)
        {
            stroke.push(point);
        }
    }

    pub fn clear(&mut self) {
        self.revision += 1;
        self.pointer = None;
        self.last_release = None;
        self.strokes.clear();
        self.text.clear();
        self.status = InputStatus::Ready;
    }

    pub fn take_request(&mut self, now: Instant, pause: Duration) -> Option<RecognitionRequest> {
        let released = self.last_release?;
        if self.in_flight.is_some() || now.duration_since(released) < pause {
            return None;
        }
        self.last_release = None;
        self.in_flight = Some(self.revision);
        self.status = InputStatus::Recognizing;
        Some(RecognitionRequest {
            revision: self.revision,
            strokes: self.strokes.clone(),
        })
    }

    pub fn finish(&mut self, revision: u64, result: Result<String, ()>) {
        if self.in_flight != Some(revision) {
            return;
        }
        self.in_flight = None;
        if self.revision != revision {
            return;
        }
        self.status = match result {
            Ok(text) if !text.trim().is_empty() => {
                self.text = text.trim().to_owned();
                self.strokes.clear();
                InputStatus::Ready
            }
            Ok(_) => InputStatus::NoText,
            Err(()) => InputStatus::Unavailable,
        };
    }

    pub fn ink_path(&self) -> String {
        let mut commands = String::new();
        for stroke in &self.strokes {
            let start = stroke[0];
            let _ = write!(commands, "M{:.2} {:.2}", start.x, start.y);
            if stroke.len() == 1 {
                let _ = write!(commands, "l0.02 0");
            }
            for point in &stroke[1..] {
                let _ = write!(commands, "L{:.2} {:.2}", point.x, point.y);
            }
        }
        commands
    }
}

pub struct RecognitionRequest {
    pub revision: u64,
    strokes: Vec<Vec<Point>>,
}

impl RecognitionRequest {
    pub fn rasterize(&self) -> Option<Pixmap> {
        let mut points = self.strokes.iter().flatten();
        let first = *points.next()?;
        let (min, max) = points.fold((first, first), |(min, max), point| {
            (
                Point {
                    x: min.x.min(point.x),
                    y: min.y.min(point.y),
                },
                Point {
                    x: max.x.max(point.x),
                    y: max.y.max(point.y),
                },
            )
        });
        let width = max.x - min.x;
        let height = max.y - min.y;
        let scale = (96.0 / height.max(1.0))
            .clamp(0.75, 2.5)
            .min(1536.0 / width.max(1.0));
        let padding = 12.0;
        let mut image = Pixmap::new(
            (width * scale + padding * 2.0).ceil() as u32,
            (height * scale + padding * 2.0).ceil() as u32,
        )?;
        image.fill(Color::WHITE);

        let paint = Paint {
            shader: tiny_skia::Shader::SolidColor(Color::BLACK),
            ..Paint::default()
        };
        let stroke_style = Stroke {
            width: INK_WIDTH * scale,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        let to_pixel = |p: Point| {
            (
                (p.x - min.x) * scale + padding,
                (p.y - min.y) * scale + padding,
            )
        };
        let mut path = PathBuilder::new();
        for stroke in &self.strokes {
            let (x, y) = to_pixel(stroke[0]);
            path.move_to(x, y);
            if stroke.len() == 1 {
                path.line_to(x + 0.02, y);
            }
            for &point in &stroke[1..] {
                let (x, y) = to_pixel(point);
                path.line_to(x, y);
            }
        }
        image.stroke_path(
            &path.finish()?,
            &paint,
            &stroke_style,
            Transform::identity(),
            None,
        );
        Some(image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_release_and_ignores_results_after_clear() {
        let now = Instant::now();
        let pause = Duration::from_secs(1);
        let mut input = HandwritingInput::default();
        let point = Point { x: 12.0, y: 18.0 };

        input.update(InputEvent::Start(1, point), now);
        assert!(input.take_request(now + pause, pause).is_none());
        input.update(InputEvent::End(1, point), now + pause);
        assert!(input.take_request(now + pause, pause).is_none());
        let request = input.take_request(now + pause * 2, pause).unwrap();
        input.update(InputEvent::Clear, now + pause * 2);
        input.finish(request.revision, Ok("old".into()));
        assert!(input.text.is_empty());
        assert!(input.ink_path().is_empty());
    }
}
