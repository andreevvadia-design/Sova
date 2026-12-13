use crate::{downloads::Downloads, http, Msg, Tab};
use std::time::{Duration, Instant};
use tao::event_loop::EventLoopProxy;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
use windows::core::{Interface, BOOL};
use wry::WebViewExtWindows;
pub fn check(tabs: &mut [Tab], active: usize, downloads: &Downloads, proxy: &EventLoopProxy<Msg>) {
    let now = Instant::now();
    for (i, t) in tabs.iter_mut().enumerate() {
        let Some(v) = t.view.as_ref() else { continue };
        if i == active
            || !http(&t.url)
            || now.duration_since(t.used) < Duration::from_secs(5)
            || downloads.busy(t.id)
            || now < t.check_after
        {
            continue;
        }
        t.check_after = now + Duration::from_secs(12);

        let Ok(core) = v.webview().cast::<ICoreWebView2_8>() else {
            continue;
        };
        let mut playing = BOOL::default();
        if unsafe { core.IsDocumentPlayingAudio(&mut playing) }.is_err() || playing.as_bool() {
            continue;
        }
        let p = proxy.clone();
        let id = t.id;
        let used = t.used;
        let url = t.url.clone();
        let _ = v.evaluate_script_with_callback("window.__sovaMaySleep?.()===true", move |value| {
            if value == "true" {
                let _ = p.send_event(Msg::Sleep(id, used, url.clone()));
            }
        });
    }
}

// Apply the same settings whichever WebView creates the shared environment first.
pub fn engine<'a>(builder: wry::WebViewBuilder<'a>, eco: bool) -> wry::WebViewBuilder<'a> {
    use wry::WebViewBuilderExtWindows;
    if !eco {
        return builder;
    }
    builder.with_additional_browser_args(concat!(
        "--disable-features=msWebOOUI,msPdfOOUI,BackForwardCache,Prerender2 ",
        "--js-flags=--optimize-for-size"
    ))
}
