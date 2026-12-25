//! Colours, themes and the little motivational lines.

use crate::model::Settings;

/// RGBA, each 0..1.
#[derive(Clone, Copy)]
pub struct Color(pub f32, pub f32, pub f32, pub f32);

pub const fn rgb(v: u32) -> Color {
    Color(
        ((v >> 16) & 255) as f32 / 255.0,
        ((v >> 8) & 255) as f32 / 255.0,
        (v & 255) as f32 / 255.0,
        1.0,
    )
}

/// Blend two colours; `t` is the weight of `a`.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let f = |x: f32, y: f32| x * t + y * (1.0 - t);
    Color(f(a.0, b.0), f(a.1, b.1), f(a.2, b.2), f(a.3, b.3))
}

impl Color {
    pub fn hex(self) -> String {
        let b = |v: f32| (v * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", b(self.0), b(self.1), b(self.2))
    }
}

pub const GREEN: Color = rgb(0x30D158);
pub const RED: Color = rgb(0xFF453A);
pub const WHITE: Color = rgb(0xFFFFFF);
pub const BLACK: Color = rgb(0x000000);

pub const ACCENTS: [(&str, Color); 5] = [
    ("Blue", rgb(0x0A84FF)),
    ("Green", rgb(0x30D158)),
    ("Orange", rgb(0xFF9F0A)),
    ("Pink", rgb(0xFF375F)),
    ("Purple", rgb(0xBF5AF2)),
];

#[derive(Clone, Copy)]
pub struct Theme {
    pub key: &'static str,
    pub name: &'static str,
    /// A light theme: cards need a hairline.
    pub lit: bool,
    pub card: Color,
    pub text: Color,
    pub border: Color,
    pub bg: Color,
    pub row: Color,
    pub sub: Color,
    pub sep: Color,
    pub seg: Color,
    pub seg_on: Color,
    pub track: Color,
}

macro_rules! theme {
    ($key:literal, $name:literal, $lit:literal, $($v:literal),+) => {{
        let c = [$(rgb($v)),+];
        Theme { key: $key, name: $name, lit: $lit, card: c[0], text: c[1], border: c[2], bg: c[3], row: c[4],
                sub: c[5], sep: c[6], seg: c[7], seg_on: c[8], track: c[9] }
    }};
}

pub const THEMES: [Theme; 6] = [
    theme!("light", "Light", true, 0xFFFFFF, 0x1C1C1E, 0xE5E5EA, 0xF2F2F7, 0xFFFFFF, 0x8E8E93, 0xE5E5EA, 0xE3E3E8, 0xFFFFFF, 0xE5E5EA),
    theme!("dark", "Dark", false, 0x2C2C2E, 0xF2F2F7, 0x3A3A3C, 0x1C1C1E, 0x2C2C2E, 0x98989D, 0x3A3A3C, 0x2C2C2E, 0x636366, 0x48484A),
    theme!("midnight", "Midnight", false, 0x131C2E, 0xE6EDF7, 0x22304A, 0x0B1220, 0x131C2E, 0x8A9BB5, 0x22304A, 0x1A263B, 0x2C3E5E, 0x2A3A57),
    theme!("forest", "Forest", false, 0x17261D, 0xE4F2E8, 0x24382B, 0x0F1A14, 0x17261D, 0x86A592, 0x24382B, 0x1D3024, 0x2F4A39, 0x2E4636),
    theme!("sand", "Sand", true, 0xFFFBF3, 0x3B3226, 0xE6DCCB, 0xF4EEE3, 0xFFFBF3, 0x9A8D7A, 0xE6DCCB, 0xE9DFCD, 0xFFFBF3, 0xE6DCCB),
    theme!("rose", "Rose", true, 0xFFFFFF, 0x3A1F2A, 0xF1D9E0, 0xFBEFF2, 0xFFFFFF, 0xA8808F, 0xF1D9E0, 0xF5DFE6, 0xFFFFFF, 0xF1D9E0),
];

pub fn theme(s: &Settings) -> Theme {
    THEMES.into_iter().find(|t| t.key == s.theme).unwrap_or(THEMES[0])
}

pub fn accent(s: &Settings) -> Color {
    ACCENTS.iter().find(|a| a.0 == s.accent).unwrap_or(&ACCENTS[0]).1
}

pub const CHEERS_START: [[&str; 6]; 2] = [
    ["Fresh day. Fresh boxes.", "Start with the easy one.", "Just one box. Go.", "Your future self says hi.", "Boxes won't tick themselves.", "Tiny box, zero excuses."],
    ["يلا يا بطل، نبدأ", "ابدأ بأسهل واحدة وخلاص", "يلا بينا، المربعات مستنياك", "ولا تفكر كتير، ابدأ وخلاص", "النهارده يوم جديد، استغله", "مفيش حجة، المربع صغير!"],
];
pub const CHEERS_MID: [[&str; 6]; 2] = [
    ["Good pace. Keep rolling.", "Halfway there. Don't stop.", "Look at you go.", "Small steps still count.", "The boxes are getting nervous.", "Keep going, champ."],
    ["حلو أوي، كمل", "قربت تخلص، متقفش دلوقتي", "شغل عالي يا وحش", "نص الطريق خلص", "المربعات بدأت تخاف منك", "كمل يا بطل، إنت قدها"],
];
pub const CHEERS_FULL: [[&str; 6]; 2] = [
    ["Perfect day. Take a bow.", "All done. Be proud.", "Boxes: defeated.", "Nailed it. Snack time.", "Legend behavior.", "Done. The couch awaits."],
    ["تمام يا بطل، يوم كامل!", "ما شاء الله عليك، خلصتها", "المربعات استسلمت خلاص", "إنت وحش بجد، ارتاح بقى", "يوم مثالي، فخورين بيك", "خلصت! تستاهل كوباية شاي"],
];

/// Today's line for a card. It stays the same all day for the same progress.
pub fn cheer(mode: &str, id: &str, day: &str, done: usize, total: usize) -> Option<&'static str> {
    if total == 0 || !matches!(mode, "en" | "ar" | "both") {
        return None;
    }
    let set = if done >= total { &CHEERS_FULL } else if done == 0 { &CHEERS_START } else { &CHEERS_MID };
    let pool: Vec<&'static str> = match mode {
        "en" => set[0].to_vec(),
        "ar" => set[1].to_vec(),
        _ => set.concat(),
    };
    let hash = format!("{id}{day}{done}")
        .bytes()
        .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    Some(pool[hash as usize % pool.len()])
}
