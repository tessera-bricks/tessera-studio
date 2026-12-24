//! A window-less egui screen for tests: it draws frames, finds what is written on them and clicks it.
//! Only built for tests (`testkit` feature outside this crate).

use egui::{Event, Pos2, Rect};

pub struct Screen {
    ctx: egui::Context,
    size: egui::Vec2,
    time: f64,
    texts: Vec<(String, Rect)>,
}

impl Screen {
    pub fn new(width: f32, height: f32) -> Screen {
        Screen { ctx: egui::Context::default(), size: egui::vec2(width, height), time: 0.0, texts: Vec::new() }
    }

    pub fn ctx(&self) -> &egui::Context {
        &self.ctx
    }

    fn frame<R>(&mut self, events: Vec<Event>, draw: &mut dyn FnMut(&mut egui::Ui) -> R) -> R {
        self.whole_frame(events, &mut |ctx, input| {
            let mut result = None;
            let out = ctx.run_ui(input, |ui| result = Some(draw(ui)));
            (out, result.expect("the screen was drawn"))
        })
    }

    /// A frame of a screen that runs egui itself, from the context and the input.
    fn whole_frame<R>(&mut self, events: Vec<Event>, run: &mut dyn FnMut(&egui::Context, egui::RawInput) -> (egui::FullOutput, R)) -> R {
        // long enough between frames for menus and folding sections to finish opening
        self.time += 0.5;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), time: Some(self.time), events, ..Default::default() };
        let (out, result) = run(&self.ctx, input);
        self.texts.clear();
        for clipped in &out.shapes {
            collect(&clipped.shape, clipped.clip_rect, &mut self.texts);
        }
        out.drop_without_applying_deltas();
        result
    }

    /// [`Screen::show`] for a screen that runs egui itself.
    pub fn show_whole<R>(&mut self, mut run: impl FnMut(&egui::Context, egui::RawInput) -> (egui::FullOutput, R)) -> R {
        self.whole_frame(Vec::new(), &mut run);
        self.whole_frame(Vec::new(), &mut run);
        self.whole_frame(Vec::new(), &mut run)
    }

    /// [`Screen::click`] for a screen that runs egui itself.
    pub fn click_whole<R>(&mut self, text: &str, mut run: impl FnMut(&egui::Context, egui::RawInput) -> (egui::FullOutput, R)) -> R {
        let at = self.find(text).center();
        let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.whole_frame(vec![Event::PointerMoved(at)], &mut run);
        self.whole_frame(vec![button(true)], &mut run);
        self.whole_frame(vec![button(false)], &mut run)
    }

    /// Draws until fonts and sizes have settled; what the last frame returned.
    pub fn show<R>(&mut self, mut draw: impl FnMut(&mut egui::Ui) -> R) -> R {
        self.frame(Vec::new(), &mut draw);
        self.frame(Vec::new(), &mut draw);
        self.frame(Vec::new(), &mut draw)
    }

    /// Whether `text` is written on the last frame.
    pub fn sees(&self, text: &str) -> bool {
        self.texts.iter().any(|(t, _)| t == text)
    }

    /// Everything written on the last frame, for a failing test to show.
    pub fn written(&self) -> Vec<&str> {
        self.texts.iter().map(|(t, _)| t.as_str()).collect()
    }

    /// Where `text` is written (its first occurrence).
    pub fn find(&self, text: &str) -> Rect {
        self.texts.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text:?} is not on screen: {:?}", self.written())).1
    }

    /// Clicks at `at`. `draw` runs once per frame; the result is that of the frame that saw the button released.
    pub fn click_at<R>(&mut self, at: Pos2, mut draw: impl FnMut(&mut egui::Ui) -> R) -> R {
        let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![Event::PointerMoved(at)], &mut draw);
        self.frame(vec![button(true)], &mut draw);
        self.frame(vec![button(false)], &mut draw)
    }

    /// Clicks the switch of a row labelled `label`: it sits at the right edge of the screen's content.
    pub fn click_switch<R>(&mut self, label: &str, draw: impl FnMut(&mut egui::Ui) -> R) -> R {
        let at = egui::pos2(self.size.x - 24.0, self.find(label).center().y);
        self.click_at(at, draw)
    }

    /// Clicks on the last occurrence of `text`: menus and pop-ups are drawn after the panels.
    pub fn click_last<R>(&mut self, text: &str, draw: impl FnMut(&mut egui::Ui) -> R) -> R {
        let at = self.texts.iter().rev().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text:?} is not on screen: {:?}", self.written())).1.center();
        self.click_at(at, draw)
    }

    /// Clicks on the first occurrence of `text`.
    pub fn click<R>(&mut self, text: &str, draw: impl FnMut(&mut egui::Ui) -> R) -> R {
        let at = self.find(text).center();
        self.click_at(at, draw)
    }
}

fn collect(shape: &egui::Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
    match shape {
        egui::Shape::Text(t) => {
            let rect = t.galley.rect.translate(t.pos.to_vec2());
            if clip.intersects(rect) {
                out.push((t.galley.text().to_string(), rect));
            }
        }
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, clip, out)),
        _ => {}
    }
}
