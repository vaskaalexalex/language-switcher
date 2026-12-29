use language_switcher::macos::cf::CFRange;
use language_switcher::services::{
    clipboard_history, diagnostics, frontmost_app, installer, logger, preferences, updater,
};
use language_switcher::services::preferences::{AutoReplaceRule, MenuBarStyle};
use language_switcher::text::auto_switch::should_auto_switch;
use language_switcher::text::case_and_translit::{
    fix_caps_word, invert_or_cycle_case, transliterate,
};
use language_switcher::text::layout_converter::convert;
use language_switcher::text::replacer::{
    AxWriteOutcome, ConversionSummary, PasteSelectionSource, ReplacementOutcome,
    SynthSelectionOutcome, TokenTarget, caret_position_after_replacement, classify_ax_write,
    clipboard_holds_field_text, compute_token_target, field_window,
    graphemes_to_shrink_to_last_token, is_genuine_selection_probe, log_snippet,
    paste_landed_in_changed_field, paste_selection_source, planned_replacement, replace_token,
    selection_token_target, should_retry_paste, snippet, synth_selection_outcome,
    synth_selection_steps, utf16_len,
};
use std::collections::{HashSet, VecDeque};
use std::fs;

fn expect_token(actual: Option<TokenTarget>, start: isize, length: isize, expected_snippet: &str) {
    assert_eq!(
        actual,
        Some(TokenTarget {
            start,
            length,
            snippet: expected_snippet.to_string(),
        })
    );
}

#[test]
fn empty_string_stays_empty() {
    assert_eq!(convert(""), "");
}

#[test]
fn english_letters_convert_to_russian() {
    assert_eq!(convert("qwerty"), "йцукен");
    assert_eq!(convert("QWERTY"), "ЙЦУКЕН");
    assert_eq!(convert("Hello"), "Руддщ");
}

#[test]
fn russian_letters_convert_to_english() {
    assert_eq!(convert("привет"), "ghbdtn");
    assert_eq!(convert("Привет"), "Ghbdtn");
}

#[test]
fn layout_punctuation_converts_for_english_input() {
    assert_eq!(convert("What."), "Црфе.");
    assert_eq!(convert("hello, world!"), "руддщ, цщкдв!");
    assert_eq!(convert("Test123"), "Еуые123");
}

#[test]
fn trailing_punctuation_is_preserved_for_english_input() {
    assert_eq!(convert("Ghbdtn."), "Привет.");
    assert_eq!(convert("Ghbdtn. "), "Привет. ");
    assert_eq!(convert("ghbdtn,"), "привет,");
    assert_eq!(convert("."), ".");
}

#[test]
fn leading_and_interior_punctuation_keys_still_convert() {
    assert_eq!(convert("[jhjij"), "хорошо");
    assert_eq!(convert("'nj"), "это");
    assert_eq!(convert(",sk"), "был");
    assert_eq!(convert("e,hfk"), "убрал");
}

#[test]
fn non_letter_symbols_stay_in_place() {
    assert_eq!(convert("ivan @#$^&?/ 123"), "шмфт @#$^&?/ 123");
    assert_eq!(convert("Иван @#$^&?/ 123"), "Bdfy @#$^&?/ 123");
}

#[test]
fn wrong_layout_word_with_comma() {
    assert_eq!(convert("e,hfk"), "убрал");
}

#[test]
fn mixed_script_word_keeps_correct_cyrillic() {
    assert_eq!(convert("e,рал"), "убрал");
}

#[test]
fn punctuation_and_digits_stay_in_place_for_russian_input() {
    assert_eq!(convert("Цена $100."), "Wtyf $100.");
    assert_eq!(convert("Привет, мир!"), "Ghbdtn, vbh!");
}

#[test]
fn russian_letters_can_map_to_physical_symbols() {
    assert_eq!(convert("бюэжхъё"), ",.';[]`");
    assert_eq!(convert("БЮЭЖХЪЁ"), "<>\":{}~");
    assert_eq!(convert("х"), "[");
    assert_eq!(convert("Х"), "{");
    assert_eq!(convert("ё"), "`");
    assert_eq!(convert("Ё"), "~");
}

#[test]
fn mixed_case_letters_convert() {
    assert_eq!(convert("aBcDe"), "фИсВу");
    assert_eq!(convert("АбВгД"), "F,DuL");
}

#[test]
fn whitespace_and_newlines_stay_in_place() {
    assert_eq!(convert("hi there\nagain"), "рш еруку\nфпфшт");
}

#[test]
fn full_lowercase_alphabet_round_trips() {
    let en = "qwertyuiopasdfghjklzxcvbnm";
    let ru = convert(en);
    assert_eq!(ru, "йцукенгшщзфывапролдячсмить");
    assert_eq!(convert(&ru), en);
}

