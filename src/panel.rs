use super::*;
use serde_json::{json, Value};
use std::path::Path;
use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use webview2_com::AcceleratorKeyPressedEventHandler;

pub struct Panel {
    pub view: WebView,
    pub key: String,
    pub generation: u64,
    pub anchor: f64,
}
pub fn bounds(win: &Window, anchor: f64, width: f64, height: f64) -> Rect {
    let size = win.inner_size().to_logical::<f64>(win.scale_factor());
    let width = width.clamp(180., 800.).min(size.width - 12.);
    let height = height.clamp(72., 760.).min(size.height - 102.);
    Rect {
        position: LogicalPosition::new((anchor - width).clamp(6., size.width - width - 6.), 94.)
            .into(),
        size: LogicalSize::new(width, height).into(),
    }
}
pub fn update(
    ui: &WebView,
    view: Option<&Panel>,
    manager: &manager::Manager,
    path: &Path,
    accent: &Value,
) {
    let data = menu(manager, path, accent);
    let _ = ui.evaluate_script(&format!("toolbar({data})"));
    if let Some(p) = view {
        if p.key == "*" {
            let _ = p.view.evaluate_script(&format!("draw({data})"));
        }
        let _ = ui.evaluate_script(&format!("markTools({})", json!(p.key)));
    }
}
fn pins(path: &Path) -> Vec<String> {
    fs::read(path)
        .ok()
        .and_then(|d| serde_json::from_slice(&d).ok())
        .unwrap_or_else(|| vec!["eimadpbcbfnmbkopoojfekhnkhdbieeh".into()])
}
pub fn toggle(path: &Path, key: &str) {
    let mut items = pins(path);
    if items.iter().any(|s| s == key) {
        items.retain(|s| s != key)
    } else {
        items.push(key.into())
    }
    let _ = settings::save(path, &json!(items));
}
fn menu(manager: &manager::Manager, path: &Path, accent: &Value) -> Value {
    let keys = pins(path);
    let mut items = manager.list();
    for row in items.as_array_mut().unwrap() {
        row["pinned"] = json!(keys.iter().any(|s| row["folder"] == *s));
    }
    let colors = ["#b9afff", "#80d7ff", "#80dfbe", "#ffb69a", "#f2a8d0"];
    json!({"items":items,"accent":colors[accent.as_u64().unwrap_or(0).min(4) as usize]})
}
impl Panel {
    pub fn new(
        win: &Window,
        env: ICoreWebView2Environment,
        proxy: EventLoopProxy<Msg>,
        generation: u64,
        anchor: f64,
        key: &str,
        url: &str,
        count: usize,
    ) -> wry::Result<Self> {
        let quick = key == "*";
        let ipc = proxy.clone();
        let link = proxy.clone();
        let mut builder = WebViewBuilder::new()
            .with_environment(env)
            .with_bounds(if quick {
                bounds(win, anchor, 326., 140. + 44. * count.max(1) as f64)
            } else {
                bounds(win, anchor, 360., 560.)
            })
            .with_ipc_handler(move |r| {
                let s = r.body();
                if quick || s.starts_with("size ") {
                    let _ = ipc.send_event(Msg::Panel(generation, s.clone()));
                }
            })
            .with_new_window_req_handler(move |url, _| {
                if http(&url) {
                    let _ = link.send_event(Msg::Open(url));
                }
                NewWindowResponse::Deny
            });
        if quick {
            builder = builder
                .with_html(include_str!("quick.html"))
                .with_navigation_handler(|s| !http(&s));
        } else {
            let prefix = format!("{}/", url.split('/').take(3).collect::<Vec<_>>().join("/"));
            let redirect = proxy.clone();
            builder = builder
                .with_browser_extensions_enabled(true)
                .with_navigation_handler(move |s| {
                    if http(&s) {
                        let _ = redirect.send_event(Msg::Open(s));
                        return false;
                    }
                    s == "about:blank" || s.starts_with(&prefix)
                })
                .with_initialization_script(include_str!("size.js"))
                .with_url(url);
        }
        let view = builder.build_as_child(win)?;

        unsafe {
            let mut token = 0;
            let _ = view.controller().add_AcceleratorKeyPressed(
                &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut k = 0;
                        args.VirtualKey(&mut k)?;
                        if k == 27 {
                            args.SetHandled(true)?;
                            let _ = proxy.send_event(Msg::Panel(generation, "dismiss".into()));
                        }
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
        let _ = view.focus();
        Ok(Self {
            view,
            key: key.to_owned(),
            generation,
            anchor,
        })
    }
}
