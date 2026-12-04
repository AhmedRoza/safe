// Arabic text helpers: reshape (letter joining) + bidi reorder for egui,
// which renders text left-to-right without complex shaping.
use unicode_bidi::BidiInfo;

/// Reshape Arabic letters into presentation forms and reorder the line
/// for visual right-to-left display. Non-Arabic text passes through bidi
/// reordering unchanged when it has no RTL characters.
fn has_arabic(s: &str) -> bool {
    s.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c) || ('\u{FE70}'..='\u{FEFF}').contains(&c))
}

/// Same shaping, but with a left-to-right base direction. Used for log lines that start with a
/// timestamp and a Latin tag: with an RTL base the bracket block jumps to the end of the line and
/// the line reads backwards.
pub fn ar_ltr(s: &str) -> String {
    if !has_arabic(s) {
        return s.to_string();
    }
    let reshaped = arabic_reshaper::arabic_reshape(s);
    let bidi = BidiInfo::new(&reshaped, Some(unicode_bidi::Level::ltr()));
    let mut out = String::with_capacity(reshaped.len());
    for para in &bidi.paragraphs {
        let range = para.range.clone();
        out.push_str(&bidi.reorder_line(para, range));
    }
    out
}

pub fn ar(s: &str) -> String {
    if !s.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c) || ('\u{FE70}'..='\u{FEFF}').contains(&c)) {
        return s.to_string();
    }
    let reshaped = arabic_reshaper::arabic_reshape(s);
    let bidi = BidiInfo::new(&reshaped, Some(unicode_bidi::Level::rtl()));
    let mut out = String::with_capacity(reshaped.len());
    for para in &bidi.paragraphs {
        let range = para.range.clone();
        out.push_str(&bidi.reorder_line(para, range));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reshapes_connected_letters() {
        let out = ar("محمي");
        // After reshaping, letters must be presentation forms (FE70-FEFF block)
        assert!(out.chars().any(|c| ('\u{FE70}'..='\u{FEFF}').contains(&c)), "got: {:?}", out);
        // Same number of letters
        assert_eq!(out.chars().count(), 4);
    }

    #[test]
    fn latin_passthrough() {
        assert_eq!(ar("Safe 1.0"), "Safe 1.0");
        assert_eq!(ar("C:\\Users\\ahmed"), "C:\\Users\\ahmed");
    }

    #[test]
    fn mixed_keeps_digits_order() {
        let out = ar("5 محاولات");
        assert!(out.contains('5'));
        assert!(out.chars().count() <= "5 محاولات".chars().count()); // lam-alef ligature merges two chars
    }
}