#[test]
fn full_uppercase_alphabet_round_trips() {
    let en = "QWERTYUIOPASDFGHJKLZXCVBNM";
    let ru = convert(en);
    assert_eq!(ru, "ЙЦУКЕНГШЩЗФЫВАПРОЛДЯЧСМИТЬ");
    assert_eq!(convert(&ru), en);
}

#[test]
fn words_round_trip_en_ru_en() {
    for word in ["hello", "world", "ghbdtn", "swift", "keyboard"] {
        assert_eq!(convert(&convert(word)), word);
    }
}

#[test]
fn punctuation_keyed_letters_round_trip() {
    for word in ["e,hfk", "убрал"] {
        assert_eq!(convert(&convert(word)), word);
    }
    assert_eq!(convert("убрал"), "e,hfk");
}

#[test]
fn digits_and_spaces_are_preserved() {
    assert_eq!(convert("12345 67890"), "12345 67890");
    assert_eq!(convert("  "), "  ");
}

#[test]
fn single_letter_conversions() {
    assert_eq!(convert("f"), "а");
    assert_eq!(convert("а"), "f");
    assert_eq!(convert("q"), "й");
    assert_eq!(convert("й"), "q");
}

#[test]
fn non_convertible_characters_pass_through() {
    assert_eq!(convert("👍"), "👍");
    assert_eq!(convert("hi 👍 there"), "рш 👍 еруку");
}

#[test]
fn empty_or_whitespace_only_text_returns_none() {
    assert_eq!(compute_token_target("", None), None);
    assert_eq!(compute_token_target("   \n\t", None), None);
}

#[test]
fn token_at_end_of_text() {
    expect_token(compute_token_target("hello", Some(5)), 0, 5, "hello");
    expect_token(compute_token_target("hello world", Some(11)), 6, 5, "world");
}

#[test]
fn mid_word_caret_does_not_snap_to_end() {
    expect_token(compute_token_target("hello world", Some(3)), 0, 3, "hel");
    expect_token(compute_token_target("привет, мир", Some(7)), 0, 7, "привет,");
}

#[test]
fn caret_after_whitespace_selects_previous_token() {
    expect_token(compute_token_target("hello world", Some(6)), 0, 5, "hello");
    expect_token(compute_token_target("hello   ", Some(8)), 0, 5, "hello");
}

#[test]
fn missing_or_invalid_caret_falls_back_to_effective_end() {
    expect_token(compute_token_target("hello world", None), 6, 5, "world");
    expect_token(compute_token_target("hello world", Some(0)), 6, 5, "world");
    expect_token(compute_token_target("hello world", Some(99)), 6, 5, "world");
}

#[test]
fn multiline_text_uses_whitespace_boundaries() {
    expect_token(compute_token_target("foo\nbar", Some(7)), 4, 3, "bar");
}

#[test]
fn non_whitespace_punctuation_belongs_to_token() {
    expect_token(compute_token_target("(hello)", Some(7)), 0, 7, "(hello)");
}

#[test]
fn git_prefix_with_empty_word_returns_none() {
    assert_eq!(compute_token_target("main: ", Some(6)), None);
}

#[test]
fn git_prefix_with_word_at_end() {
    expect_token(compute_token_target("main: убрал", Some(11)), 6, 5, "убрал");
    expect_token(compute_token_target("main: e,рал", Some(11)), 6, 5, "e,рал");
}

#[test]
fn stale_ax_value_caret_beyond_text_falls_back_to_last_token() {
    expect_token(compute_token_target("k", Some(221)), 0, 1, "k");
}

#[test]
fn punctuated_word_with_trailing_space_is_not_skipped() {
    expect_token(compute_token_target("hello, ", Some(7)), 0, 6, "hello,");
    expect_token(compute_token_target("привет; ", Some(8)), 0, 7, "привет;");
    expect_token(compute_token_target("code) ", Some(6)), 0, 5, "code)");
}

#[test]
fn trailing_whitespace_span_matches_in_caret_span() {
    let trailing = compute_token_target("world, ", Some(7));
    let in_caret = compute_token_target("world, ", Some(6));
    assert_eq!(trailing, in_caret);
    assert_eq!(trailing.unwrap().snippet, "world,");
}

#[test]
fn git_prefix_with_trailing_space_still_returns_none() {
    assert_eq!(compute_token_target("main: ", Some(6)), None);
    assert_eq!(compute_token_target("feat/x: ", Some(8)), None);
}

