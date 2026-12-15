use super::*;
use webview2_com::AcceleratorKeyPressedEventHandler;

// WebView2 handles keyboard input in a child HWND, including when the address
// field or an extension has focus. Dispatch to Tao after returning from COM.
pub fn bind(view: &WebView, proxy: crate::Router) -> windows::core::Result<()> {
    let mut token = 0;
    unsafe {
        view.controller().add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut key = 0;
                    args.VirtualKey(&mut key)?;
                    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
                    let cmd = shortcut(
                        key,
                        GetKeyState(0x11) < 0,
                        GetKeyState(0x10) < 0,
                        GetKeyState(0x12) < 0,
                        GetKeyState(0x59) < 0,
                    );
                    if key == 0x7A || cmd.is_some() {
                        let mut state = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                        args.PhysicalKeyStatus(&mut state)?;
                        args.SetHandled(true)?;
                        if !state.WasKeyDown.as_bool() && !state.IsKeyReleased.as_bool() {
                            let _ = proxy.send_event(
                                cmd.map(Msg::Shortcut).unwrap_or(Msg::ToggleFullscreen),
                            );
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        )
    }
}

pub fn site_bounds(w: f64, h: f64, maximized: bool, full: bool, bar: bool) -> Rect {
    let pad = if maximized || full { 0. } else { 4. };
    let top = if full {
        0.
    } else if bar {
        128.
    } else {
        94.
    };
    let mut area = rect((w - 2. * pad).max(1.), h - pad, top);
    area.position = LogicalPosition::new(pad, top).into();
    area
}

#[test]
fn fullscreen_has_no_toolbar_or_insets() {
    for scale in [1., 1.25, 1.5, 2.] {
        for maximized in [true, false] {
            let area = site_bounds(1920. / scale, 1080. / scale, maximized, true, true);
            let p = area.position.to_physical::<i32>(scale);
            let s = area.size.to_physical::<i32>(scale);
            assert_eq!((p.x, p.y, s.width, s.height), (0, 0, 1920, 1080));
            let normal = site_bounds(1140., 750., maximized, false, false);
            let p = normal.position.to_physical::<i32>(1.);
            let s = normal.size.to_physical::<i32>(1.);
            assert_eq!(
                (p.x, p.y, s.width, s.height),
                if maximized {
                    (0, 94, 1140, 656)
                } else {
                    (4, 94, 1132, 652)
                }
            );
        }
    }
}

// A page can enter HTML fullscreen inside an existing F11 session.
// Leaving the player must restore the previous browser mode.
#[derive(Default)]
pub struct Screen {
    browser: bool,
    restore_maximized: bool,
    pub player: Option<usize>,
}
impl Screen {
    pub fn apply(&mut self, win: &tao::window::Window) {
        if self.active() == win.fullscreen().is_some() {
            return;
        }
        if self.active() {
            // Tao clamps a maximized undecorated client to rcWork, excluding the taskbar.
            // Capture the monitor before restoring the normal window (it can be elsewhere).
            let monitor = win.current_monitor();
            self.restore_maximized = win.is_maximized();
            if self.restore_maximized {
                win.set_maximized(false);
            }
            win.set_fullscreen(Some(tao::window::Fullscreen::Borderless(monitor)));
        } else {
            win.set_fullscreen(None);
            if std::mem::take(&mut self.restore_maximized) {
                win.set_maximized(true);
            }
        }
    }
    pub fn active(&self) -> bool {
        self.browser || self.player.is_some()
    }
    pub fn toggle(&mut self) {
        self.browser = !self.active();
        self.player = None;
    }
}
pub fn exit_player(view: &WebView) {
    let _ = view
        .evaluate_script("if(document.fullscreenElement)document.exitFullscreen().catch(()=>{});");
}
pub fn watch_player(view: &WebView, id: usize, proxy: crate::Router) -> windows::core::Result<()> {
    use webview2_com::ContainsFullScreenElementChangedEventHandler;
    let mut token = 0;
    unsafe {
        view.webview().add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(core) = sender {
                    let mut active = windows::core::BOOL::default();
                    core.ContainsFullScreenElement(&mut active)?;
                    let _ = proxy.send_event(Msg::PlayerFullscreen(id, active.as_bool()));
                }
                Ok(())
            })),
            &mut token,
        )
    }
}
#[test]
fn player_restores_f11() {
    for browser in [true, false] {
        let mut screen = Screen {
            browser,
            restore_maximized: false,
            player: None,
        };
        screen.player = Some(4);
        assert!(screen.active());
        screen.player = None;
        assert_eq!(screen.active(), browser);
        screen.player = Some(4);
        screen.toggle();
        assert!(!screen.active());
    }
}

