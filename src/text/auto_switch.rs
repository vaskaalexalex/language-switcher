use crate::text::layout_converter::{self, is_cyrillic};

const BUILTIN_WHITELIST: &[&str] = &[
    "a", "am", "an", "as", "at", "be", "by", "do", "go", "he", "if", "in", "is", "it", "me", "my",
    "no", "of", "ok", "on", "or", "so", "to", "up", "us", "we",
    "ai", "cd", "ci", "db", "dm", "id", "io", "ip", "js", "mr", "os", "pm", "pr", "qa", "ts", "ui",
    "ux", "vs", "yt",
    "api", "app", "arc", "awk", "bin", "bot", "brb", "btw", "cfg", "cli", "cpu", "css", "csv",
    "dev", "dmg", "dns", "doc", "elk", "env", "err", "etc", "ext", "fix", "fmt", "fyi", "gdb",
    "gif", "git", "gpu", "gui", "hex", "ide", "idk", "img", "ios", "jpg", "jwt", "k8s", "key",
    "len", "let", "lib", "log", "mac", "man", "md5", "min", "max", "mnt", "mod", "msg", "mut",
    "nil", "npm", "obj", "omg", "opt", "osx", "pdf", "pid", "pkg", "png", "ptr", "pub", "pwd",
    "ram", "ref", "req", "res", "rmq", "rpc", "rpm", "rsa", "run", "sdk", "sed", "sha", "sql",
    "src", "srv", "ssd", "ssh", "ssl", "std", "str", "svg", "sys", "tab", "tag", "tar", "tcp",
    "tls", "tmp", "tsv", "tty", "tui", "udp", "uid", "uri", "url", "usb", "usr", "utf", "var",
    "vec", "vim", "vpn", "wip", "www", "xml", "zip", "zsh",
    "asap", "bash", "bool", "brew", "char", "cors", "curl", "diff", "enum", "fish", "grep",
    "grpc", "gzip", "helm", "html", "http", "icmp", "impl", "init", "int", "ipv4", "ipv6", "jira",
    "json", "lgtm", "lint", "lldb", "llvm", "mock", "mut", "nano", "node", "none", "null", "nvim",
    "objc", "perf", "ping", "pnpm", "prod", "quit", "repo", "rust", "sbin", "self", "simd", "smtp",
    "some", "spec", "stub", "sudo", "sync", "test", "tldr", "tmux", "todo", "toml", "true", "type",
    "uint", "unix", "uuid", "void", "warp", "wasm", "yaml", "yarn",
    "admin", "apple", "ascii", "async", "await", "cargo", "clang", "const", "debug", "false",
    "figma", "gmail", "https", "kafka", "linux", "macos", "merge", "mongo", "mssql", "mutex",
    "mysql", "nginx", "oauth", "punto", "redis", "regex", "rustc", "slack", "stage", "swift",
    "usize", "isize", "xcode",
    "clippy", "commit", "cursor", "deploy", "docker", "github", "gitlab", "google", "podman",
    "python", "sentry", "sqlite", "struct", "vscode", "yandex", "postgres", "staging",
];

const TWO_LETTER_EN_TO_RU: &[&str] = &[
    "yf", "lf", "pf", "gj", "nj", "ds", "jy", "bp", "jn", "lj", "dj", "cj", "yt", "xt", "rf",
];

const IMPOSSIBLE_EN_BIGRAMS: &[&str] = &[
    "bf", "bg", "bj", "bk", "bp", "bq", "bx", "bz",
    "cf", "cg", "cj", "cp", "cq", "cv", "cw", "cx", "cz",
    "dj", "dk", "dq", "dx", "dz",
    "fc", "fd", "fg", "fh", "fj", "fk", "fm", "fp", "fq", "fv", "fw", "fx", "fz",
    "gc", "gf", "gj", "gk", "gp", "gq", "gv", "gw", "gx", "gz",
    "hg", "hh", "hj", "hk", "hq", "hv", "hx", "hz",
    "jb", "jc", "jd", "jf", "jg", "jh", "jj", "jk", "jl", "jm", "jn", "jp", "jq", "jr", "js",
    "jt", "jv", "jw", "jx", "jy", "jz",
    "kj", "kk", "kq", "kv", "kx", "kz",
    "lj", "lq", "lx",
    "mg", "mj", "mk", "mq", "mv", "mx", "mz",
    "nj", "nq", "nx", "nz",
    "pj", "pk", "pq", "pv", "pw", "px", "pz",
    "qb", "qc", "qd", "qe", "qf", "qg", "qh", "qi", "qj", "qk", "ql", "qm", "qn", "qo", "qp",
    "qq", "qr", "qs", "qt", "qv", "qw", "qx", "qy", "qz",
    "rj", "rq", "rx", "rz",
    "sf", "sj", "sv", "sx", "sz",
    "tg", "tj", "tk", "tp", "tq", "tv", "tx", "tz",
    "vb", "vc", "vd", "vf", "vg", "vh", "vj", "vk", "vl", "vm", "vn", "vp", "vq", "vt", "vv",
    "vw", "vx", "vz",
    "wg", "wj", "wq", "wv", "ww", "wx", "wz",
    "xd", "xg", "xj", "xk", "xl", "xn", "xq", "xr", "xs", "xv", "xw", "xx", "xz",
    "yj", "yk", "yq", "yv", "yx", "yz",
    "zb", "zc", "zd", "zf", "zg", "zh", "zj", "zk", "zn", "zp", "zq", "zr", "zs", "zt", "zv",
    "zx",
];

