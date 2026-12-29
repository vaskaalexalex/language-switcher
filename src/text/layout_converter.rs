const EN_TO_RU_ASCII: [char; 128] = {
    let mut table = ['\0'; 128];
    table[b'q' as usize] = 'й';
    table[b'w' as usize] = 'ц';
    table[b'e' as usize] = 'у';
    table[b'r' as usize] = 'к';
    table[b't' as usize] = 'е';
    table[b'y' as usize] = 'н';
    table[b'u' as usize] = 'г';
    table[b'i' as usize] = 'ш';
    table[b'o' as usize] = 'щ';
    table[b'p' as usize] = 'з';
    table[b'[' as usize] = 'х';
    table[b']' as usize] = 'ъ';
    table[b'a' as usize] = 'ф';
    table[b's' as usize] = 'ы';
    table[b'd' as usize] = 'в';
    table[b'f' as usize] = 'а';
    table[b'g' as usize] = 'п';
    table[b'h' as usize] = 'р';
    table[b'j' as usize] = 'о';
    table[b'k' as usize] = 'л';
    table[b'l' as usize] = 'д';
    table[b';' as usize] = 'ж';
    table[b'\'' as usize] = 'э';
    table[b'z' as usize] = 'я';
    table[b'x' as usize] = 'ч';
    table[b'c' as usize] = 'с';
    table[b'v' as usize] = 'м';
    table[b'b' as usize] = 'и';
    table[b'n' as usize] = 'т';
    table[b'm' as usize] = 'ь';
    table[b',' as usize] = 'б';
    table[b'.' as usize] = 'ю';
    table[b'`' as usize] = 'ё';

    table[b'Q' as usize] = 'Й';
    table[b'W' as usize] = 'Ц';
    table[b'E' as usize] = 'У';
    table[b'R' as usize] = 'К';
    table[b'T' as usize] = 'Е';
    table[b'Y' as usize] = 'Н';
    table[b'U' as usize] = 'Г';
    table[b'I' as usize] = 'Ш';
    table[b'O' as usize] = 'Щ';
    table[b'P' as usize] = 'З';
    table[b'{' as usize] = 'Х';
    table[b'}' as usize] = 'Ъ';
    table[b'A' as usize] = 'Ф';
    table[b'S' as usize] = 'Ы';
    table[b'D' as usize] = 'В';
    table[b'F' as usize] = 'А';
    table[b'G' as usize] = 'П';
    table[b'H' as usize] = 'Р';
    table[b'J' as usize] = 'О';
    table[b'K' as usize] = 'Л';
    table[b'L' as usize] = 'Д';
    table[b':' as usize] = 'Ж';
    table[b'"' as usize] = 'Э';
    table[b'Z' as usize] = 'Я';
    table[b'X' as usize] = 'Ч';
    table[b'C' as usize] = 'С';
    table[b'V' as usize] = 'М';
    table[b'B' as usize] = 'И';
    table[b'N' as usize] = 'Т';
    table[b'M' as usize] = 'Ь';
    table[b'<' as usize] = 'Б';
    table[b'>' as usize] = 'Ю';
    table[b'~' as usize] = 'Ё';
    table
};

#[inline(always)]
fn map_en_to_ru(ch: char) -> Option<char> {
    let code = ch as u32;
    if code < 128 {
        let mapped = EN_TO_RU_ASCII[code as usize];
        if mapped != '\0' {
            return Some(mapped);
        }
    }
    None
}

