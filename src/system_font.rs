//! Rune uses these faces for the whole UI. Video subtitles stay with libmpv.

#[cfg(any(windows, target_os = "linux"))]
pub const FONTS: &[&[u8]] = &[include_bytes!("../assets/SourceHanSansSC-VF.ttf")];
#[cfg(not(any(windows, target_os = "linux")))]
pub const FONTS: &[&[u8]] = &[];

// Source Han Sans covers Latin too, so Segoe UI must come first on Windows.
const SANS: &str = if cfg!(windows) {
    "Segoe UI, Source Han Sans SC VF"
} else if cfg!(target_os = "linux") {
    "Source Han Sans SC VF"
} else if cfg!(target_vendor = "apple") {
    "System Font"
} else if cfg!(target_os = "android") {
    // Quoting lets Rune look up the actual alias in Android's fonts.xml.
    "\"sans-serif\""
} else {
    "system-ui, sans-serif"
};

pub const FAMILIES: (&str, &str) = (SANS, "ui-monospace");

#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests {
    use super::*;
    use rune::{
        TextStyle,
        text::{PositionedItem, TextSystem},
    };
    use rune_font::{FontRef, name_id};

    #[test]
    fn mixed_title_and_time_use_the_expected_faces() {
        let mut text = TextSystem::new(FONTS, FAMILIES);
        for weight in [400., 550., 600.] {
            check_faces(&mut text, TextStyle::new(14., weight));
        }
    }

    fn check_faces(text: &mut TextSystem, style: TextStyle) {
        let sample = "KTP潮汐之外4K09:28";
        let layout = text.layout_rich(sample, &[], style, 1.25, None);
        let mut seen = String::new();
        for line in layout.lines() {
            for item in line.items() {
                let PositionedItem::GlyphRun(glyphs) = item else {
                    continue;
                };
                let run = glyphs.run();
                let part = &sample[run.text_range()];
                let face = run.font();
                let names = FontRef::from_index(face.blob.as_ref(), face.index)
                    .unwrap()
                    .name()
                    .unwrap();
                let family = names
                    .localized_strings(name_id::TYPO_FAMILY)
                    .english_or_first()
                    .or_else(|| names.localized_strings(name_id::FAMILY).english_or_first())
                    .unwrap()
                    .to_string();
                assert!(
                    glyphs.glyphs().all(|g| g.id != 0),
                    "missing glyph in {part}"
                );
                for ch in part.chars() {
                    let expected = if cfg!(windows) && ch.is_ascii() {
                        "Segoe UI"
                    } else {
                        "Source Han Sans SC VF"
                    };
                    assert_eq!(family, expected, "wrong font for {ch} in {part}");
                }
                seen.push_str(part);
            }
        }
        assert_eq!(seen, sample);
    }
}