#[cfg(test)]
pub fn check_native_window(win: &tao::window::Window) {
    win.set_visible(true);
    let mut screen = Screen::default();
    for maximized in [false, true, true, false] {
        win.set_maximized(maximized);
        let before = win.inner_size();
        let m = win.current_monitor().unwrap();
        screen.player = Some(1);
        screen.apply(win);
        let during = (win.inner_position().unwrap(), win.inner_size());
        screen.player = None;
        screen.apply(win);
        assert_eq!(during, (m.position(), m.size()), "maximized={maximized}");
        assert_eq!(win.is_maximized(), maximized);
        assert_eq!(win.inner_size(), before);
        screen.toggle();
        screen.apply(win);
        assert_eq!(win.inner_size(), m.size());
        screen.player = Some(1);
        screen.apply(win);
        screen.player = None;
        screen.apply(win);
        assert_eq!(win.inner_size(), m.size());
        screen.toggle();
        screen.apply(win);
        assert_eq!(win.is_maximized(), maximized);
        assert_eq!(win.inner_size(), before);
    }
    win.set_visible(false);
}
fn shortcut(key: u32, ctrl: bool, shift: bool, alt: bool, y: bool) -> Option<String> {
    if alt && !ctrl {
        return Some(
            match key {
                0x25 => "back",
                0x27 => "forward",
                0x46 => "menu",
                0x44 => "address",
                _ => return None,
            }
            .into(),
        );
    }
    if ctrl && alt {
        return None;
    }
    if !ctrl {
        return match key {
            0x74 => Some("reload".into()),
            0x75 => Some("address".into()),
            _ => None,
        };
    }
    Some(
        match (key, shift) {
            (0x54, true) => "restore",
            (0x54, false) => "new",
            (0x57, false) => "close",
            (0x4e, true) => "incognito",
            (0x4e, false) => "window",
            (0x42, true) => "bookmarkBar",
            (0x4f, true) if !y => "bookmarks",
            (0x44, false) => "bookmark",
            (0x48, false) => "history",
            (0x4c, false) => "address",
            (0x4a, false) => "downloads",
            (0x52, false) => "reload",
            (0x09, true) | (0x21, _) => "prevTab",
            (0x09, false) | (0x22, _) => "nextTab",
            (0x31..=0x39, false) => return Some(format!("number {}", key - 0x30)),
            (0xbb, _) | (0x6b, _) => "zoomIn",
            (0xbd, _) | (0x6d, _) => "zoomOut",
            (0x30, false) => "zoomReset",
            _ => return None,
        }
        .into(),
    )
}
#[test]
fn accelerators() {
    assert_eq!(
        shortcut(0x54, true, true, false, false).as_deref(),
        Some("restore")
    );
    assert_eq!(
        shortcut(0x09, true, true, false, false).as_deref(),
        Some("prevTab")
    );
    assert_eq!(shortcut(0x4f, true, true, false, true), None);
    assert_eq!(
        shortcut(0x4f, true, true, false, false).as_deref(),
        Some("bookmarks")
    );
    assert_eq!(shortcut(0x4c, true, false, true, false), None);
}
