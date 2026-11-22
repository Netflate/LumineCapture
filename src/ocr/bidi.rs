// Reverses right-to-left text for copy/paste operations.
//
// OCR engine reads images left-to-right, returning Arabic characters in visual order.
// Character positions (`char_x`) stay visual, but the text string is converted to logical order
// when copied: Latin text and numbers keep their original direction, while Arabic text is flipped.

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Ltr,
    Rtl,
    Neutral,
    Mark,
}

fn class(c: char) -> Class {
    match c as u32 {
        0x0591..=0x05C7 | 0x0610..=0x061A | 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06ED => {
            Class::Mark
        }
        0x0660..=0x0669 | 0x06F0..=0x06F9 => Class::Ltr,
        0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF => Class::Rtl,
        _ if c.is_alphanumeric() => Class::Ltr,
        _ => Class::Neutral,
    }
}

fn is_digit(c: char) -> bool {
    matches!(c, '0'..='9' | '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}')
}

fn is_european_terminator(c: char) -> bool {
    matches!(
        c,
        '#' | '$' | '%' | '°' | '±' | '‰' | '‱' | '′' | '″' | '¢' | '£' | '¤' | '¥'
    ) || matches!(c as u32, 0x20A0..=0x20CF)
}

pub fn is_rtl(text: &str) -> bool {
    text.chars().any(|c| class(c) == Class::Rtl)
}

pub fn to_logical(visual: &str) -> String {
    if !is_rtl(visual) {
        return visual.to_string();
    }
    let chars: Vec<char> = visual.chars().collect();

    let mut units: Vec<(usize, usize, Class)> = Vec::new();
    for (i, &c) in chars.iter().enumerate() {
        match (class(c), units.last_mut()) {
            (Class::Mark, Some(unit)) => unit.1 = i + 1,
            (Class::Mark, None) => units.push((i, i + 1, Class::Neutral)),
            (cls, _) => units.push((i, i + 1, cls)),
        }
    }

    // sign like % $ ° next to a number is part of it, otherwise "80%" in RTL text copies as "%80"
    let mut i = 0;
    while i < units.len() {
        let c = chars[units[i].0];
        if !is_european_terminator(c) {
            i += 1;
            continue;
        }
        let start = i;
        while i < units.len() && is_european_terminator(chars[units[i].0]) {
            i += 1;
        }
        let touches_digit = (start > 0 && is_digit(chars[units[start - 1].0]))
            || (i < units.len() && is_digit(chars[units[i].0]));
        if touches_digit {
            for unit in &mut units[start..i] {
                unit.2 = Class::Ltr;
            }
        }
    }

    let mut runs: Vec<(usize, usize, bool)> = Vec::new();
    let mut i = 0;
    while i < units.len() {
        let (start, mut end, cls) = units[i];
        i += 1;
        if cls != Class::Ltr {
            runs.push((start, end, false));
            continue;
        }
        loop {
            let mut k = i;
            while k < units.len() && units[k].2 == Class::Neutral {
                k += 1;
            }
            if k < units.len() && units[k].2 == Class::Ltr {
                end = units[k].1;
                i = k + 1;
            } else {
                break;
            }
        }
        runs.push((start, end, true));
    }

    let mut out = String::with_capacity(visual.len());
    for &(start, end, ltr) in runs.iter().rev() {
        for &c in &chars[start..end] {
            out.push(if ltr { c } else { mirror(c) });
        }
    }
    out
}

pub fn to_visual(logical: &str) -> String {
    // This transform is its own inverse for the supported bidi runs.
    to_logical(logical)
}

fn mirror(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::{to_logical, to_visual};

    #[test]
    fn european_terminators_stay_with_numbers() {
        assert_eq!(to_logical("80% תוריהב"), "בהירות 80%");

        let rtl_word_reversed = "عوطسلا";
        let arabic = format!("80% {rtl_word_reversed}");
        assert!(to_logical(&arabic).ends_with("80%"));

        assert!(to_logical("$5 תוריהב").ends_with("$5"));
        assert!(to_logical("5° תוריהב").ends_with("5°"));
    }

    #[test]
    fn transform_is_an_involution_for_mixed_text() {
        for text in [
            "שלום (hello) 80%",
            "abc % שלום",
            "שלום [80%] world",
            "مرحبا $5 and 5°",
        ] {
            assert_eq!(to_visual(&to_logical(text)), text);
        }
    }

    #[test]
    fn pure_ltr_is_unchanged() {
        let text = "A pure LTR string: $5, 80%, and 5°.";
        assert_eq!(to_logical(text), text);
    }
}
