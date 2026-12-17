use std::error::Error;
use std::sync::mpsc::{self, Sender};

use ocrs::{ImageSource, OcrEngine, OcrEngineParams};
use rten_imageproc::{Point, RotatedRect, Vec2};

use crate::handwriting::RecognitionRequest;

struct HandwritingOcr(OcrEngine);

impl HandwritingOcr {
    pub fn new() -> Result<Self, Box<dyn Error>> {
        let detection =
            rten::Model::load_static_slice(include_bytes!("../assets/models/text-detection.onnx"))?;
        let recognition = rten::Model::load_static_slice(include_bytes!(
            "../assets/models/text-recognition.onnx"
        ))?;
        let params = OcrEngineParams {
            detection_model: Some(detection),
            recognition_model: Some(recognition),
            allowed_chars: Some(
                "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!@$".to_string(),
            ),
            ..Default::default()
        };
        Ok(Self(OcrEngine::new(params)?))
    }

    pub fn recognize(&self, request: &RecognitionRequest) -> Result<String, Box<dyn Error>> {
        let Some(image) = request.rasterize() else {
            return Ok(String::new());
        };
        let _ = image.save_png("./PIXMAP.png");
        let source = ImageSource::from_bytes(image.data(), (image.width(), image.height()))?;
        let lines = self.0.recognize_text(
            &self.0.prepare_input(source)?,
            &[vec![RotatedRect::new(
                Point {
                    x: image.width() as f32 / 2.0,
                    y: image.height() as f32 / 2.0,
                },
                Vec2 { x: 0.0, y: 1.0 },
                image.width() as f32,
                image.height() as f32,
            )]],
        )?;
        Ok(dbg!(lines[0].as_ref().unwrap().to_string()))
    }
}

pub struct OcrWorker<Tag> {
    requests: Sender<(Tag, RecognitionRequest)>,
}

impl<Tag: Send + 'static> OcrWorker<Tag> {
    pub fn start(
        report: impl Fn(Tag, u64, Result<String, ()>) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (requests, incoming) = mpsc::channel::<(Tag, RecognitionRequest)>();
        std::thread::Builder::new()
            .name("handwriting-ocr".into())
            .spawn(move || {
                let mut engine = None;
                for (tag, request) in incoming {
                    let engine = engine.get_or_insert_with(HandwritingOcr::new);
                    let result = engine
                        .as_ref()
                        .map_err(|_| ())
                        .and_then(|ocr| ocr.recognize(&request).map_err(|_| ()));
                    report(tag, request.revision, result);
                }
            })?;
        Ok(Self { requests })
    }

    pub fn submit(&self, tag: Tag, request: RecognitionRequest) -> bool {
        self.requests.send((tag, request)).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use crate::{
        handwriting::{HandwritingInput, InputEvent},
        message::Point,
    };

    use super::*;

    #[test]
    fn bundled_models_recognize_drawn_text() {
        let now = Instant::now();
        let mut input = HandwritingInput::default();
        // Draw TEST from strokes, as the input component would.
        let strokes: &[&[(f32, f32)]] = &[
            &[(0., 0.), (28., 0.)],
            &[(14., 0.), (14., 42.)],
            &[(62., 0.), (40., 0.), (40., 42.), (62., 42.)],
            &[(40., 20.), (60., 20.)],
            &[
                (96., 2.),
                (89., 0.),
                (80., 2.),
                (76., 8.),
                (77., 15.),
                (84., 20.),
                (93., 24.),
                (97., 31.),
                (95., 38.),
                (88., 42.),
                (80., 42.),
                (75., 39.),
            ],
            &[(109., 0.), (137., 0.)],
            &[(123., 0.), (123., 42.)],
        ];
        for stroke in strokes {
            let &(x, y) = stroke.first().unwrap();
            input.update(InputEvent::Start(0, Point { x, y }), now);
            for &(x, y) in &stroke[1..] {
                input.update(InputEvent::Move(0, Point { x, y }), now);
            }
            let &(x, y) = stroke.last().unwrap();
            input.update(InputEvent::End(0, Point { x, y }), now);
        }
        let request = input.take_request(now, Duration::ZERO).unwrap();
        let ocr = HandwritingOcr::new().unwrap();
        let text = ocr.recognize(&request).unwrap();
        assert_eq!(text.trim(), "TEST");
        input.finish(request.revision, Ok(text));
        assert_eq!(input.text, "TEST");
        assert!(input.ink_path().is_empty());
    }
}
