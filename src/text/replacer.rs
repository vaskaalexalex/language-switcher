use crate::macos::appkit::{self, FrontmostAppInfo, SavedPasteboardItem};
use crate::macos::ax;
use crate::macos::cf::{CFRange, CfOwned};
use crate::macos::objc::AutoreleasePool;
use crate::services::{frontmost_app, input_source, logger, preferences, sound};
use crate::text::{case_and_translit, keyboard_synth, layout_converter};
use crate::ui::hud;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};
use unicode_segmentation::UnicodeSegmentation;

static BUSY: AtomicBool = AtomicBool::new(false);

pub fn is_busy() -> bool {
    BUSY.load(Ordering::Acquire)
}

#[derive(Clone, Debug)]
struct LastAutoSwitch {
    original: String,
    converted: String,
    at: Instant,
}

struct AutoSwitchMemory {
    last: Option<LastAutoSwitch>,
    session_exceptions: HashSet<String>,
}

fn auto_memory() -> &'static Mutex<AutoSwitchMemory> {
    static MEM: OnceLock<Mutex<AutoSwitchMemory>> = OnceLock::new();
    MEM.get_or_init(|| {
        Mutex::new(AutoSwitchMemory {
            last: None,
            session_exceptions: HashSet::new(),
        })
    })
}

pub fn has_recent_auto_switch() -> bool {
    auto_memory()
        .lock()
        .ok()
        .and_then(|g| g.last.as_ref().map(|l| l.at.elapsed() < Duration::from_secs(3)))
        .unwrap_or(false)
}

pub fn extend_with_session_exceptions(out: &mut Vec<String>) {
    if let Ok(guard) = auto_memory().lock() {
        for word in &guard.session_exceptions {
            out.push(word.clone());
        }
    }
}

#[derive(Clone, Debug)]
pub enum ConversionMode {
    Layout,
    LayoutLine,
    InvertCase,
    Transliterate,
    ConvertClipboard,
    AutoReplace {
        original: String,
        replacement: String,
        switch_layout: bool,
        record_undo: bool,
    },
    UndoLastAutoSwitch,
}

struct ConversionJob {
    frontmost: FrontmostAppInfo,
    mode: ConversionMode,
}

struct BusyGuard;

impl Drop for BusyGuard {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

struct PasteboardSession {
    saved: Option<Vec<SavedPasteboardItem>>,
}

impl PasteboardSession {
    fn new() -> Self {
        Self { saved: None }
    }

    fn ensure_saved(&mut self) {
        if self.saved.is_none() {
            self.saved = Some(appkit::save_pasteboard());
        }
    }
}

impl Drop for PasteboardSession {
    fn drop(&mut self) {
        if let Some(items) = self.saved.take() {
            appkit::restore_pasteboard(&items);
        }
    }
}

fn worker_tx() -> &'static Sender<ConversionJob> {
    static TX: OnceLock<Sender<ConversionJob>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<ConversionJob>();
        let _ = thread::Builder::new()
            .name("ls-replacer".to_string())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    let _busy = BusyGuard;
                    let _pool = AutoreleasePool::new();
                    match job.mode {
                        ConversionMode::Layout => run_conversion(job.frontmost, TextTransform::Layout),
                        ConversionMode::InvertCase => {
                            run_conversion(job.frontmost, TextTransform::InvertCase)
                        }
                        ConversionMode::Transliterate => {
                            run_conversion(job.frontmost, TextTransform::Transliterate)
                        }
                        ConversionMode::LayoutLine => run_line_conversion(job.frontmost),
                        ConversionMode::ConvertClipboard => run_clipboard_conversion(),
                        ConversionMode::AutoReplace {
                            original,
                            replacement,
                            switch_layout,
                            record_undo,
                        } => run_auto_replace(
                            job.frontmost,
                            &original,
                            &replacement,
                            switch_layout,
                            record_undo,
                        ),
                        ConversionMode::UndoLastAutoSwitch => run_undo_auto_switch(job.frontmost),
                    }
                }
            });
        tx
    })
}

pub fn convert_current_text_or_last_word(frontmost: FrontmostAppInfo) {
    dispatch_job(frontmost, ConversionMode::Layout);
}

pub fn dispatch_job(frontmost: FrontmostAppInfo, mode: ConversionMode) {
    if BUSY.swap(true, Ordering::AcqRel) {
        logger::info("Busy, ignoring trigger");
        return;
    }
    if worker_tx().send(ConversionJob { frontmost, mode }).is_err() {
        BUSY.store(false, Ordering::Release);
    }
}

#[derive(Clone, Copy)]
enum TextTransform {
    Layout,
    InvertCase,
    Transliterate,
}

impl TextTransform {
    fn apply(self, input: &str) -> String {
        match self {
            Self::Layout => layout_converter::convert(input),
            Self::InvertCase => case_and_translit::invert_or_cycle_case(input),
            Self::Transliterate => case_and_translit::transliterate(input),
        }
    }