#[inline(always)]
fn map_ru_to_en(ch: char) -> Option<char> {
    match ch {
        'й' => Some('q'),
        'ц' => Some('w'),
        'у' => Some('e'),
        'к' => Some('r'),
        'е' => Some('t'),
        'н' => Some('y'),
        'г' => Some('u'),
        'ш' => Some('i'),
        'щ' => Some('o'),
        'з' => Some('p'),
        'х' => Some('['),
        'ъ' => Some(']'),
        'ф' => Some('a'),
        'ы' => Some('s'),
        'в' => Some('d'),
        'а' => Some('f'),
        'п' => Some('g'),
        'р' => Some('h'),
        'о' => Some('j'),
        'л' => Some('k'),
        'д' => Some('l'),
        'ж' => Some(';'),
        'э' => Some('\''),
        'я' => Some('z'),
        'ч' => Some('x'),
        'с' => Some('c'),
        'м' => Some('v'),
        'и' => Some('b'),
        'т' => Some('n'),
        'ь' => Some('m'),
        'б' => Some(','),
        'ю' => Some('.'),
        'ё' => Some('`'),

        'Й' => Some('Q'),
        'Ц' => Some('W'),
        'У' => Some('E'),
        'К' => Some('R'),
        'Е' => Some('T'),
        'Н' => Some('Y'),
        'Г' => Some('U'),
        'Ш' => Some('I'),
        'Щ' => Some('O'),
        'З' => Some('P'),
        'Х' => Some('{'),
        'Ъ' => Some('}'),
        'Ф' => Some('A'),
        'Ы' => Some('S'),
        'В' => Some('D'),
        'А' => Some('F'),
        'П' => Some('G'),
        'Р' => Some('H'),
        'О' => Some('J'),
        'Л' => Some('K'),
        'Д' => Some('L'),
        'Ж' => Some(':'),
        'Э' => Some('"'),
        'Я' => Some('Z'),
        'Ч' => Some('X'),
        'С' => Some('C'),
        'М' => Some('V'),
        'И' => Some('B'),
        'Т' => Some('N'),
        'Ь' => Some('M'),
        'Б' => Some('<'),
        'Ю' => Some('>'),
        'Ё' => Some('~'),
        _ => None,
    }
}

#[inline(always)]
pub fn is_cyrillic(ch: char) -> bool {
    ('\u{0400}'..='\u{04FF}').contains(&ch)
}

#[inline(always)]
fn is_letter(ch: char) -> bool {
    ch.is_ascii_alphabetic() || is_cyrillic(ch) || ch.is_alphabetic()
}

#[inline(always)]
fn is_latin(ch: char) -> bool {
    ch.is_ascii_alphabetic() || (!is_cyrillic(ch) && ch.is_alphabetic())
}

pub fn convert(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }

    let mut has_latin = false;
    let mut has_cyrillic = false;
    for ch in input.chars() {
        if ch.is_ascii_alphabetic() {
            has_latin = true;
            if has_cyrillic {
                break;
            }
        } else if is_cyrillic(ch) {
            has_cyrillic = true;
            if has_latin {
                break;
            }
        } else if !ch.is_ascii() && ch.is_alphabetic() {
            has_latin = true;
            if has_cyrillic {
                break;
            }
        }
    }

    if has_latin && has_cyrillic {
        convert_mixed(input)
    } else if has_cyrillic {
        convert_ru_to_en(input)
    } else {
        convert_en_to_ru(input)
    }
}

fn convert_mixed(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + input.len() / 2);
    let mut iter = input.chars().peekable();
    while let Some(ch) = iter.next() {
        if is_latin(ch)
            && let Some(mapped) = map_en_to_ru(ch)
        {
            out.push(mapped);
        } else if let Some(mapped) = map_en_to_ru(ch)
            && is_letter(mapped)
            && iter.peek().is_some_and(|&next| is_letter(next))
        {
            out.push(mapped);
        } else {
            out.push(ch);
        }
    }
    out
}

fn convert_en_to_ru(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    let mut iter = input.chars().peekable();
    while let Some(ch) = iter.next() {
        if is_letter(ch)
            && let Some(mapped) = map_en_to_ru(ch)
        {
            out.push(mapped);
        } else if let Some(mapped) = map_en_to_ru(ch)
            && is_letter(mapped)
            && iter.peek().is_some_and(|&next| is_letter(next))
        {
            out.push(mapped);
        } else {
            out.push(ch);
        }
    }
    out
}

fn convert_ru_to_en(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut iter = input.chars().peekable();
    while let Some(ch) = iter.next() {
        if is_letter(ch)
            && let Some(mapped) = map_ru_to_en(ch)
        {
            out.push(mapped);
        } else if let Some(mapped) = map_ru_to_en(ch)
            && is_letter(mapped)
            && iter.peek().is_some_and(|&next| is_letter(next))
        {
            out.push(mapped);
        } else {
            out.push(ch);
        }
    }
    out
}