#[test]
fn punctuation_only_word_with_trailing_space_returns_none() {
    assert_eq!(compute_token_target("... ", Some(4)), None);
    assert_eq!(compute_token_target("?! ", Some(3)), None);
}

#[test]
fn multiple_trailing_spaces_after_punctuated_word() {
    expect_token(compute_token_target("hello,   ", Some(9)), 0, 6, "hello,");
}

#[test]
fn tab_and_newline_are_word_boundaries() {
    expect_token(compute_token_target("foo\tbar", Some(7)), 4, 3, "bar");
    expect_token(compute_token_target("foo\n\nbar", Some(8)), 5, 3, "bar");
}

#[test]
fn leading_whitespace_does_not_shift_token() {
    expect_token(compute_token_target("   hello", Some(8)), 3, 5, "hello");
}

#[test]
fn digit_only_word_with_trailing_space_returns_none() {
    assert_eq!(compute_token_target("123 ", Some(4)), None);
}

#[test]
fn in_caret_branch_still_returns_prefix_marker() {
    expect_token(compute_token_target("main:", Some(5)), 0, 5, "main:");
}

#[test]
fn replace_token_and_snippet_tests() {
    assert_eq!(replace_token("main: e,рал", 6, 5, "убрал"), "main: убрал");
    assert_eq!(snippet("main: e,рал", 6, 5).as_deref(), Some("e,рал"));
    assert_eq!(replace_token("hello", 10, 1, "x"), "hello");

    let t = selection_token_target(Some("hello world"), CFRange::new(0, 5), "hello");
    expect_token(t, 0, 5, "hello");
    assert_eq!(replace_token("hello world", 0, 5, "руддщ"), "руддщ world");

    let mid = selection_token_target(Some("one two three"), CFRange::new(4, 3), "two");
    expect_token(mid, 4, 3, "two");

    let fallback = selection_token_target(Some("ab"), CFRange::new(0, 3), "xyz");
    expect_token(fallback, 0, 3, "xyz");

    assert_eq!(caret_position_after_replacement(6, "убрал"), 11);
    assert_eq!(caret_position_after_replacement(0, "hello"), 5);
    assert_eq!(caret_position_after_replacement(0, "привет"), 6);
}

#[test]
fn surrogate_pair_and_combining_sequence_safety() {
    assert_eq!(utf16_len("a👍b"), 4);
    assert_eq!(snippet("a👍b", 1, 1), None);
    assert_eq!(snippet("a👍b", 2, 1), None);
    assert_eq!(snippet("a👍b", 1, 2).as_deref(), Some("👍"));
    assert_eq!(snippet("a👍b", 0, 1).as_deref(), Some("a"));

    assert_eq!(replace_token("a👍b", 1, 1, "X"), "a👍b");
    assert_eq!(replace_token("a👍b", 1, 2, "X"), "aXb");

    assert_eq!(snippet("hi", 0, 5), None);
    assert_eq!(snippet("hi", -1, 1), None);
    assert_eq!(snippet("hi", 1, 0), None);

    assert_eq!(replace_token("abc def ghi", 0, 3, "X"), "X def ghi");
    assert_eq!(replace_token("abc def ghi", 4, 3, "X"), "abc X ghi");
    assert_eq!(replace_token("abc def ghi", 8, 3, "X"), "abc def X");

    let s = "e\u{0301}b";
    assert_eq!(utf16_len(s), 3);
    assert_eq!(replace_token(s, 1, 1, "X"), s);
    assert_eq!(snippet(s, 1, 1), None);
    assert_eq!(snippet(s, 0, 2).as_deref(), Some("e\u{0301}"));
}

#[test]
fn planned_replacement_tests() {
    assert_eq!(
        planned_replacement("main: e,рал", 6, 5, "убрал").as_deref(),
        Some("main: убрал")
    );
    assert_eq!(planned_replacement("123 456", 0, 3, "123"), None);
    assert_eq!(planned_replacement("a👍b", 1, 1, "X"), None);
    assert_eq!(planned_replacement("hi", 10, 1, "x"), None);
}

#[test]
fn classify_ax_write_tests() {
    assert_eq!(
        classify_ax_write(Some("main: e,рал"), Some("main: убрал"), Some("main: убрал")),
        AxWriteOutcome::Applied
    );
    assert_eq!(
        classify_ax_write(None, Some("убрал"), Some("убрал")),
        AxWriteOutcome::Applied
    );
    assert_eq!(
        classify_ax_write(Some("e,рал"), Some("e,рал"), Some("убрал")),
        AxWriteOutcome::NotApplied
    );
    assert_eq!(
        classify_ax_write(Some("e,рал"), Some("убралX"), Some("убрал")),
        AxWriteOutcome::Ambiguous
    );
    assert_eq!(
        classify_ax_write(None, Some("something"), Some("убрал")),
        AxWriteOutcome::NotApplied
    );
    assert_eq!(
        classify_ax_write(Some("e,рал"), None, Some("убрал")),
        AxWriteOutcome::NotApplied
    );
    assert_eq!(
        classify_ax_write(Some("a"), Some("b"), None),
        AxWriteOutcome::NotApplied
    );
}

