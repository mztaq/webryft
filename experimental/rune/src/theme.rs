//! Webryft's semantic design tokens. Views never select raw palette values.
use rune::{
    Color, TextStyle,
    color::hex,
    tok::{motion, type_},
};
use rune_kit::Kit;

pub const CONTROL: f32 = 30.0;
pub const RADIUS: f32 = 6.0;
pub const GAP: f32 = 8.0;
pub const MOTION: rune::Spring = motion::SNAPPY;
pub const BODY: TextStyle = type_::BODY;
pub const LABEL: TextStyle = type_::LABEL;
pub const TITLE: TextStyle = type_::TITLE;

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub canvas: Color,
    pub panel: Color,
    pub raised: Color,
    pub hover: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub selected: Color,
    pub danger: Color,
}

fn color(value: &str) -> Color {
    hex(value).expect("static palette token")
}

impl Theme {
    pub fn new(dark: bool) -> Self {
        let values = if dark {
            [
                "#14171c", "#1b1e25", "#232730", "#2d3340", "#333946", "#edf0f6", "#a6afbf",
                "#a6b8ff", "#303a59", "#ff9f9f",
            ]
        } else {
            [
                "#f7f8fb", "#eef0f5", "#ffffff", "#e1e6f0", "#c9ceda", "#202637", "#59647a",
                "#4356b8", "#dde4fc", "#ad2337",
            ]
        };
        let [
            canvas,
            panel,
            raised,
            hover,
            border,
            text,
            muted,
            accent,
            selected,
            danger,
        ] = values.map(color);
        Self {
            dark,
            canvas,
            panel,
            raised,
            hover,
            border,
            text,
            muted,
            accent,
            selected,
            danger,
        }
    }

    pub fn kit(self) -> Kit {
        let mut kit = Kit::neutral(self.dark);
        kit.c.page = self.canvas;
        kit.c.bg_base = self.canvas;
        kit.c.text_base = self.text;
        kit.c.text_muted = self.muted;
        kit.c.border_focus = self.accent;
        kit
    }
}
