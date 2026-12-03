//! User-controlled attribution, independent of the capture backend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextOverlay {
    pub enabled: bool,
    pub text: String,
    /// 0 top left, 1 top right, 2 bottom left, 3 bottom right.
    pub position: u32,
    /// Font height relative to a 1080-pixel-high captured picture.
    pub size: u32,
    /// 0 white, 1 black, 2 yellow.
    pub color: u32,
    pub background: bool,
}

impl Default for TextOverlay {
    fn default() -> Self {
        Self {
            enabled: false,
            text: String::new(),
            position: 3,
            size: 26,
            color: 0,
            background: true,
        }
    }
}

impl TextOverlay {
    pub fn validate(&self) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        if self.text.trim().is_empty() {
            return Err("Enter the text for your signature, or turn the signature off.".into());
        }
        let normalized = self.text.replace("\r\n", "\n").replace('\r', "\n");
        if self.text.chars().count() > 300 || normalized.split('\n').count() > 3 {
            return Err("Keep the signature to 300 characters and at most three lines.".into());
        }
        if self
            .text
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\r')
        {
            return Err("The signature contains unsupported control characters.".into());
        }
        if self.position > 3 || self.color > 2 || ![18, 26, 36].contains(&self.size) {
            return Err("Choose a supported signature position, size and color.".into());
        }
        Ok(())
    }

    /// Physical capture pixels; no dependence on desktop DPI or monitor origin.
    pub fn margin(&self, width: u32, height: u32) -> u32 {
        (height / 40).max(2).min(width.min(height) / 4)
    }

    pub fn origin(&self, width: u32, height: u32, text_width: u32, text_height: u32) -> (u32, u32) {
        let margin = self.margin(width, height);
        let x = if self.position % 2 == 0 {
            margin
        } else {
            width.saturating_sub(margin + text_width)
        };
        let y = if self.position < 2 {
            margin
        } else {
            height.saturating_sub(margin + text_height)
        };
        (
            x.min(width.saturating_sub(text_width)),
            y.min(height.saturating_sub(text_height)),
        )
    }

    pub fn rgb(&self) -> [u8; 3] {
        match self.color {
            1 => [20, 20, 24],
            2 => [255, 218, 80],
            _ => [255, 255, 255],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_unicode_without_counting_utf8_bytes() {
        let mut overlay = TextOverlay {
            enabled: true,
            text: "Автор\nexample.org | @автор".into(),
            ..Default::default()
        };
        assert!(overlay.validate().is_ok());
        overlay.text = "я".repeat(300);
        assert!(overlay.validate().is_ok());
        overlay.text.push('я');
        assert!(overlay.validate().is_err());
        overlay.enabled = false;
        assert!(overlay.validate().is_ok());
    }
    #[test]
    fn rejects_empty_extra_lines_and_unsupported_settings() {
        for text in [
            " ",
            "one\ntwo\nthree\nfour",
            "one\rtwo\rthree\rfour",
            "one\ntwo\nthree\n",
            "a\0b",
        ] {
            assert!(
                TextOverlay {
                    enabled: true,
                    text: text.into(),
                    ..Default::default()
                }
                .validate()
                .is_err()
            );
        }
        assert!(
            TextOverlay {
                enabled: true,
                text: "ok".into(),
                position: 4,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }
    #[test]
    fn all_four_corners_and_tiny_frames_stay_inside_picture() {
        for position in 0..4 {
            let overlay = TextOverlay {
                position,
                ..Default::default()
            };
            let (x, y) = overlay.origin(1920, 1080, 200, 80);
            assert_eq!(x, if position % 2 == 0 { 27 } else { 1693 });
            assert_eq!(y, if position < 2 { 27 } else { 973 });
            let (x, y) = overlay.origin(16, 16, 12, 12);
            assert!(x + 12 <= 16 && y + 12 <= 16);
        }
    }
}