#[test]
fn synth_selection_steps_tests() {
    assert_eq!(synth_selection_steps("hello"), 5);
    assert_eq!(synth_selection_steps(""), 0);
    assert_eq!(synth_selection_steps("убрал"), 5);
    assert_eq!(synth_selection_steps("привет,"), 7);
    assert_eq!(utf16_len("👍"), 2);
    assert_eq!(synth_selection_steps("👍"), 1);
    let decomposed = "e\u{0301}";
    assert_eq!(utf16_len(decomposed), 2);
    assert_eq!(synth_selection_steps(decomposed), 1);
    assert_eq!(synth_selection_steps("caf\u{0301}e"), 4);
    assert_eq!(utf16_len("🇷🇺"), 4);
    assert_eq!(synth_selection_steps("🇷🇺"), 1);
}

#[test]
fn genuine_selection_probe_tests() {
    assert!(is_genuine_selection_probe("у2у"));
    assert!(is_genuine_selection_probe("Добавил у2у"));
    assert!(is_genuine_selection_probe("у2у "));
    assert!(!is_genuine_selection_probe("Добавил у2у\n"));
    assert!(!is_genuine_selection_probe("kit \r\n"));
    assert!(!is_genuine_selection_probe("\n"));
    assert!(!is_genuine_selection_probe(""));
    assert!(!is_genuine_selection_probe("   "));
    assert!(!is_genuine_selection_probe("\t"));
}

#[test]
fn clipboard_and_paste_selection_source_tests() {
    let livelib = "туц\nПодробнее на livelib.ru:\nhttps://www.livelib.ru/selection/10353-novye-strannyenew-weird";
    assert!(!clipboard_holds_field_text(livelib, "туц "));
    assert!(!clipboard_holds_field_text(
        "\nПодробнее на livelib.ru:\nhttps://www.livelib.ru/selection/10353",
        "туц "
    ));
    assert!(clipboard_holds_field_text("туц", "туц "));
    assert!(clipboard_holds_field_text("world", "hello world"));
    assert!(clipboard_holds_field_text("hello world", "hello world"));
    assert!(clipboard_holds_field_text("foo\r\nbar", "foo\nbar baz"));
    assert!(clipboard_holds_field_text("foo\rbar", "foo\nbar"));
    assert!(clipboard_holds_field_text("туц", ""));
    assert!(clipboard_holds_field_text("", "туц "));

    assert_eq!(
        paste_selection_source(livelib, Some("туц "), Some("туц"), false),
        PasteSelectionSource::AxSlice("туц".to_string())
    );
    assert_eq!(
        paste_selection_source("туц", Some("туц "), Some("туц"), false),
        PasteSelectionSource::Clipboard
    );
    assert_eq!(
        paste_selection_source("ghbdtn", Some("$ ls\ntotal 0\n$ "), None, true),
        PasteSelectionSource::Clipboard
    );
    assert_eq!(
        paste_selection_source(livelib, None, None, false),
        PasteSelectionSource::Clipboard
    );
    assert_eq!(
        paste_selection_source("", Some("туц "), Some("туц"), false),
        PasteSelectionSource::Refuse
    );
    assert_eq!(
        paste_selection_source("Подробнее на livelib.ru", Some("туц "), Some("туц"), false),
        PasteSelectionSource::Refuse
    );
    assert_eq!(
        paste_selection_source(livelib, Some("туц "), None, false),
        PasteSelectionSource::Refuse
    );
}

#[test]
fn synth_selection_outcome_and_retry_tests() {
    assert_eq!(
        synth_selection_outcome(Some(CFRange::new(0, 0)), 0, 3),
        SynthSelectionOutcome::NoSelection
    );
    assert_eq!(
        synth_selection_outcome(Some(CFRange::new(1, 3)), 0, 3),
        SynthSelectionOutcome::Mismatched
    );
    assert_eq!(
        synth_selection_outcome(None, 0, 3),
        SynthSelectionOutcome::NoSelection
    );
    assert_eq!(
        synth_selection_outcome(Some(CFRange::new(0, 3)), 0, 3),
        SynthSelectionOutcome::MatchesTarget
    );
    assert_eq!(
        synth_selection_outcome(Some(CFRange::new(6, 5)), 6, 5),
        SynthSelectionOutcome::MatchesTarget
    );
    assert_eq!(
        synth_selection_outcome(Some(CFRange::new(7, 0)), 0, 3),
        SynthSelectionOutcome::NoSelection
    );

    assert!(should_retry_paste(false, true));
    assert!(!should_retry_paste(false, false));
    assert!(!should_retry_paste(true, true));
    assert!(!should_retry_paste(true, false));

    assert!(paste_landed_in_changed_field(
        Some("ghbdtn"),
        "привет мир",
        "привет",
        "привет"
    ));
    assert!(!paste_landed_in_changed_field(
        Some("ghbdtn"),
        "ghbdtn",
        "привет",
        "привет"
    ));
    assert!(!paste_landed_in_changed_field(
        Some("ghbdtn"),
        "ghbdtnx",
        "привет",
        "привет"
    ));
}

