use super::*;
use egui::{Context, Event, FullOutput, Modifiers, Pos2, Rect};
pub(super) struct Window {
    pub(super) ctx: Context,
    screen: Rect,
    pub(super) draft: Draft,
}
impl Window {
    pub(super) fn new(dark: bool, width: f32, height: f32) -> Self {
        Self::open(dark, width, height, Element::InlineMath, None)
    }
    pub(super) fn open(
        dark: bool,
        width: f32,
        height: f32,
        kind: Element,
        template: Option<Insertion>,
    ) -> Self {
        let ctx = Context::default();
        crate::chrome::install(&ctx, dark);
        crate::editor::install_fonts(&ctx);
        let Editor::Graphic(draft) =
            Editor::open(kind, template, &Default::default(), &[], 0, None).unwrap()
        else {
            panic!()
        };
        let mut window = Self {
            ctx,
            screen: Rect::from_min_size(Pos2::ZERO, vec2(width, height)),
            draft,
        };
        window.frame(vec![]);
        window.frame(vec![]);
        window
    }
    pub(super) fn frame(&mut self, events: Vec<Event>) -> (FullOutput, Option<bool>) {
        let mut done = None;
        let out = crate::desktop::test_frame(
            &self.ctx,
            egui::RawInput {
                screen_rect: Some(self.screen),
                events,
                ..Default::default()
            },
            |root| {
                done = self.draft.show(root.ctx(), &Settings::default());
            },
        );
        (out, done)
    }
    pub(super) fn click(&mut self, label: &str) -> Option<bool> {
        self.click_n(label, 0)
    }
    pub(super) fn click_n(&mut self, label: &str, n: usize) -> Option<bool> {
        let out = self.frame(vec![]).0;
        let pos = out
            .shapes
            .iter()
            .filter_map(|item| {
                let egui::Shape::Text(text) = &item.shape else {
                    return None;
                };
                let rect = text.galley.rect.translate(text.pos.to_vec2());
                (text.galley.text() == label
                    && self.screen.contains_rect(rect)
                    && item.clip_rect.contains_rect(rect))
                .then(|| rect.center())
            })
            .nth(n)
            .unwrap_or_else(|| panic!("missing {label}, body {:?}", self.draft.body));
        self.click_at(pos)
    }
    pub(super) fn click_at(&mut self, pos: Pos2) -> Option<bool> {
        let button = |pressed| Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Default::default(),
        };
        self.frame(vec![Event::PointerMoved(pos), button(true)]);
        self.frame(vec![button(false)]).1
    }
    pub(super) fn key(&mut self, key: Key, modifiers: Modifiers) -> Option<bool> {
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }])
        .1
    }
    pub(super) fn tab(&mut self) {
        self.key(Key::Tab, Modifiers::NONE);
    }
    pub(super) fn type_in(&mut self, value: &str) {
        self.frame(vec![Event::Text(value.into())]);
    }
}

pub(super) fn form_frame(
    ctx: &Context,
    events: Vec<Event>,
    mut show: impl FnMut(&Context) -> Option<bool>,
) -> FullOutput {
    crate::desktop::test_frame(
        ctx,
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(910., 600.))),
            events,
            ..Default::default()
        },
        |root| assert_eq!(show(root.ctx()), None),
    )
}

pub(super) fn position(frame: &FullOutput, label: &str) -> Option<Pos2> {
    frame.shapes.iter().find_map(|shape| {
        let egui::Shape::Text(text) = &shape.shape else {
            return None;
        };
        let rect = text.galley.rect.translate(text.pos.to_vec2());
        (text.galley.text() == label && shape.clip_rect.contains_rect(rect)).then(|| rect.center())
    })
}

pub(super) fn enter() -> Event {
    Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}
