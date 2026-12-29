use crate::macos::objc::{
    AutoreleasePool, Bool, Id, cls, dispatch_async_main, msg0, msg1, nsstring, sel,
};
use crate::services::preferences;

pub fn play_switch_sound(to_cyrillic: bool) {
    if !preferences::sound_on_switch() {
        return;
    }
    let name = if to_cyrillic { "Pop" } else { "Tink" };
    dispatch_async_main(move || play_named(name, 0.55));
}

pub fn play_typing_sound(is_cyrillic: bool) {
    if !preferences::sound_on_typing() {
        return;
    }
    let name = if is_cyrillic { "Pop" } else { "Tink" };
    dispatch_async_main(move || play_named(name, 0.22));
}

fn play_named(name: &str, volume: f32) {
    let _pool = AutoreleasePool::new();
    unsafe {
        let snd: Id = msg1(cls(c"NSSound"), sel(c"soundNamed:"), nsstring(name));
        if snd.is_null() {
            return;
        }
        let copy: Id = msg0(snd, sel(c"copy"));
        if copy.is_null() {
            return;
        }
        let _: Id = msg0(copy, sel(c"autorelease"));
        let _: () = msg1(copy, sel(c"setVolume:"), volume);
        let _: Bool = msg0(copy, sel(c"play"));
    }
}