#[test]
fn graphemes_to_shrink_and_log_helpers_tests() {
    assert_eq!(graphemes_to_shrink_to_last_token("ew|\" rjhjxt"), 5);
    assert_eq!(graphemes_to_shrink_to_last_token("foo bar"), 4);
    assert_eq!(graphemes_to_shrink_to_last_token("a  b"), 3);
    assert_eq!(graphemes_to_shrink_to_last_token("rjhjxt"), 0);
    assert_eq!(graphemes_to_shrink_to_last_token(""), 0);
    assert_eq!(graphemes_to_shrink_to_last_token("abrc "), 0);
    assert_eq!(graphemes_to_shrink_to_last_token("   "), 0);
    assert_eq!(graphemes_to_shrink_to_last_token("foo\n"), 0);
    assert_eq!(graphemes_to_shrink_to_last_token("👍🏽 bar"), 2);
    assert_eq!(graphemes_to_shrink_to_last_token("привет мир"), 7);

    assert_eq!(log_snippet(Some("О2ндфл2ylak"), 120), "\"О2ндфл2ylak\"");
    assert_eq!(log_snippet(Some(""), 120), "\"\"");
    assert_eq!(log_snippet(None, 120), "nil");
    let long = "я".repeat(400);
    assert_eq!(log_snippet(Some(&long), 10), "\"яяяяяяяяяя…\"");
}

#[test]
fn field_window_and_summary_tests() {
    let field = "Отправляю Вам справку 2ylak";
    assert_eq!(
        field_window(Some(field), Some(27), 40),
        "\"Отправляю Вам справку 2ylak|\""
    );
    assert_eq!(
        field_window(Some(field), Some(22), 6),
        "\"…равку |2ylak\""
    );
    assert_eq!(
        field_window(Some(field), Some(27), 10),
        "\"…авку 2ylak|\""
    );
    assert_eq!(
        field_window(Some("О2ндфл2ylak"), None, 40),
        "\"О2ндфл2ylak|\""
    );
    assert_eq!(field_window(Some("hi 👍 there"), Some(4), 3), "\"hi |👍 …\"");
    assert_eq!(field_window(Some("hi 👍 there"), Some(5), 3), "\"… 👍| th…\"");
    assert_eq!(field_window(Some("e\u{0301}xy"), Some(1), 2), "\"|e\\u{301}…\"");
    assert_eq!(field_window(Some("abc"), Some(99), 40), "\"abc|\"");
    assert_eq!(field_window(Some("abc"), Some(-5), 40), "\"|abc\"");
    assert_eq!(field_window(Some(""), Some(0), 40), "\"\"");
    assert_eq!(field_window(None, Some(3), 40), "nil");

    let summary = ConversionSummary {
        app: "org.mozilla.firefox".to_string(),
        rich_text: true,
        role: "AXTextArea".to_string(),
        original: "2ylak".to_string(),
        converted: "2ндфл".to_string(),
        via: "pipeline-paste".to_string(),
        paste_path: true,
        outcome: ReplacementOutcome::Assumed,
        planned: "no".to_string(),
        post: "\"О2ндфл2ylak|\"".to_string(),
        ..ConversionSummary::default()
    };
    assert_eq!(
        summary.line(),
        "SUMMARY app=org.mozilla.firefox electron=false forcePaste=false richText=true role=AXTextArea valueSettable=false selection=false \"2ylak\" -> \"2ндфл\" via=pipeline-paste pastePath=true ok=assumed planned=no post=\"О2ндфл2ylak|\""
    );
    assert!(summary.line().contains("ok=assumed"));
    assert!(!summary.line().contains("ok=true"));
}

