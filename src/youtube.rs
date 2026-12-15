use super::*;
const PATHS: &[&str] = &[
    "/pagead/",
    "/api/stats/ads",
    "/api/stats/atr",
    "/get_midroll_info",
    "/youtubei/v1/player/ad_break",
    "/youtubei/v1/feedback/ads",
    "/ptracking/ads",
    "/ad_data/",
];
pub fn matches(u: &Url) -> bool {
    matches!(
        u.host_str(),
        Some(
            "youtube.com"
                | "www.youtube.com"
                | "m.youtube.com"
                | "music.youtube.com"
                | "youtube-nocookie.com"
                | "www.youtube-nocookie.com"
        )
    ) && PATHS.iter().any(|prefix| {
        u.path() == *prefix
            || u.path()
                .strip_prefix(prefix)
                .is_some_and(|tail| prefix.ends_with('/') || tail.starts_with('/'))
    })
}
pub fn register(core: &ICoreWebView2) -> windows::core::Result<()> {
    for domain in ["youtube.com", "youtube-nocookie.com"] {
        for path in PATHS {
            unsafe {
                core.AddWebResourceRequestedFilter(
                    &HSTRING::from(format!("https://*{domain}{path}*")),
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                )?;
            }
        }
    }
    Ok(())
}
pub fn apply(view: &WebView, on: bool) {
    let _ = view.evaluate_script(if on {
        "window.__sovaYouTube?.(true)"
    } else {
        "window.__sovaYouTube?.(false)"
    });
}
#[test]
fn targets_ad_paths_only() {
    for raw in [
        "https://www.youtube.com/pagead/interaction",
        "https://m.youtube.com/api/stats/ads?x=3",
        "https://www.youtube-nocookie.com/get_midroll_info?x=1",
    ] {
        assert!(blocked(raw), "{raw}");
    }
    for raw in [
        "https://notyoutube.com/pagead/interaction",
        "https://www.youtube.com/watch?v=ads",
        "https://www.youtube.com/youtubei/v1/player",
        "https://www.youtube.com/api/stats/adsettings",
        "https://www.youtube.com/results?search_query=/pagead/",
        "https://example.googlevideo.com/videoplayback",
    ] {
        assert!(!blocked(raw), "{raw}");
    }
}

#[cfg(test)]
pub fn smoke(
    win: &tao::window::Window,
    events: &tao::event_loop::EventLoop<Msg>,
    root: &std::path::Path,
) {
    use std::sync::mpsc::channel;
    let mut ctx = WebContext::new(Some(root.join("YouTubeTest")));
    let (tx, rx) = channel();
    let (ready, got) = channel();
    let view = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_incognito(true)
        .with_ipc_handler(move |req| {
            if req.body() == "sova-yt-ready" {
                let _ = ready.send(());
            }
        })
        .with_initialization_script(include_str!("youtube.js"))
        .with_on_page_load_handler(move |event, _| {
            if matches!(event, wry::PageLoadEvent::Finished) {
                let _ = tx.send(());
            }
        })
        .build_as_child(win)
        .unwrap();
    filter(
        &view,
        Rc::new(Cell::new(true)),
        crate::Router::new(events.create_proxy(), 1),
    )
    .unwrap();
    view.load_url("https://www.youtube.com/").unwrap();
    webview2_com::wait_with_pump(rx).unwrap();
    assert!(got.try_recv().is_ok(), "YouTube did not initialize");
    for i in 0..25 {
        if i == 0 || got.try_recv().is_ok() {
            apply(&view, true);
        }
        let (send, result) = channel();
        view.evaluate_script_with_callback(r#"[location.host,typeof window.__sovaYouTube,Array.from(document.querySelectorAll('style')).some(s=>s.textContent.includes('ytp-ad-pause-overlay-container')&&s.textContent.includes('ytm-ad-slot-renderer')),!!document.querySelector('ytd-app')]"#,move|s|{let _=send.send(s);}).unwrap();
        let probe = webview2_com::wait_with_pump(result).unwrap();
        println!("YouTube integration: {probe}");
        if probe == r#"["www.youtube.com","function",true,true]"# {
            return;
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    panic!("YouTube shell did not finish loading");
}
