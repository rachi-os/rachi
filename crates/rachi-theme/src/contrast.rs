//! WCAG 2 contrast of two theme colours, with alpha laid over a backdrop. Used by the checks of the base
//! palette and of the bar's opacity (D-005).

/// Red, green, blue and alpha, each 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

pub const WHITE: Rgba = Rgba {
    red: 1.0,
    green: 1.0,
    blue: 1.0,
    alpha: 1.0,
};
pub const BLACK: Rgba = Rgba {
    red: 0.0,
    green: 0.0,
    blue: 0.0,
    alpha: 1.0,
};

impl Rgba {
    /// `#RRGGBB` or `#RRGGBBAA`.
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        if !matches!(digits.len(), 6 | 8) || !digits.is_ascii() {
            return None;
        }
        let channel = |index: usize| {
            u8::from_str_radix(&digits[index * 2..index * 2 + 2], 16)
                .ok()
                .map(|byte| f64::from(byte) / 255.0)
        };
        Some(Self {
            red: channel(0)?,
            green: channel(1)?,
            blue: channel(2)?,
            alpha: if digits.len() == 8 { channel(3)? } else { 1.0 },
        })
    }

    /// The same colour with its alpha multiplied by `opacity`.
    pub fn faded(self, opacity: f64) -> Self {
        Self {
            alpha: self.alpha * opacity,
            ..self
        }
    }

    /// This colour laid over an opaque backdrop.
    pub fn over(self, backdrop: Self) -> Self {
        let mix = |top: f64, bottom: f64| top * self.alpha + bottom * (1.0 - self.alpha);
        Self {
            red: mix(self.red, backdrop.red),
            green: mix(self.green, backdrop.green),
            blue: mix(self.blue, backdrop.blue),
            alpha: 1.0,
        }
    }

    fn luminance(self) -> f64 {
        let linear = |channel: f64| {
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.red) + 0.7152 * linear(self.green) + 0.0722 * linear(self.blue)
    }
}

/// The contrast ratio of text on a surface; both opaque (lay them over a backdrop first).
pub fn ratio(text: Rgba, surface: Rgba) -> f64 {
    let (first, second) = (text.luminance(), surface.luminance());
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::{BLACK, Rgba, WHITE, ratio};

    #[test]
    fn black_on_white_is_twenty_one() {
        assert!((ratio(BLACK, WHITE) - 21.0).abs() < 1e-9);
        assert!((ratio(WHITE, WHITE) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn alpha_is_laid_over_the_backdrop() {
        let half = Rgba::parse("#00000080").unwrap().over(WHITE);
        assert!((half.red - (1.0 - 128.0 / 255.0)).abs() < 1e-9);
        assert_eq!(Rgba::parse("#FFFFFF").unwrap().faded(0.5).alpha, 0.5);
        assert_eq!(Rgba::parse("#12"), None);
    }
}