const IMPOSSIBLE_RU_BIGRAMS: &[&str] = &[
    "йй", "йъ", "йь", "йы", "ъа", "ъб", "ъв", "ъг", "ъд", "ъж", "ъз", "ъи", "ъй", "ък", "ъл",
    "ъм", "ън", "ъо", "ъп", "ър", "ъс", "ът", "ъу", "ъф", "ъх", "ъц", "ъч", "ъш", "ъщ", "ъъ",
    "ъы", "ъь", "ъэ", "ьъ", "ьь", "ьы", "ыъ", "ыь", "ыы", "ыэ",
    "щб", "щв", "щг", "щд", "щж", "щз", "щй", "щк", "щл", "щм", "щп", "щр", "щс", "щт", "щф",
    "щх", "щц", "щч", "щш", "щщ", "щы", "щэ", "щю", "щя",
    "чб", "чг", "чд", "чж", "чз", "чй", "чп", "чф", "чх", "чц", "чш", "чщ", "чы", "чэ", "чю",
    "чя",
    "жй", "жф", "жх", "жц", "жч", "жш", "жщ", "жы", "жэ", "жю", "жя",
    "шй", "шф", "шх", "шц", "шч", "шщ", "шы", "шэ", "шю", "шя",
    "цб", "цг", "цд", "цж", "цз", "цй", "цп", "цф", "цх", "цч", "цш", "цщ", "цэ", "цю", "ця",
    "фб", "фг", "фд", "фж", "фз", "фй", "фп", "фх", "фц", "фч", "фш", "фщ",
    "дщ", "дф", "дш", "шм", "мф", "фт", "гз", "зз", "кщ", "щь", "пш", "яш", "шп", "ыг", "дф",
    "фг", "гв", "сд", "рщ", "щт", "гж", "бщ", "вщ", "гщ", "зщ", "лщ", "мщ", "пщ", "сщ", "тщ",
    "хщ", "дд", "гг", "бб", "вв", "зз", "пп", "фф", "хх", "цц", "чч", "шш",
    "ьа", "ьу", "ьо", "ьэ", "аъ", "еъ", "иъ", "оъ", "уъ", "юъ", "яъ",
    "аь", "еь", "иь", "оь", "уь", "эь", "юь", "яь",
    "йа", "йу", "йы", "йэ",
    "эб", "эв", "эг", "эд", "эж", "эз", "эи", "эй", "эк", "эл", "эм", "эн", "эо", "эп", "эр",
    "эс", "эт", "эу", "эф", "эх", "эц", "эч", "эш", "эщ", "эю", "эя",
];

const VALID_RU_START_E: &[&str] = &[
    "эк", "эл", "эм", "эн", "эп", "эр", "эс", "эт", "эф", "эх", "эв", "эг", "эд", "эж", "эз",
];

