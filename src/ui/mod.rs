//! Everything that is drawn. Each function returns a bitmap plus the places that can be clicked.

pub mod cards;
pub mod icons;
pub mod panels;
#[cfg(test)]
mod render_test;
pub mod popups;
pub mod year;

use crate::gfx::{Bitmap, Canvas};
use crate::model::Settings;
use crate::motion::Motion;
use crate::theme::{accent, theme, Color, Theme};

/// Room around every window for its shadow, in logical pixels.
pub const PAD: f32 = 30.0;

/// What a click does.
#[derive(Clone, PartialEq)]
pub enum Act {
    Close,
    Move,
    Set(Setting),
    Slide(Slider),
    ToggleStartup,
    AskClearProgress,
    ClearDeleted,
    Tab(usize),
    Complete(String),
    AskDelete(String),
    Restore(String),
    Confirm,
    Page(i32),
}

#[derive(Clone, PartialEq)]
pub enum Setting {
    Theme(&'static str),
    Accent(&'static str),
    Weight(&'static str),
    Cheers(&'static str),
    Capitalize,
    Above,
    Extras,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Slider {
    Size,
    Opacity,
    Width,
    Year,
}

impl Slider {
    pub fn range(self) -> (i32, i32) {
        match self {
            Slider::Size => (12, 24),
            Slider::Opacity => (50, 100),
            Slider::Width => (220, 520),
            Slider::Year => (3, 24),
        }
    }
}

/// A clickable rectangle in logical pixels, relative to the content (inside the shadow margin).
#[derive(Clone)]
pub struct Hit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub act: Act,
}

impl Hit {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

pub struct Ctx<'a> {
    pub s: &'a Settings,
    pub t: Theme,
    pub acc: Color,
    pub scale: f32,
    motion: Option<&'a Motion>,
}

impl<'a> Ctx<'a> {
    pub fn new(s: &'a Settings, scale: f32) -> Self {
        Ctx { s, t: theme(s), acc: accent(s), scale, motion: None }
    }

    /// Lets drawings animate. Without it (in tests) they show their final state.
    pub fn moving(mut self, motion: &'a Motion) -> Self {
        self.motion = Some(motion);
        self
    }

    /// An animated number belonging to the window `owner`.
    pub fn anim(&self, owner: &str, name: &str, target: f32, initial: f32) -> f32 {
        self.motion.map_or(target, |m| m.value(owner, name, target, initial))
    }

    pub fn weight(&self) -> i32 {
        crate::gfx::weight_number(&self.s.weight)
    }

    /// Headings are one step heavier than the chosen weight.
    pub fn bold(&self) -> i32 {
        match self.weight() {
            400 => 600,
            600 => 700,
            _ => 900,
        }
    }

    /// A canvas for a box of this logical size, with room for the shadow.
    pub fn canvas(&self, w: f32, h: f32) -> Option<Canvas> {
        Canvas::new(w + 2.0 * PAD, h + 2.0 * PAD, self.scale, PAD, PAD)
    }

    /// Finishes a canvas and puts the soft shadow under its box.
    pub fn shadowed(&self, c: Canvas, w: f32, h: f32, r: f32) -> Bitmap {
        let (mut bmp, s) = c.finish();
        bmp.shadow(PAD * s, (PAD + 4.0) * s, w * s, h * s, r * s, 9.0 * s, 55.0);
        bmp
    }

    /// Task text as shown (optionally Capitalizing Each Word). The stored text never changes.
    pub fn show(&self, text: &str) -> String {
        if !self.s.capitalize {
            return text.to_string();
        }
        let mut start = true;
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            if start {
                out.extend(c.to_uppercase());
            } else {
                out.push(c);
            }
            start = c == ' ' || c == '\n';
        }
        out
    }
}