#[test]
fn preferences_hostile_terminals_tests() {
    let empty = preferences::ensuring_hostile_terminals(&[]);
    assert!(empty.contains(&"dev.warp.Warp-Stable".to_string()));
    assert!(empty.contains(&"dev.warp.Warp-Beta".to_string()));

    let merged = preferences::ensuring_hostile_terminals(&[
        "com.apple.Terminal".to_string(),
        "com.googlecode.iterm2".to_string(),
    ]);
    assert!(merged.contains(&"com.apple.Terminal".to_string()));
    assert!(merged.contains(&"com.googlecode.iterm2".to_string()));
    assert!(merged.contains(&"dev.warp.Warp-Stable".to_string()));
    let mut sorted = merged.clone();
    sorted.sort();
    assert_eq!(merged, sorted);

    let twice = preferences::ensuring_hostile_terminals(&empty);
    assert_eq!(empty, twice);
    let uniq: HashSet<_> = twice.iter().collect();
    assert_eq!(uniq.len(), twice.len());
}

#[test]
fn frontmost_app_detection_tests() {
    let root = std::env::temp_dir().join(format!("ls-test-{}.app", std::process::id()));
    let frameworks = root.join("Contents").join("Frameworks");
    fs::create_dir_all(&frameworks).unwrap();
    assert!(!frontmost_app::is_electron_bundle(&root));
    fs::create_dir_all(frameworks.join("Electron Framework.framework")).unwrap();
    assert!(frontmost_app::is_electron_bundle(&root));
    let _ = fs::remove_dir_all(&root);

    assert!(frontmost_app::is_force_paste_bundle_id("dev.warp.Warp-Stable"));
    assert!(frontmost_app::is_force_paste_bundle_id("com.mitchellh.ghostty"));
    assert!(!frontmost_app::is_force_paste_bundle_id("com.microsoft.VSCode"));
    assert!(!frontmost_app::is_force_paste_bundle_id("com.apple.TextEdit"));
}

#[test]
fn diagnostics_last_conversations_tests() {
    let make_log = |n: usize| -> String {
        let mut out = vec![
            "=== launching (pid=1) ===".to_string(),
            "Event tap created".to_string(),
        ];
        for i in 1..=n {
            out.push("Option up: fire=false".to_string());
            out.push(format!("Trigger fired (frontmost=app{i})"));
            out.push(format!("Converting: \"src{i}\" -> \"dst{i}\""));
            out.push(format!("SUMMARY app=app{i} \"src{i}\" -> \"dst{i}\" ok=true"));
        }
        out.join("\n")
    };

    let log8 = make_log(8);
    let recent = diagnostics::last_conversations(&log8, 5);
    for dropped in 1..=3 {
        assert!(!recent.contains(&format!("frontmost=app{dropped}")));
    }
    for kept in 4..=8 {
        assert!(recent.contains(&format!("Trigger fired (frontmost=app{kept})")));
        assert!(recent.contains(&format!("SUMMARY app=app{kept}")));
    }
    assert!(recent.starts_with("Trigger fired (frontmost=app4)"));

    let log3 = make_log(3);
    let recent3 = diagnostics::last_conversations(&log3, 5);
    assert_eq!(recent3, log3);
    assert!(recent3.contains("=== launching"));

    let log5 = make_log(5);
    assert_eq!(diagnostics::last_conversations(&log5, 5), log5);

    let no_conv = "=== launching ===\nEvent tap created\nOption up: fire=false";
    assert_eq!(diagnostics::last_conversations(no_conv, 5), no_conv);
    assert_eq!(diagnostics::last_conversations(&log3, 0), "");
}

#[test]
fn log_trim_tests() {
    let data = b"line1\nline2\n";
    assert_eq!(logger::trimmed_tail(data, 1000), data);

    let data2 = b"aaaa\nbbbb\ncccc\ndddd\n";
    let kept = logger::trimmed_tail(data2, 12);
    let text = String::from_utf8(kept).unwrap();
    assert!(!text.contains("aaaa"));
    assert!(text.ends_with("dddd\n"));
    for line in text.lines() {
        assert!(["aaaa", "bbbb", "cccc", "dddd"].contains(&line));
    }

    let data3 = b"old\nrecent\n";
    assert_eq!(logger::trimmed_tail(data3, 7), b"recent\n");
}

#[test]
fn updater_and_installer_helpers_tests() {
    assert!(updater::is_newer_version("1.0.0", "2.0.0"));
    assert!(updater::is_newer_version("2.0.0", "2.0.1"));
    assert!(updater::is_newer_version("2.0.0", "v2.1.0"));
    assert!(!updater::is_newer_version("2.0.0", "2.0.0"));
    assert!(!updater::is_newer_version("2.1.0", "2.0.9"));

    assert_eq!(
        installer::volume_prefix("/Volumes/LanguageSwitcher 2.0.0/LanguageSwitcher.app"),
        Some("/Volumes/LanguageSwitcher 2.0.0".to_string())
    );
    assert_eq!(installer::volume_prefix("/Applications/LanguageSwitcher.app"), None);
}

