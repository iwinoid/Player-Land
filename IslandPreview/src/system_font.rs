//! Rune uses the operating system's default UI font for the whole interface.
//! Video subtitles stay with libmpv.

pub const FONTS: &[&[u8]] = &[];

#[cfg(windows)]
fn windows_ui_font() -> Option<String> {
    use rune_win32::Win32::UI::WindowsAndMessaging::SystemParametersInfoW;

    const SPI_GETNONCLIENTMETRICS: u32 = 0x0029;

    #[repr(C)]
    struct LogFontW {
        lf_height: i32,
        lf_width: i32,
        lf_escapement: i32,
        lf_orientation: i32,
        lf_weight: i32,
        lf_italic: u8,
        lf_underline: u8,
        lf_strike_out: u8,
        lf_char_set: u8,
        lf_out_precision: u8,
        lf_clip_precision: u8,
        lf_quality: u8,
        lf_pitch_and_family: u8,
        lf_face_name: [u16; 32],
    }

    #[repr(C)]
    struct NonClientMetricsW {
        cb_size: u32,
        i_border_width: i32,
        i_scroll_width: i32,
        i_scroll_height: i32,
        i_caption_width: i32,
        i_caption_height: i32,
        lf_caption_font: LogFontW,
        i_sm_caption_width: i32,
        i_sm_caption_height: i32,
        lf_sm_caption_font: LogFontW,
        i_menu_width: i32,
        i_menu_height: i32,
        lf_menu_font: LogFontW,
        lf_status_font: LogFontW,
        lf_message_font: LogFontW,
        i_padded_border_width: i32,
    }

    let mut ncm: NonClientMetricsW = unsafe { std::mem::zeroed() };
    ncm.cb_size = std::mem::size_of::<NonClientMetricsW>() as u32;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            ncm.cb_size,
            (&mut ncm as *mut NonClientMetricsW).cast(),
            0,
        )
    };
    if ok == 0 {
        return None;
    }
    let face = &ncm.lf_message_font.lf_face_name;
    let len = face.iter().position(|&c| c == 0).unwrap_or(face.len());
    let name = String::from_utf16_lossy(&face[..len]).trim().to_string();
    if name.is_empty() { None } else { Some(name) }
}

pub fn families() -> (&'static str, &'static str) {
    #[cfg(windows)]
    {
        use std::sync::OnceLock;
        static SANS: OnceLock<&'static str> = OnceLock::new();
        let sans = *SANS.get_or_init(|| {
            let mut stack: Vec<String> = Vec::new();
            if let Some(primary) = windows_ui_font() {
                stack.push(primary);
            }
            for fallback in ["Segoe UI", "Microsoft YaHei UI"] {
                if !stack.iter().any(|f| f.eq_ignore_ascii_case(fallback)) {
                    stack.push(fallback.to_string());
                }
            }
            Box::leak(stack.join(", ").into_boxed_str())
        });
        (sans, "ui-monospace")
    }
    #[cfg(not(windows))]
    {
        const SANS: &str = if cfg!(target_vendor = "apple") {
            "System Font"
        } else if cfg!(target_os = "android") {
            // Quoting lets Rune look up the actual alias in Android's fonts.xml.
            "\"sans-serif\""
        } else {
            "system-ui, sans-serif"
        };
        (SANS, "ui-monospace")
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use rune::{
        TextStyle,
        text::{PositionedItem, TextSystem},
    };
    use rune_font::{FontRef, name_id};

    #[test]
    fn mixed_title_and_time_use_the_system_default_face() {
        assert!(FONTS.is_empty(), "should not bundle custom font binaries");
        let fams = families();
        let expected_primary = windows_ui_font().expect("Windows system message font");
        assert!(
            fams.0
                .split(',')
                .next()
                .is_some_and(|first| first.trim().eq_ignore_ascii_case(&expected_primary)),
            "primary font stack {:?} should start with system UI font {:?}",
            fams.0,
            expected_primary
        );
        let mut text = TextSystem::new(FONTS, fams);
        for weight in [400., 500., 600.] {
            check_faces(&mut text, TextStyle::new(14., weight), &expected_primary);
        }
    }

    fn check_faces(text: &mut TextSystem, style: TextStyle, expected_primary: &str) {
        let sample = "KTP潮汐之外4K09:28·×←→↑↓…";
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
                    "missing glyph in {part} (family {family})"
                );
                assert!(
                    !family.contains("Source Han Sans"),
                    "should follow system font instead of bundled Source Han Sans for {part}"
                );
                if part.chars().all(|c| c.is_ascii_alphanumeric() || c == ':') {
                    assert!(
                        family.eq_ignore_ascii_case(expected_primary),
                        "expected system default font {expected_primary} for {part}, got {family}"
                    );
                }
                seen.push_str(part);
            }
        }
        assert_eq!(seen, sample);
    }
}
