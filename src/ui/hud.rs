use crate::macos::objc::{
    AutoreleasePool, CGFloat, Id, NIL, NO, NSInteger, NSRect, NSUInteger, YES, cls,
    dispatch_after_main, dispatch_async_main, msg0, msg1, msg4, nsstring, retain, sel,
};
use crate::services::preferences;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};

static HUD_GEN: AtomicU64 = AtomicU64::new(0);

struct HudState {
    panel: Id,
    label: Id,
}

thread_local! {
    static HUD: RefCell<Option<HudState>> = const { RefCell::new(None) };
}

pub fn show_message(text: String) {
    if !preferences::show_switch_hud() || text.is_empty() {
        return;
    }
    let gen_id = HUD_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    dispatch_async_main(move || {
        show_on_main(&text);
        dispatch_after_main(650_000_000, move || {
            if HUD_GEN.load(Ordering::Acquire) == gen_id {
                hide_on_main();
            }
        });
    });
}

fn show_on_main(text: &str) {
    let _pool = AutoreleasePool::new();
    HUD.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let state = borrow.get_or_insert_with(create_hud);
        unsafe {
            let _: () = msg1(state.label, sel(c"setStringValue:"), nsstring(text));
            let _: () = msg0(state.label, sel(c"sizeToFit"));
            let label_frame: NSRect = msg0(state.label, sel(c"frame"));
            let w = (label_frame.size.width + 36.0).clamp(72.0, 360.0);
            let h = 38.0 as CGFloat;

            let screen: Id = msg0(cls(c"NSScreen"), sel(c"mainScreen"));
            let screen_frame: NSRect = if !screen.is_null() {
                msg0(screen, sel(c"visibleFrame"))
            } else {
                NSRect::new(0.0, 0.0, 1440.0, 900.0)
            };
            let x = screen_frame.origin.x + (screen_frame.size.width - w) * 0.5;
            let y = screen_frame.origin.y + 96.0;

            let _: () = msg1(
                state.label,
                sel(c"setFrame:"),
                NSRect::new(18.0, 9.0, w - 36.0, 20.0),
            );
            let _: () = msg1(
                state.panel,
                sel(c"setFrame:display:"),
                NSRect::new(x, y, w, h),
            );
            let _: () = msg0(state.panel, sel(c"orderFrontRegardless"));
        }
    });
}

fn hide_on_main() {
    HUD.with(|cell| {
        if let Some(state) = cell.borrow().as_ref() {
            unsafe {
                let _: () = msg1(state.panel, sel(c"orderOut:"), NIL);
            }
        }
    });
}

fn create_hud() -> HudState {
    unsafe {
        let style: NSUInteger = 0 | (1 << 7);
        let p_alloc: Id = msg0(cls(c"NSPanel"), sel(c"alloc"));
        let panel: Id = msg4(
            p_alloc,
            sel(c"initWithContentRect:styleMask:backing:defer:"),
            NSRect::new(0.0, 0.0, 120.0, 38.0),
            style,
            2 as NSUInteger,
            NO,
        );
        let _: () = msg1(panel, sel(c"setOpaque:"), NO);
        let clear: Id = msg0(cls(c"NSColor"), sel(c"clearColor"));
        let _: () = msg1(panel, sel(c"setBackgroundColor:"), clear);
        let _: () = msg1(panel, sel(c"setLevel:"), 25 as NSInteger);
        let _: () = msg1(panel, sel(c"setIgnoresMouseEvents:"), YES);
        let _: () = msg1(panel, sel(c"setHidesOnDeactivate:"), NO);
        let _: () = msg1(panel, sel(c"setCollectionBehavior:"), (1 | 16) as NSUInteger);

        let content: Id = msg0(panel, sel(c"contentView"));
        let _: () = msg1(content, sel(c"setWantsLayer:"), YES);
        let layer: Id = msg0(content, sel(c"layer"));
        if !layer.is_null() {
            let bg: Id = msg4(
                cls(c"NSColor"),
                sel(c"colorWithRed:green:blue:alpha:"),
                0.11_f64,
                0.11_f64,
                0.13_f64,
                0.88_f64,
            );
            let cg_bg: Id = msg0(bg, sel(c"CGColor"));
            let _: () = msg1(layer, sel(c"setBackgroundColor:"), cg_bg);
            let _: () = msg1(layer, sel(c"setCornerRadius:"), 10.0 as CGFloat);
        }

        let label: Id = msg1(cls(c"NSTextField"), sel(c"labelWithString:"), nsstring(""));
        let font: Id = msg1(cls(c"NSFont"), sel(c"boldSystemFontOfSize:"), 14.0 as CGFloat);
        let white: Id = msg0(cls(c"NSColor"), sel(c"whiteColor"));
        let _: () = msg1(label, sel(c"setFont:"), font);
        let _: () = msg1(label, sel(c"setTextColor:"), white);
        let _: () = msg1(label, sel(c"setAlignment:"), 1 as NSInteger);
        let _: () = msg1(content, sel(c"addSubview:"), label);

        HudState {
            panel: retain(panel),
            label: retain(label),
        }
    }
}