const COMMON_EN_BIGRAMS: &[&str] = &[
    "th", "he", "in", "er", "an", "re", "on", "at", "en", "nd", "ti", "es", "or", "te", "of",
    "ed", "is", "it", "al", "ar", "st", "to", "nt", "ng", "se", "ha", "as", "ou", "io", "le",
    "ve", "co", "me", "de", "hi", "ri", "ro", "ic", "ne", "ea", "ra", "ce", "li", "ch", "ll",
    "be", "ma", "si", "om", "ur", "ca", "el", "ta", "la", "ns", "di", "fo", "ho", "pe", "ec",
    "pr", "no", "ct", "us", "ac", "ot", "il", "tr", "ly", "nc", "et", "ut", "ss", "so", "rs",
    "un", "lo", "wa", "ge", "ie", "wh", "ee", "wi", "em", "ad", "ol", "rt", "po", "we", "na",
    "ul", "ni", "ts", "mo", "ow", "pa", "im", "mi", "ai", "sh", "ir", "su", "id", "os", "iv",
    "ia", "am", "fi", "ci", "vi", "pl", "ig", "tu", "ev", "ld", "ry", "mp", "fe", "bl", "ab",
    "gh", "ty", "op", "wo", "sa", "ay", "ex", "ke", "fr", "oo", "av", "ag", "if", "ap", "gr",
    "od", "bo", "sp", "rd", "do", "uc", "bu", "ei", "ov", "by", "rm", "ep", "tt", "oc", "fa",
    "ef", "cu", "rn", "sc", "gi", "da", "yo", "cr", "cl", "du", "ga", "qu", "ue", "ui", "ua",
    "au", "eu", "ew", "aw", "ck", "gh", "ph", "kn", "wr", "dr", "br", "fl", "gl", "sl", "sm",
    "sn", "sw", "tw", "pp", "rr", "mm", "nn", "dd", "ff", "gg", "cc", "bb", "zz", "zi", "up",
    "py", "yt", "va", "ud",
];

const COMMON_RU_BIGRAMS: &[&str] = &[
    "ст", "но", "то", "на", "ен", "ов", "ни", "ра", "во", "ко", "ро", "ан", "ре", "по", "ор",
    "та", "пр", "ос", "не", "ер", "ет", "ал", "он", "ли", "ол", "от", "те", "ка", "ел", "ин",
    "го", "де", "ла", "до", "ит", "ль", "ва", "ри", "ес", "од", "ем", "ле", "ог", "ат", "об",
    "за", "ве", "ом", "ед", "ть", "ся", "ас", "ие", "ны", "ил", "ия", "ис", "ти", "ви", "ак",
    "да", "ам", "ме", "че", "ск", "тр", "мо", "бо", "ми", "ма", "ло", "ар", "ки", "ег", "со",
    "вы", "из", "им", "ив", "чт", "сл", "вс", "пе", "бы", "же", "хо", "ош", "шо", "уб", "бр",
    "эт", "сп", "па", "си", "иб", "доб", "бр", "ры", "ый", "зд", "ес", "сь", "ме", "ня", "тр",
    "ед", "да", "ко", "ро", "оч", "че", "по", "оп", "пр", "ав", "уд", "бу", "де", "жи", "из",
    "зн", "нь", "му", "ну", "уж", "жн", "мо", "ож", "гд", "гд", "ку", "ру", "ту", "лу", "су",
    "пу", "чу", "шу", "ду", "гу", "ву", "фу", "ху", "зу", "ющ", "ящ", "ща", "ще", "щи", "щу",
    "ча", "чу", "чи", "ша", "ше", "ши", "жа", "жи", "жу", "ца", "це", "ци", "цу", "ха", "хе",
    "хи", "ху", "фа", "фе", "фи", "фу", "яв", "яс", "ят", "ял", "ян", "яр", "ям", "юб", "юд",
    "ют", "юл", "юн", "юр", "юм", "ей", "ой", "ай", "ий", "уй", "ый", "ья", "ье", "ьи", "ью",
    "ъе", "ъя", "ъю", "гл", "дл", "бл", "пл", "кл", "вл", "фл", "хл", "зл", "мн", "дн", "тн",
    "сн", "вн", "кн", "гн", "пн", "рн", "лн", "чн", "шн", "жн", "цн", "кр", "гр", "др", "вр",
    "фр", "хр", "зр", "ср", "мр", "нр", "тв", "св", "дв", "зв", "кв", "гв", "шв", "хв", "чв",
    "см", "вм", "дм", "зм", "км", "гм", "тм", "шм", "жм", "сп", "вп", "дп", "зп", "кп", "тп",
    "ск", "вк", "дк", "зк", "тк", "пк", "бк", "мк", "нк", "лк", "рк", "чк", "шк", "жк", "цк",
    "сх", "вх", "дх", "зх", "тх", "пх", "мх", "нх", "лх", "рх", "сц", "вц", "дц", "зц", "тц",
    "пц", "мц", "нц", "лц", "рц", "сч", "вч", "дч", "зч", "тч", "пч", "мч", "нч", "лч", "рч",
    "ёж", "ёл", "ём", "ён", "ёр", "ёс", "ёт", "ёх", "ёш", "бё", "вё", "гё", "дё", "жё", "зё",
    "кё", "лё", "мё", "нё", "пё", "рё", "сё", "тё", "фё", "хё", "чё", "шё", "щё",
];

