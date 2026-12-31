//! The link as a QR code, to open it on a phone. Made here, so the link goes
//! nowhere else.

use qrcodegen::{QrCode, QrCodeEcc, QrSegment, Version};

/// Codes with more in them have squares too small for a camera to tell apart.
const LARGEST: u8 = 22;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    side: usize,
    dark: Vec<bool>,
}

impl Code {
    /// `None` if the link is too long.
    pub fn of(link: &str) -> Option<Self> {
        let segments = QrSegment::make_segments(link);
        let code = QrCode::encode_segments_advanced(
            &segments,
            QrCodeEcc::Low,
            Version::MIN,
            Version::new(LARGEST),
            None,
            // As much protection against misreading as the size allows.
            true,
        )
        .ok()?;
        let dark = (0..code.size())
            .flat_map(|y| (0..code.size()).map(move |x| (x, y)))
            .map(|(x, y)| code.get_module(x, y))
            .collect();
        Some(Self {
            side: code.size() as usize,
            dark,
        })
    }

    /// Squares per side.
    pub fn side(&self) -> usize {
        self.side
    }

    /// Dark stretches as row, first column and length.
    pub fn runs(&self) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        self.dark
            .chunks(self.side)
            .enumerate()
            .flat_map(|(row, squares)| {
                let mut at = 0;
                squares
                    .chunk_by(|a, b| a == b)
                    .filter_map(move |run| {
                        let start = at;
                        at += run.len();
                        run[0].then_some((row, start, run.len()))
                    })
                    .collect::<Vec<_>>()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_cover_exactly_the_dark_squares() {
        let code = Code::of("https://github.com/rust-lang/rust").unwrap();
        let mut drawn = vec![false; code.side() * code.side()];
        for (row, start, length) in code.runs() {
            drawn[row * code.side() + start..][..length].fill(true);
        }
        assert_eq!(drawn, code.dark);
        // Every code has this pattern in its corner.
        assert_eq!(code.runs().next(), Some((0, 0, 7)));
    }

    #[test]
    fn links_that_are_too_long_have_none() {
        assert!(Code::of(&format!("https://a.test/{}", "x".repeat(900))).is_some());
        assert!(Code::of(&format!("https://a.test/{}", "x".repeat(1100))).is_none());
    }
}
