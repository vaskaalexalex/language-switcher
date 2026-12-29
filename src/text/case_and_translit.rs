use crate::text::layout_converter::is_cyrillic;

pub fn fix_caps_word(word: &str) -> Option<String> {
    let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() < 2 {
        return None;
    }

    let first_lower_rest_upper =
        letters[0].is_lowercase() && letters[1..].iter().all(|c| c.is_uppercase());
    if first_lower_rest_upper {
        return Some(to_title_case(word));
    }

    let two_upper_then_lower = letters.len() >= 3
        && letters[0].is_uppercase()
        && letters[1].is_uppercase()
        && letters[2..].iter().all(|c| c.is_lowercase());
    if two_upper_then_lower {
        return Some(to_title_case(word));
    }

    None
}

pub fn invert_or_cycle_case(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }

    if let Some(fixed) = fix_caps_word(input) {
        return fixed;
    }

    let letters: Vec<char> = input.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return input.to_string();
    }

    let all_upper = letters.iter().all(|c| c.is_uppercase());
    if all_upper {
        return input.to_lowercase();
    }

    let all_lower = letters.iter().all(|c| c.is_lowercase());
    if all_lower {
        return input.to_uppercase();
    }

    let title_like = letters[0].is_uppercase() && letters[1..].iter().all(|c| c.is_lowercase());
    if title_like {
        return input.to_lowercase();
    }

    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_uppercase() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
        } else if ch.is_lowercase() {
            for uc in ch.to_uppercase() {
                out.push(uc);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn to_title_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut seen_letter = false;
    for ch in input.chars() {
        if ch.is_alphabetic() {
            if !seen_letter {
                seen_letter = true;
                for uc in ch.to_uppercase() {
                    out.push(uc);
                }
            } else {
                for lc in ch.to_lowercase() {
                    out.push(lc);
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn transliterate(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    if input.chars().any(is_cyrillic) {
        transliterate_ru_to_lat(input)
    } else {
        transliterate_lat_to_ru(input)
    }
}

fn transliterate_ru_to_lat(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len() + input.len() / 2);

    for i in 0..chars.len() {
        let ch = chars[i];
        let lower = ch.to_lowercase().next().unwrap_or(ch);
        let Some(lat) = ru_char_to_lat(lower) else {
            out.push(ch);
            continue;
        };

        if ch.is_uppercase() {
            let next_is_upper = chars
                .get(i + 1)
                .is_some_and(|c| c.is_alphabetic() && c.is_uppercase());
            let prev_is_upper = i > 0
                && chars
                    .get(i - 1)
                    .is_some_and(|c| c.is_alphabetic() && c.is_uppercase());
            if next_is_upper || (prev_is_upper && !chars.get(i + 1).is_some_and(|c| c.is_lowercase())) {
                out.push_str(&lat.to_uppercase());
            } else {
                let mut lat_chars = lat.chars();
                if let Some(first) = lat_chars.next() {
                    for uc in first.to_uppercase() {
                        out.push(uc);
                    }
                    out.push_str(lat_chars.as_str());
                }
            }
        } else {
            out.push_str(lat);
        }
    }
    out
}

fn ru_char_to_lat(ch: char) -> Option<&'static str> {
    match ch {
        'а' => Some("a"),
        'б' => Some("b"),
        'в' => Some("v"),
        'г' => Some("g"),
        'д' => Some("d"),
        'е' => Some("e"),
        'ё' => Some("yo"),
        'ж' => Some("zh"),
        'з' => Some("z"),
        'и' => Some("i"),
        'й' => Some("y"),
        'к' => Some("k"),
        'л' => Some("l"),
        'м' => Some("m"),
        'н' => Some("n"),
        'о' => Some("o"),
        'п' => Some("p"),
        'р' => Some("r"),
        'с' => Some("s"),
        'т' => Some("t"),
        'у' => Some("u"),
        'ф' => Some("f"),
        'х' => Some("kh"),
        'ц' => Some("ts"),
        'ч' => Some("ch"),
        'ш' => Some("sh"),
        'щ' => Some("shch"),
        'ъ' => Some(""),
        'ы' => Some("y"),
        'ь' => Some(""),
        'э' => Some("e"),
        'ю' => Some("yu"),
        'я' => Some("ya"),
        _ => None,
    }
}

fn transliterate_lat_to_ru(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let lower: Vec<char> = chars
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    let mut out = String::with_capacity(input.len() * 2);
    let mut i = 0;

    while i < chars.len() {
        let is_upper = chars[i].is_uppercase();
        if i + 4 <= lower.len() && lower[i..i + 4] == ['s', 'h', 'c', 'h'] {
            push_cased(&mut out, 'щ', is_upper);
            i += 4;
            continue;
        }
        if i + 2 <= lower.len() {
            let pair = (lower[i], lower[i + 1]);
            let multi = match pair {
                ('z', 'h') => Some('ж'),
                ('k', 'h') => Some('х'),
                ('t', 's') => Some('ц'),
                ('c', 'h') => Some('ч'),
                ('s', 'h') => Some('ш'),
                ('y', 'o') => Some('ё'),
                ('y', 'u') => Some('ю'),
                ('y', 'a') => Some('я'),
                ('j', 'o') => Some('ё'),
                ('j', 'u') => Some('ю'),
                ('j', 'a') => Some('я'),
                _ => None,
            };
            if let Some(ru) = multi {
                push_cased(&mut out, ru, is_upper);
                i += 2;
                continue;
            }
        }
        let single = match lower[i] {
            'a' => Some('а'),
            'b' => Some('б'),
            'v' => Some('в'),
            'g' => Some('г'),
            'd' => Some('д'),
            'e' => Some('е'),
            'z' => Some('з'),
            'i' => Some('и'),
            'y' => Some('й'),
            'j' => Some('й'),
            'k' => Some('к'),
            'l' => Some('л'),
            'm' => Some('м'),
            'n' => Some('н'),
            'o' => Some('о'),
            'p' => Some('п'),
            'r' => Some('р'),
            's' => Some('с'),
            't' => Some('т'),
            'u' => Some('у'),
            'f' => Some('ф'),
            'h' => Some('х'),
            'c' => Some('ц'),
            'w' => Some('в'),
            'x' => Some('к'),
            'q' => Some('к'),
            _ => None,
        };
        if let Some(ru) = single {
            push_cased(&mut out, ru, is_upper);
        } else {
            out.push(chars[i]);
        }
        i += 1;
    }
    out
}

fn push_cased(out: &mut String, ch: char, upper: bool) {
    if upper {
        for uc in ch.to_uppercase() {
            out.push(uc);
        }
    } else {
        out.push(ch);
    }
}