fn is_ru_vowel(c: char) -> bool {
    matches!(c, 'а' | 'е' | 'ё' | 'и' | 'о' | 'у' | 'ы' | 'э' | 'ю' | 'я')
}

fn is_en_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
}

fn is_disqualifying_symbol(c: char) -> bool {
    c.is_ascii_digit()
        || matches!(
            c,
            '@' | '/' | '\\' | '_' | '=' | '+' | '*' | '#' | '$' | '%' | '^' | '&' | '(' | ')' | '|' | '?' | '!'
        )
}

fn strip_outer_punctuation(word: &str) -> &str {
    let mut s = word;
    while let Some(last) = s.chars().last() {
        if matches!(last, '.' | ',' | '!' | '?' | ':' | ';' | ')' | ']' | '"' | '\'')
            && !is_ru_mapped_trailing_only(s, last)
        {
            s = &s[..s.len() - last.len_utf8()];
        } else {
            break;
        }
    }
    s
}

fn is_ru_mapped_trailing_only(s: &str, last: char) -> bool {
    if matches!(last, ']' | ';') {
        let prefix = &s[..s.len() - last.len_utf8()];
        return prefix.chars().any(|c| c.is_ascii_alphabetic())
            && !prefix.chars().any(is_cyrillic);
    }
    false
}

pub fn should_auto_switch(raw_word: &str, user_exceptions: &[String]) -> Option<String> {
    let word = strip_outer_punctuation(raw_word);
    if word.len() < 2 {
        return None;
    }

    if word.chars().any(is_disqualifying_symbol) {
        return None;
    }

    let lower = word.to_lowercase();
    if user_exceptions
        .iter()
        .any(|e| e.eq_ignore_ascii_case(&lower) || e.to_lowercase() == lower)
    {
        return None;
    }
    if BUILTIN_WHITELIST.contains(&lower.as_str()) {
        return None;
    }

    let has_cyr = word.chars().any(is_cyrillic);
    let has_lat = word.chars().any(|c| c.is_ascii_alphabetic());

    if has_cyr && has_lat {
        let converted = layout_converter::convert(raw_word);
        if converted != raw_word {
            return Some(converted);
        }
        return None;
    }

    if !has_cyr && !has_lat {
        return None;
    }

    let letter_count = word.chars().filter(|c| c.is_alphabetic()).count();
    let all_upper = letter_count >= 2 && word.chars().filter(|c| c.is_alphabetic()).all(|c| c.is_uppercase());
    if all_upper && letter_count <= 3 {
        return None;
    }

    if has_lat {
        check_latin_meant_russian(raw_word, word, &lower)
    } else {
        check_cyrillic_meant_english(raw_word, word, &lower)
    }
}

fn check_latin_meant_russian(raw_word: &str, word: &str, lower: &str) -> Option<String> {
    if lower.chars().count() == 2 {
        if TWO_LETTER_EN_TO_RU.contains(&lower) {
            return Some(layout_converter::convert(raw_word));
        }
        return None;
    }

    if lower.contains('.') {
        let parts: Vec<&str> = lower.split('.').collect();
        if parts.len() == 2 && !parts[0].is_empty() && !parts[1].is_empty() {
            if matches!(
                parts[1],
                "rs" | "ts" | "js" | "py" | "go" | "md" | "io" | "ru" | "com" | "org" | "net" | "su"
                    | "st" | "sh" | "json" | "yaml" | "toml" | "html" | "css" | "txt" | "log" | "app"
                    | "dmg" | "swift" | "cs" | "cpp" | "hpp" | "java" | "kt"
            ) {
                return None;
            }
        }
    }

    if has_unmistakable_ru_punct_key(lower) {
        let converted = layout_converter::convert(word);
        let conv_lower = converted.to_lowercase();
        if conv_lower.chars().any(is_ru_vowel) && !has_impossible_ru_bigram(&conv_lower) {
            return Some(layout_converter::convert(raw_word));
        }
        return None;
    }

    if lower.contains('\'') {
        return None;
    }

    let converted = layout_converter::convert(word);
    let conv_lower = converted.to_lowercase();
    if !conv_lower.chars().any(is_ru_vowel) {
        return None;
    }

    let en_has_vowel = lower.chars().any(is_en_vowel);
    let en_impossible = count_impossible_en_bigrams(lower);
    let ru_impossible = count_impossible_ru_bigrams(&conv_lower);

    if ru_impossible > 0 {
        return None;
    }

    let en_score = score_en(lower);
    let ru_score = score_ru(&conv_lower);

    if !en_has_vowel && ru_score >= 0 {
        return Some(layout_converter::convert(raw_word));
    }

    if en_impossible >= 2 && ru_score > en_score {
        return Some(layout_converter::convert(raw_word));
    }

    if en_impossible >= 1 && ru_score >= en_score + 2 {
        return Some(layout_converter::convert(raw_word));
    }

    None
}