#[test]
fn fix_caps_word_tests() {
    assert_eq!(fix_caps_word("пРИВЕТ").as_deref(), Some("Привет"));
    assert_eq!(fix_caps_word("hELLO").as_deref(), Some("Hello"));
    assert_eq!(fix_caps_word("ПРивет").as_deref(), Some("Привет"));
    assert_eq!(fix_caps_word("HEllo").as_deref(), Some("Hello"));
    assert_eq!(fix_caps_word("Привет"), None);
    assert_eq!(fix_caps_word("привет"), None);
    assert_eq!(fix_caps_word("HTTP"), None);
    assert_eq!(fix_caps_word("iPhone"), None);
    assert_eq!(fix_caps_word("macOS"), None);
    assert_eq!(fix_caps_word("a"), None);
}

#[test]
fn invert_or_cycle_case_tests() {
    assert_eq!(invert_or_cycle_case("пРИВЕТ"), "Привет");
    assert_eq!(invert_or_cycle_case("ПРивет"), "Привет");
    assert_eq!(invert_or_cycle_case("ПРИВЕТ"), "привет");
    assert_eq!(invert_or_cycle_case("привет"), "ПРИВЕТ");
    assert_eq!(invert_or_cycle_case("Привет"), "привет");
    assert_eq!(invert_or_cycle_case("HELLO"), "hello");
    assert_eq!(invert_or_cycle_case("hello"), "HELLO");
    assert_eq!(invert_or_cycle_case("aBcD"), "AbCd");
    assert_eq!(invert_or_cycle_case(""), "");
}

#[test]
fn transliterate_bidirectional_tests() {
    assert_eq!(transliterate("привет"), "privet");
    assert_eq!(transliterate("Привет"), "Privet");
    assert_eq!(transliterate("ПРИВЕТ"), "PRIVET");
    assert_eq!(transliterate("хорошо"), "khorosho");
    assert_eq!(transliterate("Щука"), "Shchuka");
    assert_eq!(transliterate("ЩУКА"), "SHCHUKA");
    assert_eq!(transliterate("ёлка"), "yolka");
    assert_eq!(transliterate("privet"), "привет");
    assert_eq!(transliterate("Privet"), "Привет");
    assert_eq!(transliterate("shchuka"), "щука");
    assert_eq!(transliterate("khorosho"), "хорошо");
    assert_eq!(transliterate("zhizn"), "жизн");
}

#[test]
fn auto_switch_detects_wrong_layout_en_to_ru() {
    let cases = [
        ("ghbdtn", "привет"),
        ("rfr", "как"),
        ("xnj", "что"),
        ("gjxtve", "почему"),
        ("[jhjij", "хорошо"),
        ("e,hfk", "убрал"),
        ("'nj", "это"),
        ("cgfcb,j", "спасибо"),
        ("lj,hsq", "добрый"),
        ("pltcm", "здесь"),
        ("vtyz", "меня"),
        ("nhtlf", "треда"),
        ("rjhjxt", "короче"),
        ("gjghfdb", "поправи"),
        (",sk", "был"),
        ("yf", "на"),
        ("lf", "да"),
        ("gj", "по"),
        ("e,рал", "убрал"),
        ("Ghbdtn.", "Привет."),
    ];
    for (input, expected) in cases {
        assert_eq!(
            should_auto_switch(input, &[]).as_deref(),
            Some(expected),
            "expected {input:?} -> {expected:?}"
        );
    }
}

#[test]
fn auto_switch_detects_wrong_layout_ru_to_en() {
    let cases = [
        ("руддщ", "hello"),
        ("цщкдв", "world"),
        ("дшму", "live"),
        ("акщь", "from"),
        ("шмфт", "ivan"),
        ("ыгзз", "supp"),
        ("сдфгву", "claude"),
        ("знерщт", "python"),
        ("пше", "git"),
        ("яшп", "zig"),
    ];
    for (input, expected) in cases {
        assert_eq!(
            should_auto_switch(input, &[]).as_deref(),
            Some(expected),
            "expected {input:?} -> {expected:?}"
        );
    }
}