    fn switches_layout(self) -> bool {
        matches!(self, Self::Layout)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenTarget {
    pub start: isize,
    pub length: isize,
    pub snippet: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplacementOutcome {
    Verified,
    Assumed,
    Failed,
    Empty,
    Skipped,
}

impl ReplacementOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Assumed => "assumed",
            Self::Failed => "failed",
            Self::Empty => "empty",
            Self::Skipped => "skipped",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ConversionSummary {
    pub app: String,
    pub electron: bool,
    pub force_paste: bool,
    pub rich_text: bool,
    pub role: String,
    pub value_settable: bool,
    pub selection: bool,
    pub original: String,
    pub converted: String,
    pub via: String,
    pub paste_path: bool,
    pub outcome: ReplacementOutcome,
    pub planned: String,
    pub post: String,
}

impl Default for ConversionSummary {
    fn default() -> Self {
        Self {
            app: "nil".to_string(),
            electron: false,
            force_paste: false,
            rich_text: false,
            role: "nil".to_string(),
            value_settable: false,
            selection: false,
            original: String::new(),
            converted: String::new(),
            via: "none".to_string(),
            paste_path: false,
            outcome: ReplacementOutcome::Failed,
            planned: "unknown".to_string(),
            post: "nil".to_string(),
        }
    }
}

impl ConversionSummary {
    pub fn line(&self) -> String {
        format!(
            "SUMMARY app={} electron={} forcePaste={} richText={} role={} valueSettable={} selection={} {:?} -> {:?} via={} pastePath={} ok={} planned={} post={}",
            self.app,
            self.electron,
            self.force_paste,
            self.rich_text,
            self.role,
            self.value_settable,
            self.selection,
            self.original,
            self.converted,
            self.via,
            self.paste_path,
            self.outcome.as_str(),
            self.planned,
            self.post,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxWriteOutcome {
    Applied,
    NotApplied,
    Ambiguous,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasteSelectionSource {
    Clipboard,
    AxSlice(String),
    Refuse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SynthSelectionOutcome {
    MatchesTarget,
    NoSelection,
    Mismatched,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SelectionState {
    Unknown,
    AxNative,
    Synth,
}

impl SelectionState {
    fn needs_synthetic_selection(self) -> bool {
        matches!(self, Self::Unknown)
    }
}

enum SynthVerifyResult {
    Matched,
    Mismatch(String),
    Empty,
}

fn run_conversion(frontmost: FrontmostAppInfo, transform: TextTransform) {
    let started = Instant::now();
    let app_id = frontmost
        .bundle_id
        .clone()
        .unwrap_or_else(|| "nil".to_string());
    logger::info(&format!("Trigger fired (frontmost={app_id})"));

    let element = ax::focused_element();
    if element.is_none() {
        logger::info("No focused AX element");
    }

    let is_electron = frontmost_app::is_electron(&frontmost);
    let is_force_paste = frontmost_app::is_force_paste(&frontmost);
    let is_browser = frontmost_app::is_browser(&frontmost);

    let snapshot = element.as_ref().map(ax::read_field_snapshot);
    let role = snapshot
        .as_ref()
        .and_then(|s| s.role.clone())
        .unwrap_or_else(|| "nil".to_string());
    let subrole = snapshot.as_ref().and_then(|s| s.subrole.clone());

    if ax::is_secure_subrole(subrole.as_deref()) {
        logger::info("Secure field, skipping");
        let summary = ConversionSummary {
            app: app_id,
            electron: is_electron,
            force_paste: is_force_paste,
            role,
            outcome: ReplacementOutcome::Skipped,
            ..ConversionSummary::default()
        };
        logger::info(&summary.line());
        appkit::beep();
        return;
    }

    let is_rich_text = element
        .as_ref()
        .is_some_and(|el| !is_force_paste && ax::supports_attributed_text(el));
    let uses_paste_pipeline = is_electron || is_force_paste || is_rich_text;
    let value_settable = element.as_ref().is_some_and(ax::is_value_settable);

    let mut summary = ConversionSummary {
        app: app_id.clone(),
        electron: is_electron,
        force_paste: is_force_paste,
        rich_text: is_rich_text,
        role,
        value_settable,
        ..ConversionSummary::default()
    };

    if is_rich_text {
        logger::info("Rich-text element detected, AX writes disabled");
    }
    if uses_paste_pipeline {
        logger::info(&format!(
            "Paste pipeline for {app_id} (electron={is_electron} forcePaste={is_force_paste} richText={is_rich_text})"
        ));
    }

    let ax_range = snapshot.as_ref().and_then(|s| s.selected_range);
    let has_selection = ax_range.is_some_and(|r| r.length > 0);
    summary.selection = has_selection;
    let mut selection_state = if has_selection {
        SelectionState::AxNative
    } else {
        SelectionState::Unknown
    };
    let mut conversion_needs_ax_write = false;

    if let Some(r) = ax_range {
        logger::info(&format!("AX range loc={} len={}", r.location, r.length));
    }

    let caret_position = ax_range.map(|r| r.location + r.length);
    let ax_full_text = snapshot.and_then(|s| s.value);
    let ax_target = if element.is_some() && !has_selection && !is_force_paste {
        ax_full_text
            .as_deref()
            .and_then(|full| compute_token_target(full, caret_position))
    } else {
        None
    };

    if element.is_some() {
        let len_str = ax_full_text
            .as_deref()
            .map(|s| utf16_len(s).to_string())
            .unwrap_or_else(|| "nil".to_string());
        let caret_str = caret_position
            .map(|c| c.to_string())
            .unwrap_or_else(|| "nil".to_string());
        logger::info(&format!(
            "Field role={} subrole={} richText={} valueSettable={} len={} caret={} text={}",
            summary.role,
            subrole.as_deref().unwrap_or("nil"),
            is_rich_text,
            summary.value_settable,
            len_str,
            caret_str,
            field_window(ax_full_text.as_deref(), caret_position, 40)
        ));
    }

    if let Some(ref t) = ax_target {
        logger::info(&format!(
            "AX token target: range=({},{}) snippet={:?}",
            t.start, t.length, t.snippet
        ));
    }

    let mut pb_session = PasteboardSession::new();
    let mut selected = String::new();

    if has_selection {
        if uses_paste_pipeline {
            let copied = clipboard_read(&mut pb_session, is_browser);
            let ax_slice = ax_full_text.as_deref().and_then(|full| {
                ax_range.and_then(|r| snippet(full, r.location, r.length))
            });
            match paste_selection_source(
                &copied,
                ax_full_text.as_deref(),
                ax_slice.as_deref(),
                is_force_paste,
            ) {
                PasteSelectionSource::Clipboard => {
                    if copied.is_empty() {
                        logger::info("Paste-pipeline selection clipboard empty; refusing AX selected text fallback");
                    } else {
                        logger::info(&format!(
                            "Paste-pipeline existing selection read via clipboard ({} chars)",
                            copied.chars().count()
                        ));
                    }
                    selected = copied;
                }
                PasteSelectionSource::AxSlice(slice) => {
                    logger::info(&format!(
                        "Clipboard selection ({} chars) is not part of the field value ({} chars); falling back to AX selection slice ({} chars)",
                        copied.chars().count(),
                        ax_full_text.as_ref().map(|s| s.chars().count()).unwrap_or(0),
                        slice.chars().count()
                    ));
                    selected = slice;
                }
                PasteSelectionSource::Refuse => {
                    logger::info(&format!(
                        "Clipboard selection {} and AX slice {} share nothing; refusing to convert either",
                        log_snippet(Some(&copied), 120),
                        log_snippet(ax_slice.as_deref(), 120)
                    ));
                }
            }
        } else {
            selected = element
                .as_ref()
                .and_then(ax::selected_text)
                .unwrap_or_default();
            if selected.is_empty() {
                selected = clipboard_read(&mut pb_session, is_browser);
            }
        }
    } else if let (Some(t), Some(el)) = (&ax_target, &element) {
        if let Some(full) = ax_full_text.as_deref()
            && let Some(s) = snippet(full, t.start, t.length)
        {
            logger::info(&format!("Using AX value slice ({} chars)", s.chars().count()));
            selected = s;
        }

        if uses_paste_pipeline {
            match synth_select_and_verify(&mut pb_session, &t.snippet, is_browser) {
                SynthVerifyResult::Matched => {
                    selection_state = SelectionState::Synth;
                    selected = t.snippet.clone();
                    logger::info(&format!(
                        "Synth selection verified ({} chars match AX snippet)",
                        t.length
                    ));
                }
                SynthVerifyResult::Mismatch(real_selection) => {
                    let rewritten_copy = !is_force_paste
                        && ax_full_text.as_deref().is_some_and(|full| {
                            !full.is_empty() && !clipboard_holds_field_text(&real_selection, full)
                        });
                    if rewritten_copy {
                        let synth_range = ax::selected_text_range(el);
                        match synth_selection_outcome(synth_range, t.start, t.length) {
                            SynthSelectionOutcome::MatchesTarget => {
                                selection_state = SelectionState::Synth;
                                selected = t.snippet.clone();
                                logger::info(&format!(
                                    "Synth verification copy ({} chars) rewritten by app; AX confirms target ({},{})",
                                    real_selection.chars().count(),
                                    t.start,
                                    t.length
                                ));
                            }
                            SynthSelectionOutcome::NoSelection => {
                                selected = t.snippet.clone();
                                conversion_needs_ax_write = true;
                                logger::info(&format!(
                                    "App rewrote verification copy and produced no selection (AX reports {}); converting ({},{}) via AX value write",
                                    range_description(synth_range),
                                    t.start,
                                    t.length
                                ));
                            }
                            SynthSelectionOutcome::Mismatched => {
                                selected.clear();
                                logger::info(&format!(
                                    "App rewrote verification copy and AX reports {} instead of ({},{}); refusing to convert",
                                    range_description(synth_range),
                                    t.start,
                                    t.length
                                ));
                            }
                        }
                    } else {
                        let mut real_token = real_selection;
                        let shrink_steps = graphemes_to_shrink_to_last_token(&real_token);
                        if shrink_steps > 0 {
                            let trimmed =
                                shrink_selection_to_last_token(&mut pb_session, shrink_steps);
                            if trimmed.is_empty() {
                                logger::info(&format!(
                                    "Shrinking synth selection to last token read back empty; keeping {real_token:?}"
                                ));
                            } else {
                                logger::info(&format!(
                                    "Synth selection {real_token:?} crossed word boundary; shrank to {trimmed:?}"
                                ));
                                real_token = trimmed;
                            }
                        }
                        logger::info(&format!(
                            "Synth selection mismatch; growing real selection from {real_token:?}"
                        ));
                        let grown = grow_selection_left_to_whitespace(&mut pb_session, &real_token);
                        selection_state = SelectionState::Synth;
                        if grown != real_token {
                            logger::info(&format!(
                                "Grew paste-pipeline selection len {} -> {}",
                                real_token.chars().count(),
                                grown.chars().count()
                            ));
                        } else {
                            logger::info("Paste-pipeline selection did not grow");
                        }
                        selected = grown;
                    }
                }
                SynthVerifyResult::Empty => {
                    selected.clear();
                    logger::info("Synth selection empty; refusing AX target snippet fallback");
                }
            }
        } else {
            let new_range = CFRange::new(t.start, t.length);
            let ax_set = ax::set_selected_text_range(el, new_range);
            logger::info(&format!("AX set range={ax_set}"));

            if ax_set {
                let verified = wait_until(Duration::from_millis(2), 15, || {
                    if let Some(r) = ax::selected_text_range(el) {
                        return r.location == t.start && r.length == t.length;
                    }
                    ax::selected_text(el)
                        .is_some_and(|v| !v.is_empty() && utf16_len(&v) as isize == t.length)
                });
                if verified {
                    selection_state = SelectionState::AxNative;
                    if selected.is_empty() {
                        selected = ax::selected_text(el).unwrap_or_default();
                    }
                    logger::info("AX selection verified");
                }
            }

            if selected.is_empty() {
                let steps = synth_selection_steps(&t.snippet);
                logger::info(&format!("Selecting exact token via synth ({steps} graphemes)"));
                selected = select_exact_token_via_synth(&mut pb_session, steps);
                if selected.is_empty() {
                    selected = t.snippet.clone();
                    logger::info("Synth select empty; falling back to AX target snippet");
                } else {
                    selection_state = SelectionState::Synth;
                }
            }
        }
    } else {
        let probe = if uses_paste_pipeline {
            clipboard_read(&mut pb_session, is_browser)
        } else {
            String::new()
        };
        if is_genuine_selection_probe(&probe) {
            logger::info(&format!(
                "Pre-existing selection via clipboard ({} chars); converting as-is",
                probe.chars().count()
            ));
            selected = probe;
            selection_state = SelectionState::AxNative;
        } else {
            logger::info("No AX data, using synth + char-grow");
            keyboard_synth::select_previous_word();
            let sel_el = if uses_paste_pipeline {
                None
            } else {
                element.as_ref()
            };
            selected = wait_for_selection(
                sel_el,
                &mut pb_session,
                true,
                8,
                Duration::from_millis(4),
            );
            if !selected.is_empty() {
                let grown = grow_selection_left_to_whitespace(&mut pb_session, &selected);
                if grown != selected {
                    logger::info(&format!(
                        "Grew selection len {} -> {}",
                        selected.chars().count(),
                        grown.chars().count()
                    ));
                    selected = grown;
                }
            }
        }
    }

    if selected.is_empty() {
        logger::info("Nothing to convert, beep");
        summary.outcome = ReplacementOutcome::Empty;
        summary.post = field_window(ax_full_text.as_deref(), caret_position, 32);
        logger::info(&summary.line());
        appkit::beep();
        return;
    }

    let converted = transform.apply(&selected);
    logger::info(&format!("Converting: {selected:?} -> {converted:?}"));

    let replacement_target = if has_selection
        && let Some(r) = ax_range
        && r.length > 0
    {
        let target = selection_token_target(ax_full_text.as_deref(), r, &selected);
        if let Some(ref t) = target {
            logger::info(&format!(
                "AX selection target: range=({},{}) snippet={:?}",
                t.start, t.length, t.snippet
            ));
        }
        target
    } else {
        ax_target.clone()
    };

    let expected_full_text = replacement_target
        .as_ref()
        .zip(ax_full_text.as_deref())
        .and_then(|(t, full)| planned_replacement(full, t.start, t.length, &converted));

    summary.original = selected;
    summary.converted = converted.clone();

    let mut replacement_succeeded = false;
    let mut used_paste_path = false;
    let mut observed_post_value: Option<String> = None;

    if conversion_needs_ax_write
        && let (Some(el), Some(t), Some(full)) =
            (element.as_ref(), replacement_target.as_ref(), ax_full_text.as_deref())
    {
        let current = ax::value_string(el);
        if current.as_deref() == Some(full) {
            let (ok, post) = try_ax_value_replacement(el, full, t, &converted);
            replacement_succeeded = ok;
            if ok {
                observed_post_value = post;
                summary.via = "ax-value-no-selection".to_string();
                summary.outcome = ReplacementOutcome::Verified;
            }
        } else {
            logger::info(&format!(
                "Field changed since plan was computed (now={} planned from={}); skipping AX value write",
                log_snippet(current.as_deref(), 120),
                log_snippet(Some(full), 120)
            ));
        }
    }

    if uses_paste_pipeline && !conversion_needs_ax_write {
        logger::info("Paste pipeline: replacing real selection via paste");
        let (verified, post_val) = paste_replacement(
            &mut pb_session,
            &converted,
            element.as_ref(),
            ax_full_text.as_deref(),
            expected_full_text.as_deref(),
            Duration::from_millis(150),
            false,
        );
        replacement_succeeded = true;
        used_paste_path = true;
        observed_post_value = post_val;
        summary.via = "pipeline-paste".to_string();
        summary.outcome = if verified {
            ReplacementOutcome::Verified
        } else {
            ReplacementOutcome::Assumed
        };

        if !verified
            && let (Some(el), Some(t), Some(full)) =
                (element.as_ref(), replacement_target.as_ref(), ax_full_text.as_deref())
            && observed_post_value.as_deref() == Some(full)
        {
            logger::info("Paste left field untouched; falling back to AX value write");
            let (ok, post) = try_ax_value_replacement(el, full, t, &converted);
            if ok {
                observed_post_value = post;
                summary.via = "pipeline-paste+ax-value".to_string();
                summary.outcome = ReplacementOutcome::Verified;
            }
        }
    }

    if conversion_needs_ax_write && !replacement_succeeded {
        logger::info("AX value write failed and app makes no selection to paste over; giving up");
        appkit::beep();
    }

    if !replacement_succeeded
        && !conversion_needs_ax_write
        && !is_rich_text
        && let (Some(el), Some(t), Some(full)) =
            (element.as_ref(), replacement_target.as_ref(), ax_full_text.as_deref())
    {
        let (ok, post) = try_ax_value_replacement(el, full, t, &converted);
        replacement_succeeded = ok;
        if ok {
            observed_post_value = post;
            summary.via = "ax-value".to_string();
            summary.outcome = ReplacementOutcome::Verified;
        }
    }

    if !replacement_succeeded
        && !conversion_needs_ax_write
        && let Some(el) = element.as_ref()
    {
        if selection_state.needs_synthetic_selection()
            && let Some(t) = replacement_target.as_ref()
        {
            logger::info("Ensuring selection before AX/paste replacement");
            let synth_sel =
                select_exact_token_via_synth(&mut pb_session, synth_selection_steps(&t.snippet));
            if !synth_sel.is_empty() {
                selection_state = SelectionState::Synth;
            }
        }
        let (ok, post) = try_ax_replacement(
            el,
            &converted,
            ax_full_text.as_deref(),
            expected_full_text.as_deref(),
        );
        replacement_succeeded = ok;
        if ok {
            observed_post_value = post;
            summary.via = "ax-selected-text".to_string();
            summary.outcome = ReplacementOutcome::Verified;
        }
    }

    if !replacement_succeeded
        && !conversion_needs_ax_write
        && let (Some(el), Some(expected)) = (element.as_ref(), expected_full_text.as_deref())
    {
        let applied = wait_until(Duration::from_millis(4), 12, || {
            ax::value_string(el).as_deref() == Some(expected)
        });
        if applied {
            logger::info("AX write already applied; skipping paste to avoid duplicate");
            replacement_succeeded = true;
            observed_post_value = Some(expected.to_string());
            summary.via = "ax-late-verify".to_string();
            summary.outcome = ReplacementOutcome::Verified;
        } else {
            let current = ax::value_string(el);
            if classify_ax_write(ax_full_text.as_deref(), current.as_deref(), Some(expected))
                == AxWriteOutcome::Ambiguous
            {
                logger::info(&format!(
                    "Field changed after AX write; skipping paste to avoid duplicate (now={} expected={})",
                    log_snippet(current.as_deref(), 120),
                    log_snippet(Some(expected), 120)
                ));
                replacement_succeeded = true;
                observed_post_value = current;
                summary.via = "ax-ambiguous".to_string();
                summary.outcome = ReplacementOutcome::Assumed;
            }
        }
    }

    if !replacement_succeeded && !conversion_needs_ax_write {
        if selection_state.needs_synthetic_selection()
            && let Some(t) = replacement_target.as_ref()
        {
            let _ =
                select_exact_token_via_synth(&mut pb_session, synth_selection_steps(&t.snippet));
        }
        let (verified, post_val) = paste_replacement(
            &mut pb_session,
            &converted,
            element.as_ref(),
            ax_full_text.as_deref(),
            expected_full_text.as_deref(),
            Duration::from_millis(60),
            true,
        );
        replacement_succeeded = true;
        used_paste_path = true;
        observed_post_value = post_val;
        summary.via = "paste".to_string();
        summary.outcome = if verified {
            ReplacementOutcome::Verified
        } else {
            ReplacementOutcome::Assumed
        };
    }

    if replacement_succeeded && !used_paste_path {
        position_caret_after_replacement(element.as_ref(), replacement_target.as_ref(), &converted);
    }

    if replacement_succeeded && transform.switches_layout() && preferences::switch_keyboard_layout() {
        input_source::switch_to_match_from_worker(&converted);
    }

    if replacement_succeeded {
        let to_cyr = converted.chars().any(layout_converter::is_cyrillic);
        sound::play_switch_sound(to_cyr);
        if transform.switches_layout() {
            hud::show_message(if to_cyr { "RU".to_string() } else { "EN".to_string() });
        }
    }

    drop(pb_session);

    let post_value = observed_post_value.or_else(|| element.as_ref().and_then(ax::value_string));
    let post_caret = replacement_target
        .as_ref()
        .map(|t| caret_position_after_replacement(t.start, &converted));
    summary.paste_path = used_paste_path;
    summary.post = field_window(post_value.as_deref(), post_caret, 32);
    summary.planned = match expected_full_text.as_deref() {
        None => "unknown".to_string(),
        Some(expected) => match post_value.as_deref() {
            None => "unreadable".to_string(),
            Some(actual) if actual == expected => "yes".to_string(),
            Some(_) => "no".to_string(),
        },
    };
    if !replacement_succeeded {
        summary.outcome = ReplacementOutcome::Failed;
    }

    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    logger::info(&format!("Conversion finished in {elapsed_ms:.0} ms"));
    logger::info(&summary.line());
}

fn run_clipboard_conversion() {
    let Some(text) = appkit::pasteboard_string() else {
        appkit::beep();
        return;
    };
    if text.is_empty() {
        appkit::beep();
        return;
    }
    let converted = layout_converter::convert(&text);
    let _ = appkit::pasteboard_set_string(&converted);
    let to_cyr = converted.chars().any(layout_converter::is_cyrillic);
    sound::play_switch_sound(to_cyr);
    hud::show_message("Clipboard converted".to_string());
    logger::info(&format!(
        "Clipboard converted ({} chars)",
        converted.chars().count()
    ));
}

fn run_line_conversion(frontmost: FrontmostAppInfo) {
    let element = ax::focused_element();
    if let Some(ref el) = element {
        let snapshot = ax::read_field_snapshot(el);
        if ax::is_secure_subrole(snapshot.subrole.as_deref()) {
            appkit::beep();
            return;
        }
    }

    let is_browser = frontmost_app::is_browser(&frontmost);
    let mut pb_session = PasteboardSession::new();
    let existing = clipboard_read(&mut pb_session, is_browser);
    let text = if is_genuine_selection_probe(&existing) {
        existing
    } else {
        keyboard_synth::select_to_line_start();
        thread::sleep(Duration::from_millis(6));
        clipboard_read(&mut pb_session, is_browser)
    };

    if text.is_empty() {
        appkit::beep();
        return;
    }

    let converted = layout_converter::convert(&text);
    let _ = paste_replacement(
        &mut pb_session,
        &converted,
        element.as_ref(),
        None,
        None,
        Duration::from_millis(90),
        false,
    );
    if preferences::switch_keyboard_layout() {
        input_source::switch_to_match_from_worker(&converted);
    }
    let to_cyr = converted.chars().any(layout_converter::is_cyrillic);
    sound::play_switch_sound(to_cyr);
    hud::show_message(if to_cyr { "RU (line)".to_string() } else { "EN (line)".to_string() });
    logger::info(&format!(
        "Line converted ({} chars)",
        converted.chars().count()
    ));
}

fn run_auto_replace(
    frontmost: FrontmostAppInfo,
    original: &str,
    replacement: &str,
    switch_layout: bool,
    record_undo: bool,
) {
    thread::sleep(Duration::from_millis(12));
    let element = ax::focused_element();
    let snapshot = element.as_ref().map(ax::read_field_snapshot);
    if let Some(ref snap) = snapshot
        && ax::is_secure_subrole(snap.subrole.as_deref())
    {
        return;
    }

    let is_electron = frontmost_app::is_electron(&frontmost);
    let is_force_paste = frontmost_app::is_force_paste(&frontmost);
    let is_rich_text = element
        .as_ref()
        .is_some_and(|el| !is_force_paste && ax::supports_attributed_text(el));
    let uses_paste_pipeline = is_electron || is_force_paste || is_rich_text;

    let ax_range = snapshot.as_ref().and_then(|s| s.selected_range);
    let caret_pos = ax_range.map(|r| r.location + r.length);
    let ax_full_text = snapshot.and_then(|s| s.value);

    let ax_target = if !is_force_paste {
        ax_full_text
            .as_deref()
            .and_then(|full| compute_token_target(full, caret_pos))
    } else {
        None
    };

    let mut replaced = false;

    if !uses_paste_pipeline
        && let (Some(el), Some(t), Some(full)) =
            (element.as_ref(), ax_target.as_ref(), ax_full_text.as_deref())
        && t.snippet == original
    {
        let (ok, _) = try_ax_value_replacement(el, full, t, replacement);
        if ok {
            let trailing_delta = caret_pos
                .map(|c| (c - (t.start + t.length)).max(0))
                .unwrap_or(1);
            let new_caret = caret_position_after_replacement(t.start, replacement) + trailing_delta;
            let _ = ax::set_selected_text_range(el, CFRange::new(new_caret, 0));
            replaced = true;
        }
    }

    if !replaced {
        let mut pb_session = PasteboardSession::new();
        pb_session.ensure_saved();
        let steps = synth_selection_steps(original);
        if steps == 0 {
            return;
        }
        keyboard_synth::move_left();
        thread::sleep(Duration::from_millis(2));
        keyboard_synth::extend_selection_left_burst(steps);
        let copied = copy_selection_plain();
        if copied != original {
            keyboard_synth::move_right();
            keyboard_synth::move_right();
            logger::info(&format!(
                "Auto-replace verification mismatch (got={copied:?} expected={original:?}); aborted"
            ));
            return;
        }
        let expected_full = ax_target
            .as_ref()
            .filter(|t| t.snippet == original)
            .zip(ax_full_text.as_deref())
            .and_then(|(t, full)| planned_replacement(full, t.start, t.length, replacement));
        let _ = paste_replacement(
            &mut pb_session,
            replacement,
            element.as_ref(),
            ax_full_text.as_deref(),
            expected_full.as_deref(),
            Duration::from_millis(120),
            false,
        );
        keyboard_synth::move_right();
        replaced = true;
    }

    if replaced {
        if record_undo
            && let Ok(mut guard) = auto_memory().lock()
        {
            guard.last = Some(LastAutoSwitch {
                original: original.to_string(),
                converted: replacement.to_string(),
                at: Instant::now(),
            });
        }
        if switch_layout && preferences::switch_keyboard_layout() {
            input_source::switch_to_match_from_worker(replacement);
        }
        let to_cyr = replacement.chars().any(layout_converter::is_cyrillic);
        sound::play_switch_sound(to_cyr);
        hud::show_message(format!("{original} → {replacement}"));
        logger::info(&format!("Auto-replaced {original:?} -> {replacement:?}"));
    }
}

fn run_undo_auto_switch(frontmost: FrontmostAppInfo) {
    let last = {
        let Ok(mut guard) = auto_memory().lock() else {
            return;
        };
        let Some(entry) = guard.last.take() else {
            return;
        };
        if entry.at.elapsed() >= Duration::from_secs(3) {
            return;
        }
        guard.session_exceptions.insert(entry.original.to_lowercase());
        entry
    };

    logger::info(&format!(
        "Undoing auto-switch {:?} -> {:?}",
        last.converted, last.original
    ));
    run_auto_replace(frontmost, &last.converted, &last.original, true, false);
}

fn try_ax_value_replacement(
    element: &CfOwned,
    full_text: &str,
    target: &TokenTarget,
    converted: &str,
) -> (bool, Option<String>) {
    let Some(expected) = planned_replacement(full_text, target.start, target.length, converted)
    else {
        logger::info("AX value write skipped (replacement is a no-op for this range)");
        return (false, None);
    };

    if !ax::set_value(element, &expected) {
        logger::info("AX value write failed");
        return (false, None);
    }

    let ok = wait_until(Duration::from_millis(2), 90, || {
        ax::value_string(element).as_deref() == Some(expected.as_str())
    });
    logger::info(if ok {
        "AX value write verified"
    } else {
        "AX value write unverified"
    });
    if ok {
        (true, Some(expected))
    } else {
        (false, None)
    }
}

fn try_ax_replacement(
    element: &CfOwned,
    converted: &str,
    pre_value_hint: Option<&str>,
    expected_full_text: Option<&str>,
) -> (bool, Option<String>) {
    let Some(expected) = expected_full_text else {
        logger::info("AX direct write skipped (no expected AX value)");
        return (false, None);
    };

    let pre_value = match pre_value_hint {
        Some(v) => v.to_string(),
        None => match ax::value_string(element) {
            Some(v) => v,
            None => {
                logger::info("AX direct write skipped (AXValue unreadable, can't verify)");
                return (false, None);
            }
        },
    };

    if !ax::set_selected_text(element, converted) {
        logger::info("AX direct write failed");
        return (false, None);
    }

    let ok = wait_until(Duration::from_millis(2), 90, || {
        ax::value_string(element)
            .is_some_and(|cur| cur != pre_value && cur == expected)
    });
    logger::info(if ok {
        "AX direct write verified"
    } else {
        "AX direct write unverified"
    });
    if ok {
        (true, Some(expected.to_string()))
    } else {
        (false, None)
    }
}

fn position_caret_after_replacement(
    element: Option<&CfOwned>,
    target: Option<&TokenTarget>,
    converted: &str,
) {
    let (Some(el), Some(t)) = (element, target) else {
        return;
    };
    let expected = caret_position_after_replacement(t.start, converted);
    for attempt in 0..3 {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(4));
        }
        if !ax::set_selected_text_range(el, CFRange::new(expected, 0)) {
            logger::info(&format!("Caret AX set failed (attempt {})", attempt + 1));
            continue;
        }
        if caret_matches(el, expected) {
            logger::info(&format!("Caret positioned via AX at {expected}"));
            return;
        }
        thread::sleep(Duration::from_millis(2));
        if caret_matches(el, expected) {
            logger::info(&format!("Caret positioned via AX at {expected}"));
            return;
        }
    }
    logger::info(&format!("Caret AX verify failed at expected={expected}"));
}

fn caret_matches(element: &CfOwned, expected: isize) -> bool {
    ax::selected_text_range(element)
        .is_some_and(|r| r.length == 0 && r.location == expected)
}

fn wait_until(poll: Duration, max_attempts: usize, mut condition: impl FnMut() -> bool) -> bool {
    if condition() {
        return true;
    }
    for _ in 0..max_attempts {
        thread::sleep(poll);
        if condition() {
            return true;
        }
    }
    false
}

fn wait_for_selection(
    element: Option<&CfOwned>,
    pb_session: &mut PasteboardSession,
    via_clipboard: bool,
    max_attempts: usize,
    poll: Duration,
) -> String {
    for _ in 0..max_attempts {
        if let Some(el) = element
            && let Some(ax_text) = ax::selected_text(el)
            && !ax_text.is_empty()
        {
            return ax_text;
        }
        if via_clipboard {
            pb_session.ensure_saved();
            let baseline = appkit::pasteboard_clear();
            keyboard_synth::copy();
            thread::sleep(poll);
            if appkit::pasteboard_change_count() != baseline
                && let Some(s) = appkit::pasteboard_string()
                && !s.is_empty()
            {
                return s;
            }
        } else {
            thread::sleep(poll);
        }
    }
    String::new()
}

fn synth_select_and_verify(
    pb_session: &mut PasteboardSession,
    expected: &str,
    is_browser: bool,
) -> SynthVerifyResult {
    let steps = synth_selection_steps(expected);
    if steps == 0 {
        return SynthVerifyResult::Empty;
    }

    pb_session.ensure_saved();
    keyboard_synth::extend_selection_left_burst(steps);

    let copied = copy_selection(is_browser, expected);
    if copied.is_empty() {
        SynthVerifyResult::Empty
    } else if copied == expected {
        SynthVerifyResult::Matched
    } else {
        SynthVerifyResult::Mismatch(copied)
    }
}

fn shrink_selection_to_last_token(pb_session: &mut PasteboardSession, steps: usize) -> String {
    if steps == 0 {
        return String::new();
    }
    pb_session.ensure_saved();
    keyboard_synth::shrink_selection_right_burst(steps);
    thread::sleep(Duration::from_millis(3));
    copy_selection_plain()
}

fn select_exact_token_via_synth(pb_session: &mut PasteboardSession, grapheme_count: usize) -> String {
    if grapheme_count == 0 {
        return String::new();
    }
    pb_session.ensure_saved();
    keyboard_synth::extend_selection_left_burst(grapheme_count);
    copy_selection_plain()
}

fn copy_selection_plain() -> String {
    let baseline = appkit::pasteboard_clear();
    keyboard_synth::copy();
    let deadline = Instant::now() + Duration::from_millis(160);
    thread::sleep(Duration::from_millis(2));
    while Instant::now() < deadline {
        if appkit::pasteboard_change_count() != baseline
            && let Some(s) = appkit::pasteboard_string()
        {
            return s;
        }
        thread::sleep(Duration::from_millis(2));
    }
    String::new()
}

fn copy_selection(is_browser: bool, expected: &str) -> String {
    let baseline = appkit::pasteboard_clear();
    keyboard_synth::copy();
    let deadline = Instant::now() + Duration::from_millis(160);
    thread::sleep(Duration::from_millis(2));
    let mut result = String::new();
    while Instant::now() < deadline {
        if appkit::pasteboard_change_count() != baseline
            && let Some(s) = appkit::pasteboard_string()
        {
            result = s;
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }

    if is_browser && !result.is_empty() && result != expected {
        result = settle_browser_copy(result);
    }

    result
}

fn settle_browser_copy(mut result: String) -> String {
    let mut last_count = appkit::pasteboard_change_count();
    let mut quiet_ticks = 0u32;
    let deadline = Instant::now() + Duration::from_millis(40);
    while Instant::now() < deadline && quiet_ticks < 6 {
        thread::sleep(Duration::from_millis(3));
        let now_count = appkit::pasteboard_change_count();
        if now_count != last_count {
            last_count = now_count;
            quiet_ticks = 0;
            if let Some(s) = appkit::pasteboard_string()
                && !s.is_empty()
                && s != result
            {
                logger::info(&format!(
                    "Pasteboard changed again after copy ({} -> {} chars); taking later write",
                    result.chars().count(),
                    s.chars().count()
                ));
                result = s;
            }
        } else {
            quiet_ticks += 1;
        }
    }
    result
}

fn grow_selection_left_to_whitespace(pb_session: &mut PasteboardSession, initial: &str) -> String {
    pb_session.ensure_saved();
    let mut current = initial.to_string();
    let mut current_graphemes = current.graphemes(true).count();

    for _ in 0..200 {
        keyboard_synth::extend_selection_left_char();
        thread::sleep(Duration::from_millis(2));

        let baseline = appkit::pasteboard_clear();
        keyboard_synth::copy();

        let mut extended = None;
        let deadline = Instant::now() + Duration::from_millis(80);
        thread::sleep(Duration::from_millis(2));
        while Instant::now() < deadline {
            if appkit::pasteboard_change_count() != baseline
                && let Some(s) = appkit::pasteboard_string()
            {
                extended = Some(s);
                break;
            }
            thread::sleep(Duration::from_millis(2));
        }

        let Some(new_text) = extended else {
            break;
        };
        if new_text.is_empty() {
            break;
        }
        let new_graphemes = new_text.graphemes(true).count();
        if new_graphemes <= current_graphemes {
            break;
        }

        let added_count = new_graphemes - current_graphemes;
        let added_has_ws = new_text
            .graphemes(true)
            .take(added_count)
            .any(|g| g.chars().any(char::is_whitespace));
        if added_has_ws {
            keyboard_synth::shrink_selection_right_char();
            thread::sleep(Duration::from_millis(2));
            break;
        }
        current = new_text;
        current_graphemes = new_graphemes;
    }
    current
}

fn clipboard_read(pb_session: &mut PasteboardSession, is_browser: bool) -> String {
    pb_session.ensure_saved();
    let baseline = appkit::pasteboard_clear();
    keyboard_synth::copy();

    let mut result = String::new();
    let deadline = Instant::now() + Duration::from_millis(140);
    thread::sleep(Duration::from_millis(2));
    while Instant::now() < deadline {
        if appkit::pasteboard_change_count() != baseline
            && let Some(s) = appkit::pasteboard_string()
            && !s.is_empty()
        {
            result = s;
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }

    if !result.is_empty() && is_browser {
        result = settle_browser_copy(result);
    }

    result
}

fn paste_replacement(
    pb_session: &mut PasteboardSession,
    text: &str,
    element: Option<&CfOwned>,
    pre_value_hint: Option<&str>,
    expected_full_text: Option<&str>,
    settle_limit: Duration,
    poll_for_verification: bool,
) -> (bool, Option<String>) {
    pb_session.ensure_saved();
    let pre_value = pre_value_hint
        .map(str::to_string)
        .or_else(|| element.and_then(ax::value_string));

    let mut verified = false;
    let mut last_observed: Option<String> = None;

    for attempt in 1..=2 {
        let our_change_count = appkit::pasteboard_set_string(text);
        let paste_started = Instant::now();
        keyboard_synth::paste();

        if let (Some(el), Some(expected)) = (element, expected_full_text) {
            let max_wait = if poll_for_verification {
                Duration::from_millis(200).max(settle_limit)
            } else {
                settle_limit
            };
            thread::sleep(Duration::from_millis(3));
            while paste_started.elapsed() < max_wait {
                if let Some(cur) = ax::value_string(el) {
                    if cur == expected {
                        verified = true;
                        last_observed = Some(cur);
                        break;
                    }
                    if paste_landed_in_changed_field(pre_value.as_deref(), &cur, expected, text) {
                        verified = true;
                        last_observed = Some(cur);
                        break;
                    }
                    last_observed = Some(cur);
                }
                thread::sleep(Duration::from_millis(2));
            }
        } else {
            let blind_settle = settle_limit.min(Duration::from_millis(75));
            thread::sleep(blind_settle);
        }

        let clipboard_intact = appkit::pasteboard_change_count() == our_change_count;

        if verified {
            logger::info("Paste confirmed via AX early-exit");
            break;
        }

        let (Some(el), Some(expected)) = (element, expected_full_text) else {
            break;
        };

        let current = ax::value_string(el);
        verified = current.as_deref() == Some(expected);
        logger::info(&if verified {
            "Paste confirmed after settle".to_string()
        } else {
            format!(
                "Paste unconfirmed after settle (now={} pasteboard={})",
                log_snippet(current.as_deref(), 120),
                if clipboard_intact {
                    "ours"
                } else {
                    "overwritten by the app"
                }
            )
        });
        let field_unchanged = current == pre_value;
        last_observed = current;

        if verified {
            break;
        }

        if attempt == 1 && should_retry_paste(clipboard_intact, field_unchanged) {
            logger::info("App overwrote pasteboard before reading it; re-issuing paste once");
            continue;
        }
        break;
    }

    (verified, last_observed)
}

pub fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

fn grapheme_aligned_byte_range(text: &str, start: isize, length: isize) -> Option<(usize, usize)> {
    if start < 0 || length < 0 {
        return None;
    }
    let start_u = start as usize;
    let end_u = start_u.checked_add(length as usize)?;
    if length == 0 {
        let mut utf16_pos = 0usize;
        if start_u == 0 {
            return Some((0, 0));
        }
        for (byte_idx, g) in text.grapheme_indices(true) {
            if utf16_pos == start_u {
                return Some((byte_idx, byte_idx));
            }
            utf16_pos += utf16_len(g);
        }
        if utf16_pos == start_u {
            return Some((text.len(), text.len()));
        }
        return None;
    }

    let mut utf16_pos = 0usize;
    let mut byte_start = None;
    let mut byte_end = None;
    for (byte_idx, g) in text.grapheme_indices(true) {
        if utf16_pos == start_u {
            byte_start = Some(byte_idx);
        }
        utf16_pos += utf16_len(g);
        if utf16_pos == end_u {
            byte_end = Some(byte_idx + g.len());
            break;
        }
        if utf16_pos > end_u {
            return None;
        }
    }
    match (byte_start, byte_end) {
        (Some(s), Some(e)) => Some((s, e)),
        _ => None,
    }
}

pub fn snippet(text: &str, start: isize, length: isize) -> Option<String> {
    if length <= 0 {
        return None;
    }
    let (bs, be) = grapheme_aligned_byte_range(text, start, length)?;
    Some(text[bs..be].to_string())
}

pub fn selection_token_target(
    text: Option<&str>,
    range: CFRange,
    fallback_snippet: &str,
) -> Option<TokenTarget> {
    if range.location < 0 || range.length <= 0 {
        return None;
    }
    let selected_snippet = text
        .and_then(|t| snippet(t, range.location, range.length))
        .unwrap_or_else(|| fallback_snippet.to_string());
    Some(TokenTarget {
        start: range.location,
        length: range.length,
        snippet: selected_snippet,
    })
}

pub fn replace_token(text: &str, start: isize, length: isize, replacement: &str) -> String {
    let Some((bs, be)) = grapheme_aligned_byte_range(text, start, length) else {
        return text.to_string();
    };
    let mut out = String::with_capacity(text.len() - (be - bs) + replacement.len());
    out.push_str(&text[..bs]);
    out.push_str(replacement);
    out.push_str(&text[be..]);
    out
}

pub fn planned_replacement(
    full: &str,
    start: isize,
    length: isize,
    replacement: &str,
) -> Option<String> {
    let result = replace_token(full, start, length, replacement);
    if result == full { None } else { Some(result) }
}

pub fn caret_position_after_replacement(start: isize, converted: &str) -> isize {
    start + utf16_len(converted) as isize
}

pub fn classify_ax_write(
    pre_value: Option<&str>,
    current_value: Option<&str>,
    expected_full_text: Option<&str>,
) -> AxWriteOutcome {
    let (Some(expected), Some(current)) = (expected_full_text, current_value) else {
        return AxWriteOutcome::NotApplied;
    };
    if current == expected {
        return AxWriteOutcome::Applied;
    }
    if let Some(pre) = pre_value
        && current != pre
    {
        return AxWriteOutcome::Ambiguous;
    }
    AxWriteOutcome::NotApplied
}

fn normalized_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub fn clipboard_holds_field_text(copied: &str, full_text: &str) -> bool {
    let selection = normalized_newlines(copied);
    let field = normalized_newlines(full_text);
    if selection.is_empty() || field.is_empty() {
        return true;
    }
    field.contains(&selection)
}

pub fn paste_selection_source(
    copied: &str,
    ax_full_text: Option<&str>,
    ax_slice: Option<&str>,
    is_force_paste: bool,
) -> PasteSelectionSource {
    if copied.is_empty() {
        return PasteSelectionSource::Refuse;
    }
    let Some(full) = ax_full_text else {
        return PasteSelectionSource::Clipboard;
    };
    if is_force_paste || full.is_empty() {
        return PasteSelectionSource::Clipboard;
    }
    if clipboard_holds_field_text(copied, full) {
        return PasteSelectionSource::Clipboard;
    }
    let Some(slice) = ax_slice else {
        return PasteSelectionSource::Refuse;
    };
    if slice.is_empty() {
        return PasteSelectionSource::Refuse;
    }
    if normalized_newlines(copied).contains(&normalized_newlines(slice)) {
        PasteSelectionSource::AxSlice(slice.to_string())
    } else {
        PasteSelectionSource::Refuse
    }
}

pub fn synth_selection_outcome(
    range: Option<CFRange>,
    start: isize,
    length: isize,
) -> SynthSelectionOutcome {
    let Some(r) = range else {
        return SynthSelectionOutcome::NoSelection;
    };
    if r.location == start && r.length == length {
        return SynthSelectionOutcome::MatchesTarget;
    }
    if r.length == 0 {
        SynthSelectionOutcome::NoSelection
    } else {
        SynthSelectionOutcome::Mismatched
    }
}

pub fn graphemes_to_shrink_to_last_token(selection: &str) -> usize {
    let graphemes: Vec<&str> = selection.graphemes(true).collect();
    let Some(last_ws) = graphemes
        .iter()
        .rposition(|g| g.chars().all(char::is_whitespace))
    else {
        return 0;
    };
    if last_ws < graphemes.len() - 1 {
        last_ws + 1
    } else {
        0
    }
}

pub fn should_retry_paste(clipboard_intact: bool, field_unchanged: bool) -> bool {
    !clipboard_intact && field_unchanged
}

pub fn paste_landed_in_changed_field(
    pre_value: Option<&str>,
    current: &str,
    expected: &str,
    pasted_text: &str,
) -> bool {
    if pasted_text.is_empty() || current == expected {
        return current == expected;
    }
    let Some(pre) = pre_value else {
        return false;
    };
    if current == pre || current.len() <= expected.len() {
        return false;
    }
    current.starts_with(expected)
}

pub fn range_description(range: Option<CFRange>) -> String {
    match range {
        Some(r) => format!("({},{})", r.location, r.length),
        None => "nil".to_string(),
    }
}

pub fn is_genuine_selection_probe(copied: &str) -> bool {
    if !copied.chars().any(|c| !c.is_whitespace()) {
        return false;
    }
    if copied.ends_with('\n') || copied.ends_with('\r') {
        return false;
    }
    true
}

pub fn log_snippet(value: Option<&str>, limit: usize) -> String {
    let Some(v) = value else {
        return "nil".to_string();
    };
    if v.chars().count() <= limit {
        format!("{v:?}")
    } else {
        let mut prefix: String = v.chars().take(limit).collect();
        prefix.push('…');
        format!("{prefix:?}")
    }
}

pub fn field_window(value: Option<&str>, caret: Option<isize>, window: usize) -> String {
    let Some(v) = value else {
        return "nil".to_string();
    };
    if v.is_empty() {
        return "\"\"".to_string();
    }

    let total_u16 = utf16_len(v);
    let raw_caret = caret.unwrap_or(total_u16 as isize);
    let clamped_caret = raw_caret.clamp(0, total_u16 as isize) as usize;

    let (caret_u16, caret_byte) = snap_left_grapheme(v, clamped_caret);
    let (head_u16, head_byte) = snap_left_grapheme(v, caret_u16.saturating_sub(window));
    let tail_target = (caret_u16 + window).min(total_u16);
    let (mut tail_u16, mut tail_byte) = snap_left_grapheme(v, tail_target);
    if tail_u16 < caret_u16 {
        tail_u16 = caret_u16;
        tail_byte = caret_byte;
    }

    let head = &v[head_byte..caret_byte];
    let tail = &v[caret_byte..tail_byte];
    let leading = if head_u16 > 0 { "…" } else { "" };
    let trailing = if tail_u16 < total_u16 { "…" } else { "" };
    let combined = format!("{leading}{head}|{tail}{trailing}");
    format!("{combined:?}")
}

fn snap_left_grapheme(text: &str, target_u16: usize) -> (usize, usize) {
    let total_u16 = utf16_len(text);
    if target_u16 == 0 {
        return (0, 0);
    }
    if target_u16 >= total_u16 {
        return (total_u16, text.len());
    }
    let mut u16_pos = 0usize;
    for (byte_idx, g) in text.grapheme_indices(true) {
        let g_u16 = utf16_len(g);
        if target_u16 < u16_pos + g_u16 {
            return (u16_pos, byte_idx);
        }
        u16_pos += g_u16;
    }
    (total_u16, text.len())
}

pub fn synth_selection_steps(token: &str) -> usize {
    token.graphemes(true).count()
}

pub fn compute_token_target(text: &str, caret_hint: Option<isize>) -> Option<TokenTarget> {
    if text.is_empty() {
        return None;
    }

    let units: Vec<(usize, usize, char)> = {
        let mut out = Vec::with_capacity(text.len());
        let mut u16_idx = 0usize;
        for (byte_idx, ch) in text.char_indices() {
            out.push((u16_idx, byte_idx, ch));
            u16_idx += ch.len_utf16();
        }
        out
    };
    let total_u16 = utf16_len(text);

    let mut effective_char_end = units.len();
    while effective_char_end > 0 && units[effective_char_end - 1].2.is_whitespace() {
        effective_char_end -= 1;
    }
    if effective_char_end == 0 {
        return None;
    }
    let effective_end_u16 = char_end_u16(&units, effective_char_end, total_u16);

    let raw_caret = caret_hint.unwrap_or(effective_end_u16 as isize);
    if raw_caret > effective_end_u16 as isize {
        return token_before_trailing_whitespace(
            text,
            &units,
            raw_caret,
            effective_char_end,
            effective_end_u16,
            total_u16,
        );
    }

    let caret_u16 = if raw_caret <= 0 || raw_caret as usize > total_u16 {
        effective_end_u16
    } else {
        (raw_caret as usize).min(effective_end_u16)
    };

    let mut caret_idx = u16_to_char_idx(&units, caret_u16);
    while caret_idx > 0 && units[caret_idx - 1].2.is_whitespace() {
        caret_idx -= 1;
    }
    if caret_idx == 0 {
        return None;
    }

    let start_idx = scan_back_to_whitespace(&units, caret_idx);
    if start_idx == caret_idx {
        return None;
    }

    let start_u16 = units[start_idx].0;
    let end_u16 = char_end_u16(&units, caret_idx, total_u16);
    let start_byte = units[start_idx].1;
    let end_byte = if caret_idx < units.len() {
        units[caret_idx].1
    } else {
        text.len()
    };

    Some(TokenTarget {
        start: start_u16 as isize,
        length: (end_u16 - start_u16) as isize,
        snippet: text[start_byte..end_byte].to_string(),
    })
}

fn token_before_trailing_whitespace(
    text: &str,
    units: &[(usize, usize, char)],
    raw_caret: isize,
    effective_char_end: usize,
    effective_end_u16: usize,
    total_u16: usize,
) -> Option<TokenTarget> {
    let clamped = (raw_caret as usize).min(total_u16);
    let mut ws_idx = u16_to_char_idx(units, clamped);
    while ws_idx > effective_char_end && units[ws_idx - 1].2.is_whitespace() {
        ws_idx -= 1;
    }
    if ws_idx != effective_char_end || effective_char_end == 0 {
        return None;
    }

    let start_idx = scan_back_to_whitespace(units, effective_char_end);
    if start_idx == effective_char_end {
        return None;
    }

    let start_u16 = units[start_idx].0;
    let start_byte = units[start_idx].1;
    let end_byte = if effective_char_end < units.len() {
        units[effective_char_end].1
    } else {
        text.len()
    };
    let slice = &text[start_byte..end_byte];
    if !slice.chars().any(char::is_alphabetic) || slice.ends_with(':') {
        return None;
    }

    Some(TokenTarget {
        start: start_u16 as isize,
        length: (effective_end_u16 - start_u16) as isize,
        snippet: slice.to_string(),
    })
}

fn scan_back_to_whitespace(units: &[(usize, usize, char)], from: usize) -> usize {
    let mut idx = from;
    while idx > 0 && !units[idx - 1].2.is_whitespace() {
        idx -= 1;
    }
    idx
}

fn char_end_u16(units: &[(usize, usize, char)], char_idx: usize, total_u16: usize) -> usize {
    if char_idx < units.len() {
        units[char_idx].0
    } else {
        total_u16
    }
}

fn u16_to_char_idx(units: &[(usize, usize, char)], target_u16: usize) -> usize {
    match units.binary_search_by_key(&target_u16, |&(u, _, _)| u) {
        Ok(i) => i,
        Err(i) => i,
    }
}