fn check_cyrillic_meant_english(raw_word: &str, word: &str, lower: &str) -> Option<String> {
    if lower.chars().count() < 3 {
        return None;
    }

    let converted = layout_converter::convert(word);
    let conv_lower = converted.to_lowercase();
    if !conv_lower.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    if !conv_lower.chars().any(is_en_vowel) {
        return None;
    }

    let en_impossible = count_impossible_en_bigrams(&conv_lower);
    if en_impossible > 0 {
        return None;
    }

    let ru_has_vowel = lower.chars().any(is_ru_vowel);
    let ru_impossible = count_impossible_ru_bigrams(lower);
    let ru_score = score_ru(lower);
    let en_score = score_en(&conv_lower);

    if !ru_has_vowel && en_score >= 0 {
        return Some(layout_converter::convert(raw_word));
    }

    if ru_impossible >= 2 && en_score > ru_score {
        return Some(layout_converter::convert(raw_word));
    }

    if ru_impossible >= 1 && en_score >= ru_score + 2 {
        return Some(layout_converter::convert(raw_word));
    }

    None
}

fn has_unmistakable_ru_punct_key(lower: &str) -> bool {
    let chars: Vec<char> = lower.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let next_is_letter = chars.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic());
        let prev_is_letter = i > 0 && chars[i - 1].is_ascii_alphabetic();
        if matches!(c, '[' | ']' | ';' | '`') && (next_is_letter || prev_is_letter) {
            return true;
        }
        if c == '\'' && i == 0 && next_is_letter {
            return true;
        }
        if c == ',' && next_is_letter {
            return true;
        }
    }
    false
}

fn count_impossible_en_bigrams(s: &str) -> usize {
    let bytes = s.as_bytes();
    if bytes.len() < 2 {
        return 0;
    }
    let mut count = 0;
    for w in bytes.windows(2) {
        if w[0].is_ascii_alphabetic() && w[1].is_ascii_alphabetic() {
            let pair = std::str::from_utf8(w).unwrap_or("");
            if IMPOSSIBLE_EN_BIGRAMS.contains(&pair) {
                count += 1;
            }
        }
    }
    count
}

fn count_impossible_ru_bigrams(s: &str) -> usize {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() < 2 {
        return 0;
    }
    let mut count = 0;
    let mut buf = String::with_capacity(8);
    for (idx, w) in chars.windows(2).enumerate() {
        buf.clear();
        buf.push(w[0]);
        buf.push(w[1]);
        if idx == 0 && w[0] == 'э' && VALID_RU_START_E.contains(&buf.as_str()) {
            continue;
        }
        if IMPOSSIBLE_RU_BIGRAMS.contains(&buf.as_str()) {
            count += 1;
        }
    }
    count
}

fn has_impossible_ru_bigram(s: &str) -> bool {
    count_impossible_ru_bigrams(s) > 0
}

fn score_en(s: &str) -> i32 {
    let bytes = s.as_bytes();
    if bytes.len() < 2 {
        return 0;
    }
    let mut score = 0i32;
    for w in bytes.windows(2) {
        if w[0].is_ascii_alphabetic() && w[1].is_ascii_alphabetic() {
            let pair = std::str::from_utf8(w).unwrap_or("");
            if COMMON_EN_BIGRAMS.contains(&pair) {
                score += 2;
            } else if IMPOSSIBLE_EN_BIGRAMS.contains(&pair) {
                score -= 5;
            }
        }
    }
    score
}

fn score_ru(s: &str) -> i32 {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() < 2 {
        return 0;
    }
    let mut score = 0i32;
    let mut buf = String::with_capacity(8);
    for (idx, w) in chars.windows(2).enumerate() {
        buf.clear();
        buf.push(w[0]);
        buf.push(w[1]);
        if idx == 0 && w[0] == 'э' && VALID_RU_START_E.contains(&buf.as_str()) {
            score += 2;
            continue;
        }
        if COMMON_RU_BIGRAMS.contains(&buf.as_str()) {
            score += 2;
        } else if IMPOSSIBLE_RU_BIGRAMS.contains(&buf.as_str()) {
            score -= 5;
        }
    }
    score
}
