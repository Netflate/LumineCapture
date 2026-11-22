/// Repairs Tamil vowel signs emitted in visual order by some recognizers
pub fn normalize(text: &str, positions: &mut Vec<f32>) -> String {
    if !text.chars().any(|c| ('\u{0B80}'..='\u{0BFF}').contains(&c)) {
        return text.to_owned();
    }

    let mut chars: Vec<char> = text.chars().collect();
    let aligned = positions.len() == chars.len();

    for i in 0..chars.len().saturating_sub(1) {
        if matches!(chars[i], '\u{0BC6}' | '\u{0BC7}' | '\u{0BC8}')
            && !i.checked_sub(1).is_some_and(|p| is_consonant(chars[p]))
            && is_consonant(chars[i + 1])
        {
            chars.swap(i, i + 1);
        }
    }

    let mut normalized = Vec::with_capacity(chars.len());
    let mut kept_positions = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if i + 1 < chars.len() {
            let merged = match (chars[i], chars[i + 1]) {
                ('\u{0BC6}', '\u{0BBE}') => Some('\u{0BCA}'),
                ('\u{0BC7}', '\u{0BBE}') => Some('\u{0BCB}'),
                ('\u{0BC6}', '\u{0BD7}') => Some('\u{0BCC}'),
                _ => None,
            };
            if let Some(c) = merged {
                normalized.push(c);
                if aligned {
                    kept_positions.push(positions[i]);
                }
                i += 2;
                continue;
            }
            if matches!(chars[i], '\u{0BCA}' | '\u{0BCB}') && chars[i + 1] == '\u{0BBE}' {
                normalized.push(chars[i]);
                if aligned {
                    kept_positions.push(positions[i]);
                }
                i += 2;
                continue;
            }
        }
        normalized.push(chars[i]);
        if aligned {
            kept_positions.push(positions[i]);
        }
        i += 1;
    }

    if aligned {
        *positions = kept_positions;
    }
    normalized.into_iter().collect()
}

fn is_consonant(c: char) -> bool {
    ('\u{0B95}'..='\u{0BB9}').contains(&c)
}
