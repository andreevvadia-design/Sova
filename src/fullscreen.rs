use super::*;
use tao::event_loop::EventLoopProxy;
use webview2_com::AcceleratorKeyPressedEventHandler;

// WebView2 handles keyboard input in a child HWND, including when the address
// field or an extension has focus. Dispatch to Tao after returning from COM.
pub fn bind(view: &WebView, proxy: EventLoopProxy<Msg>) -> windows::core::Result<()> {
    let mut token = 0;
    unsafe {
        view.controller().add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut key = 0;
                    args.VirtualKey(&mut key)?;
                    if key == 0x7A {
                        let mut state = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                        args.PhysicalKeyStatus(&mut state)?;
                        args.SetHandled(true)?;
                        if !state.WasKeyDown.as_bool() && !state.IsKeyReleased.as_bool() {
                            let _ = proxy.send_event(Msg::ToggleFullscreen);
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        )
    }
}

pub fn site_bounds(w: f64, h: f64, maximized: bool, full: bool) -> Rect {
    let pad = if maximized || full { 0. } else { 4. };
    let top = if full { 0. } else { 94. };
    let mut area = rect((w - 2. * pad).max(1.), h - pad, top);
    area.position = LogicalPosition::new(pad, top).into();
    area
}

#[test]
fn fullscreen_has_no_toolbar_or_insets() {
    for scale in [1., 1.25, 1.5, 2.] {
        for maximized in [true, false] {
            let area = site_bounds(1920. / scale, 1080. / scale, maximized, true);
            let p = area.position.to_physical::<i32>(scale);
            let s = area.size.to_physical::<i32>(scale);
            assert_eq!((p.x, p.y, s.width, s.height), (0, 0, 1920, 1080));
            let normal = site_bounds(1140., 750., maximized, false);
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