#[test]
fn auto_switch_does_not_false_positive_on_real_words() {
    let english = [
        "hello", "world", "switch", "rust", "cargo", "async", "await", "println", "format",
        "struct", "github", "commit", "merge", "branch", "deploy", "staging", "config", "build",
        "debug", "release", "string", "option", "result", "thread", "mutex", "clipboard",
        "window", "button", "settings", "update", "check", "don't", "it's", "can't", "we're",
        "https://example.com", "user@mail.com", "v2.0.0", "src/main.rs", "foo.ts", "TODO", "HTTP",
        "JSON", "API", "SQL", "SSH", "JWT", "PR", "MR", "QA", "OK", "UI", "in", "on", "to", "of",
        "at", "is", "it", "do", "go", "no", "so", "we", "he", "me", "by", "my", "up", "us", "or",
        "as", "if", "an", "am", "be", "the", "and", "for", "with", "that", "this", "from", "have",
        "will", "your", "more", "when", "make", "like", "time", "just", "know", "take", "into",
        "year", "good", "some", "could", "them", "other", "than", "then", "now", "look", "only",
        "come", "over", "think", "also", "back", "after", "work", "first", "well", "even", "want",
        "segment", "algorithm", "keyboard", "markdown", "exchange", "cycle", "oxygen", "puzzle",
        "edge", "budget", "widget", "watch", "patch", "submit", "obvious", "husband", "tuesday",
        "breakdown", "background", "breakfast", "bookmark", "desktop", "crowd", "awkward",
        "growth", "maybe", "hybrid", "exhibit", "exhaust", "everyday", "hydro", "faithful",
        "technology", "months", "paths", "advance", "advice", "admin", "admit", "midnight",
        "little", "between", "network", "software", "input", "invite", "convert", "platform",
        "statement", "partner", "witness", "three", "through", "chrome",
    ];
    for word in english {
        assert_eq!(
            should_auto_switch(word, &[]),
            None,
            "false positive on English word {word:?}"
        );
    }

    let russian = [
        "привет", "мир", "хорошо", "спасибо", "пожалуйста", "сегодня", "завтра", "работать",
        "проверить", "обновить", "настройки", "перевести", "раскладка", "клавиатура", "сообщение",
        "задача", "релиз", "ветка", "мерж", "стейдж", "прод", "рука", "мука", "время", "деньги",
        "люди", "место", "дело", "слово", "дом", "год", "раз", "два", "три", "что", "как", "где",
        "когда", "почему", "если", "или", "для", "при", "про", "без", "под", "над", "вот", "так",
        "тут", "там", "уже", "ещё", "все", "всё", "это", "быть", "может", "нужно", "можно",
        "экран", "элемент", "этап", "эфир", "быстро", "удобно", "просто", "сделать", "потом",
        "после", "перед", "между", "через", "очень", "только", "сейчас", "теперь", "всегда",
    ];
    for word in russian {
        assert_eq!(
            should_auto_switch(word, &[]),
            None,
            "false positive on Russian word {word:?}"
        );
    }
}

#[test]
fn auto_switch_respects_user_exceptions() {
    let exc = vec!["ghbdtn".to_string(), "руддщ".to_string()];
    assert_eq!(should_auto_switch("ghbdtn", &exc), None);
    assert_eq!(should_auto_switch("GHBDTN", &exc), None);
    assert_eq!(should_auto_switch("руддщ", &exc), None);
}

#[test]
fn auto_replace_and_menu_bar_style_defaults_tests() {
    assert_eq!(MenuBarStyle::from_str(""), MenuBarStyle::Icon);
    assert_eq!(MenuBarStyle::from_str("icon"), MenuBarStyle::Icon);
    assert_eq!(MenuBarStyle::from_str("text"), MenuBarStyle::Text);
    assert_eq!(MenuBarStyle::from_str("flag"), MenuBarStyle::Flag);

    let rules = vec![
        AutoReplaceRule {
            trigger: "спс".to_string(),
            replacement: "Спасибо!".to_string(),
        },
        AutoReplaceRule {
            trigger: "дд".to_string(),
            replacement: "Добрый день!".to_string(),
        },
    ];
    let encoded = preferences::encode_auto_replace_rules(&rules);
    let decoded = preferences::decode_auto_replace_rules(&encoded);
    assert_eq!(decoded, rules);
}

#[test]
fn clipboard_history_deduplication_and_preview_tests() {
    let mut items = VecDeque::new();
    clipboard_history::record_into(&mut items, "first".to_string());
    clipboard_history::record_into(&mut items, "second".to_string());
    clipboard_history::record_into(&mut items, "first".to_string());
    clipboard_history::record_into(&mut items, "   ".to_string());
    assert_eq!(
        items.into_iter().collect::<Vec<_>>(),
        vec!["first".to_string(), "second".to_string()]
    );

    assert_eq!(clipboard_history::preview_label("line1\nline2\tval"), "line1 line2 val");
    let long = "a".repeat(60);
    assert_eq!(clipboard_history::preview_label(&long).chars().count(), 46);
}
