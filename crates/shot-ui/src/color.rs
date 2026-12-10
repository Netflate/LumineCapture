use tiny_skia::Color;

/// rgba struct since there is multiple definition of color
/// (tiny_skia::color, usvg::color, (u8,u8,u8,u8) tuple in ocr)
/// while we want to have a single source of truth
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub fn color(self) -> Color {
        Color::from_rgba8(self.0, self.1, self.2, self.3)
    }

    /// for transparency animations multiplying the alpha of the token by `k`
    pub fn fade(self, k: f32) -> Color {
        let mut c = self.color();
        c.set_alpha(c.alpha() * k.clamp(0.0, 1.0));
        c
    }

    pub fn cosmic(self) -> cosmic_text::Color {
        cosmic_text::Color::rgba(self.0, self.1, self.2, self.3)
    }

    pub fn usvg(self) -> usvg::Color {
        usvg::Color {
            red: self.0,
            green: self.1,
            blue: self.2,
        }
    }

    pub fn alpha(self) -> u8 {
        self.3
    }

    pub fn with_alpha(self, alpha: u8) -> Self {
        Self(self.0, self.1, self.2, alpha)
    }

    /// Parses "#RRGGBB" or "#RRGGBBAA" (case-insensitive, alpha defaults to 255).
    pub fn parse(s: &str) -> Result<Self, String> {
        Self::parse_hex(s)
            .ok_or_else(|| format!("invalid color {s:?}, expected #RRGGBB or #RRGGBBAA"))
    }

    pub fn parse_hex(s: &str) -> Option<Self> {
        let s = s.strip_prefix('#').unwrap_or(s);
        let byte = |i: usize| u8::from_str_radix(s.get(i..i + 2)?, 16).ok();
        match s.len() {
            6 => Some(Self(byte(0)?, byte(2)?, byte(4)?, 255)),
            8 => Some(Self(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
            _ => None,
        }
    }
}

impl From<Rgba> for Color {
    fn from(v: Rgba) -> Self {
        v.color()
    }
}

impl From<usvg::Color> for Rgba {
    fn from(c: usvg::Color) -> Self {
        Rgba(c.red, c.green, c.blue, 255)
    }
}

impl<'de> serde::Deserialize<'de> for Rgba {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = <String as serde::Deserialize>::deserialize(d)?;
        Self::parse(&value).map_err(serde::de::Error::custom)
    }
}

impl serde::Serialize for Rgba {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let Rgba(r, g, b, a) = *self;
        let hex = if a == 255 {
            format!("#{r:02X}{g:02X}{b:02X}")
        } else {
            format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
        };
        serde::Serializer::serialize_str(s, &hex)
    }
}
