//! Guards for the pointer fixes this branch carries on top of winit 0.30.13.
//!
//! Each test checks that a fix is still in the source, or runs its policy where that is plain
//! Rust, and fails if a rebase drops it. When a winit release carries an equivalent fix, drop the
//! patch together with its test.

use std::path::Path;

/// The source with `\n` line endings: a Windows checkout has `\r\n` (`* text=auto`), and some
/// tests match code that spans lines.
fn source(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/platform_impl").join(path);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("{}: {err}", path.display()))
        .replace("\r\n", "\n")
}

/// The text after `start`, up to the first `end`.
fn section<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let (_, rest) = text.split_once(start).unwrap_or_else(|| panic!("`{start}` not found"));
    rest.split_once(end).map_or(rest, |(body, _)| body)
}

#[test]
fn macos_title_bar_drags_reach_the_app() {
    // NSView answers YES to `mouseDownCanMoveWindow` for a view that isn't opaque. With a
    // transparent title bar over a full-size content view, AppKit then moved the window for any
    // drag that began in the title-bar band, before the app saw it, so tabs drawn there could not
    // be dragged. The view answers with the window's `movable_by_window_background` (NO unless
    // asked); apps move the window from their own title bar with `drag_window`
    // (storytold/pdfcraft#2347).
    let view = source("macos/view.rs");
    let method = section(&view, "#[method(mouseDownCanMoveWindow)]", "\n        }\n");
    assert!(
        method.contains("self.ivars().movable_by_window_background"),
        "mouseDownCanMoveWindow doesn't follow the window's setting"
    );
    let delegate = source("macos/window_delegate.rs");
    assert!(
        delegate.contains("attrs.platform_specific.movable_by_window_background,"),
        "the view isn't given the window's setting"
    );
}

// The scroll-phase policy is plain Rust over winit's own `TouchPhase`, so its tests run here.
#[cfg(wayland_platform)]
mod event {
    pub use winit::event::TouchPhase;
}
#[cfg(wayland_platform)]
#[path = "../src/platform_impl/linux/wayland/seat/pointer/scroll.rs"]
mod scroll;

#[test]
fn wayland_pixel_wheels_report_moved() {
    // winit 0.30.13 starts a finger gesture (`TouchPhase::Started`) for any axis event without
    // discrete steps, and only `axis_stop` ends it, which wheels need not send. A wheel, wheel tilt
    // or continuous source reporting only pixel deltas then left a gesture open, and egui
    // kept the modifiers it started with: Ctrl zoom stayed on after Ctrl was released. Such events
    // report `Moved`, under the rules `scroll::phase` tests (storytold/pdfcraft#1569).
    let pointer = source("linux/wayland/seat/pointer/mod.rs");
    let axis = section(&pointer, "PointerEventKind::Axis {", "pointer_data.phase = phase;");
    assert!(
        axis.contains("let phase = scroll::phase("),
        "axis events don't take their phase from the scroll source"
    );
}

/// The source without any whitespace, so a rustfmt change of layout doesn't fail a guard.
fn squeezed(path: &str) -> String {
    source(path).split_whitespace().collect()
}

#[test]
fn wayland_activation_tokens_carry_the_input_serial() {
    // KWin, Mutter and Hyprland check the serial of an xdg-activation token. KWin stores a token
    // sent without `set_serial` with serial 0, then only marks the activated window as wanting
    // attention: a browser opened from a link stays behind. The serial of the latest key press,
    // button press or touch down on the window is set before `commit`. A button release is not
    // recorded, since Mutter accepts only the press serial (rust-windowing/winit#4783).
    let window = squeezed("linux/wayland/window/mod.rs");
    let request = section(&window, "pubfnrequest_activation_token(", "Ok(serial)");
    let set = request.find("set_serial(*serial,seat)").expect("the token gets no serial");
    let commit = request.find(".commit()").expect("the token isn't committed");
    assert!(set < commit, "the serial is set after `commit`");

    let state = squeezed("linux/wayland/window/state.rs");
    assert!(state.contains("publatest_input:Option<(WlSeat,u32)>,"), "no field for the input");

    let pointer = squeezed("linux/wayland/seat/pointer/mod.rs");
    assert!(
        pointer.contains(
            "ifmatches!(kind,PointerEventKind::Press{..}){window.latest_input=Some((pointer.\
             winit_data().seat().clone(),serial));}"
        ),
        "a button press doesn't record its serial"
    );
    assert_eq!(pointer.matches("latest_input").count(), 1, "something else records a serial");

    let keyboard = squeezed("linux/wayland/seat/keyboard/mod.rs");
    let pressed =
        section(&keyboard, "state:WEnum::Value(WlKeyState::Pressed),", "WlKeyState::Released");
    assert!(
        pressed.contains("latest_input=Some((data.seat.clone(),serial));"),
        "a key press doesn't record its serial"
    );
    assert_eq!(keyboard.matches("latest_input").count(), 1, "something else records a serial");

    let touch = squeezed("linux/wayland/seat/touch/mod.rs");
    let down = section(&touch, "fndown(", "fnup(");
    assert!(
        down.contains("latest_input=Some((touch.seat().clone(),serial));"),
        "a touch down doesn't record its serial"
    );
    assert_eq!(touch.matches("latest_input").count(), 1, "something else records a serial");
}
