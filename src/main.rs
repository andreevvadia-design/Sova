#![windows_subsystem = "windows"]
mod appearance;
mod downloads;
mod fullscreen;
mod instance;
mod library;
mod memory;
mod private;
use std::time::{Duration, Instant};
mod manager;
mod panel;
mod settings;
mod store;
mod suggest;
mod update;
mod youtube;
use serde_json::json;
use std::{cell::Cell, env, fs, process::Command, rc::Rc};
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use url::Url;
use webview2_com::{
    take_pwstr, Microsoft::Web::WebView2::Win32::*, WebResourceRequestedEventHandler,
};
use windows::core::{HSTRING, PWSTR};
use wry::{
    dpi::{LogicalPosition, LogicalSize},
    MemoryUsageLevel, NewWindowResponse, Rect, WebContext, WebView, WebViewBuilder,
    WebViewBuilderExtWindows, WebViewExtWindows,
};
const LIST: &str = include_str!("domains.txt");
fn blocked(uri: &str) -> bool {
    let Ok(u) = Url::parse(uri) else { return false };
    let host = u.host_str().unwrap_or("").trim_end_matches('.');
    youtube::matches(&u)
        || LIST
            .lines()
            .any(|d| host == d || host.strip_suffix(d).is_some_and(|s| s.ends_with('.')))
}
fn filter(v: &WebView, on: Rc<Cell<bool>>, proxy: crate::Router) -> windows::core::Result<()> {
    let core = v.webview();
    let env = v.environment();
    unsafe {
        youtube::register(&core)?;
        for d in LIST.lines() {
            core.AddWebResourceRequestedFilter(
                &HSTRING::from(format!("*://*{d}/*")),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            )?;
        }
        let mut token = 0;
        core.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(a) = args.filter(|_| on.get()) {
                    let mut p = PWSTR::null();
                    a.Request()?.Uri(&mut p)?;
                    let uri = take_pwstr(p);
                    if blocked(&uri) {
                        a.SetResponse(&env.CreateWebResourceResponse(
                            None,
                            403,
                            &HSTRING::from("Blocked"),
                            &HSTRING::from("Cache-Control: no-store"),
                        )?)?;
                        let _ = proxy.send_event(Msg::Hit);
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    Ok(())
}
fn http(s: &str) -> bool {
    Url::parse(s).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
}
fn address_candidate(input: &str) -> String {
    let s = input.trim();
    if http(s) {
        return s.into();
    }
    if !s.contains(char::is_whitespace)
        && (s.split('/').next().unwrap().contains('.') || s.starts_with("localhost"))
    {
        let u = format!("https://{s}");
        if http(&u) {
            return u;
        }
    }
    String::new()
}
fn address(input: &str, adult: bool) -> String {
    let direct = address_candidate(input);
    if !direct.is_empty() {
        return direct;
    }
    let s = input.trim();
    let mut u = Url::parse("https://www.google.com/search").unwrap();
    u.query_pairs_mut().append_pair("q", s);
    if adult {
        u.query_pairs_mut().append_pair("safe", "off");
    }
    u.into()
}
enum Msg {
    External(String),
    Routed(usize, Box<Msg>),
    NewWindow,
    Take(usize, String),
    Detach(String, usize, isize),
    TearOff(String, i32, i32),
    Receive(Option<(i32, i32)>),
    Shortcut(String),
    Update(update::Event),
    ToggleFullscreen,
    PlayerFullscreen(usize, bool),
    Tick,
    Transfer,
    ForgetDownload(Option<u64>),
    HistoryChanged(bool),
    ClearFailed,
    DownloadStarted,
    DownloadError,
    Sleep(usize, Instant, String),
    Ui(String),
    Title(usize, String),
    Url(usize, String),
    PrivateOpen(String),
    Open(String),
    Suggestions(usize, u64, Vec<String>),
    Youtube(usize),
    Hit,
    Manager(String),
    RefreshExtensions,
    VolumeStatus(u64, u32, String),
    Panel(u64, String),
    Package(Result<store::Package, String>),
}
struct Tab {
    route: Option<Router>,
    drag: String,
    used: Instant,
    check_after: Instant,
    id: usize,
    title: String,
    url: String,
    incognito: bool,
    volume: u32,
    pinned: bool,
    view: Option<WebView>,
}
impl Tab {
    fn normal_view(&self) -> Option<&WebView> {
        self.view.as_ref().filter(|_| !self.incognito)
    }
    fn new(id: usize) -> Self {
        Self {
            route: None,
            drag: {
                use std::hash::{BuildHasher, RandomState};
                format!(
                    "{:016x}{:016x}",
                    RandomState::new().hash_one(id),
                    RandomState::new().hash_one(id)
                )
            },
            id,
            used: Instant::now(),
            check_after: Instant::now(),
            title: "Новая вкладка".into(),
            url: String::new(),
            incognito: false,
            volume: 100,
            pinned: false,
            view: None,
        }
    }
}
fn rect(w: f64, h: f64, y: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(0., y).into(),
        size: LogicalSize::new(w, (h - y).max(1.)).into(),
    }
}
fn close_tab(tabs: &mut Vec<Tab>, idx: usize, active: usize, seq: &mut usize) -> usize {
    tabs.remove(idx);
    if tabs.is_empty() {
        *seq += 1;
        tabs.push(Tab::new(*seq));
        return 0;
    }
    if idx < active || active == tabs.len() {
        active - 1
    } else {
        active
    }
}
fn startup_url(s: String) -> Option<String> {
    if http(&s) {
        return Some(s);
    }
    let path = std::path::Path::new(&s);
    if path.is_absolute()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "html" | "htm"))
        && path.is_file()
    {
        return Url::from_file_path(path).ok().map(Into::into);
    }
    None
}
fn shell_html() -> String {
    include_str!("ui.html")
        .replace("<!--SHELF-->", include_str!("library.html"))
        .replace("/*SHELF*/", include_str!("library.js"))
        .replace("/*SUGGEST*/", include_str!("suggest.js"))
        .replace("<!--DOWNLOADS-->", include_str!("downloads.html"))
        .replace("/*DOWNLOADS*/", include_str!("downloads.js"))
        .replace("/*TOOLS*/", include_str!("tools.js"))
        .replace("<!--STORE-->", include_str!("store.html"))
        .replace("/*STORE*/", include_str!("store.js"))
        .replace("<!--SETTINGS-->", include_str!("settings.html"))
        .replace("/*SETTINGS*/", include_str!("settings.js"))
        .replace("<!--UPDATE-->", include_str!("update.html"))
        .replace("/*UPDATE*/", include_str!("update.js"))
        .replace("/*MANAGE_CSS*/", include_str!("manage.css"))
        .replace("/*MANAGE_JS*/", include_str!("manage.js"))
        .replace("/*OWL*/", include_str!("owl.js"))
        .replace("/*EXTRA*/", include_str!("extra.js"))
        .replace(
            "SEARCH_ORIGINS",
            &json!(appearance::SEARCH_ORIGINS).to_string(),
        )
        .replace("SEARCH_PATHS", &json!(appearance::SEARCH_PATHS).to_string())
        .replace("ICON64", include_str!("icon.txt"))
}

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use tao::platform::windows::WindowExtWindows;
#[derive(Clone)]
struct Router {
    bus: tao::event_loop::EventLoopProxy<Msg>,
    dest: Arc<AtomicUsize>,
}
impl Router {
    fn new(bus: tao::event_loop::EventLoopProxy<Msg>, id: usize) -> Self {
        Self {
            bus,
            dest: Arc::new(AtomicUsize::new(id)),
        }
    }
    fn send_event(&self, msg: Msg) -> Result<(), ()> {
        self.bus
            .send_event(Msg::Routed(
                self.dest.load(Ordering::Relaxed),
                Box::new(msg),
            ))
            .map_err(|_| ())
    }
}
type Handler = Box<dyn for<'a> FnMut(Event<'a, Msg>, &mut ControlFlow)>;
type WindowEntry = (tao::window::WindowId, isize, Handler);
#[derive(Clone)]
struct Shared {
    transfer: Rc<std::cell::RefCell<Option<Tab>>>,
    library: Rc<std::cell::RefCell<library::Library>>,
    downloads: downloads::Downloads,
}
fn main() {
    let root = std::path::PathBuf::from(env::var_os("LOCALAPPDATA").unwrap()).join("Sova");
    let events = EventLoopBuilder::<Msg>::with_user_event().build();
    let bus = events.create_proxy();
    let relay = bus.clone();
    if instance::route(&root, env::args().nth(1).filter(|s| http(s)), move |s| {
        relay.send_event(Msg::External(s)).is_ok()
    })
    .unwrap_or(false)
    {
        return;
    }
    let mut focused = 1;
    let shared = Shared {
        transfer: Default::default(),
        library: Rc::new(std::cell::RefCell::new(library::Library::new(root.clone()))),
        downloads: downloads::Downloads::new(root.join("downloads.json")),
    };

    let mut windows = std::collections::BTreeMap::new();
    let mut last = 1;
    windows.insert(
        last,
        build_window(
            &events,
            Router::new(bus.clone(), last),
            last,
            shared.clone(),
        ),
    );
    events.run(move |event, target, flow| {
        *flow = ControlFlow::Wait;
        let (dest, ev) = match event {
            Event::UserEvent(Msg::External(url)) => {
                let dest = if windows.contains_key(&focused) {
                    focused
                } else {
                    let Some(&key) = windows.keys().next_back() else {
                        return;
                    };
                    key
                };
                (dest, Event::UserEvent(Msg::External(url)))
            }
            Event::UserEvent(Msg::Routed(dest, msg)) => match *msg {
                Msg::HistoryChanged(clear_all) => {
                    for (_, _, run) in windows.values_mut() {
                        run(Event::UserEvent(Msg::HistoryChanged(clear_all)), flow)
                    }
                    return;
                }
                Msg::Manager(message) if !message.is_empty() => {
                    for (&other, (_, _, run)) in windows.iter_mut() {
                        if other != dest {
                            run(Event::UserEvent(Msg::RefreshExtensions), flow)
                        }
                    }
                    (dest, Event::UserEvent(Msg::Manager(message)))
                }
                Msg::NewWindow => {
                    last += 1;
                    windows.insert(
                        last,
                        build_window(target, Router::new(bus.clone(), last), last, shared.clone()),
                    );
                    return;
                }
                Msg::TearOff(token, x, y) => {
                    if !windows.contains_key(&dest) {
                        return;
                    }
                    last += 1;
                    let entry =
                        build_window(target, Router::new(bus.clone(), last), last, shared.clone());
                    let run = &mut windows.get_mut(&dest).unwrap().2;
                    run(Event::UserEvent(Msg::Detach(token, last, entry.1)), flow);
                    if shared.transfer.borrow().is_none() {
                        return;
                    }
                    windows.insert(last, entry);
                    (last, Event::UserEvent(Msg::Receive(Some((x, y)))))
                }
                Msg::Take(source, key) => {
                    if source == dest {
                        return;
                    }
                    let Some(&(_, hwnd, _)) = windows.get(&dest) else {
                        return;
                    };
                    let Some((_, _, run)) = windows.get_mut(&source) else {
                        return;
                    };
                    run(Event::UserEvent(Msg::Detach(key, dest, hwnd)), flow);
                    if shared.transfer.borrow().is_none() {
                        return;
                    }
                    (dest, Event::UserEvent(Msg::Receive(None)))
                }
                msg => (dest, Event::UserEvent(msg)),
            },
            Event::WindowEvent { window_id, .. } => {
                let Some((&dest, _)) = windows.iter().find(|(_, w)| w.0 == window_id) else {
                    return;
                };
                if matches!(
                    &event,
                    Event::WindowEvent {
                        event: WindowEvent::Focused(true),
                        ..
                    }
                ) {
                    focused = dest;
                }
                (dest, event)
            }
            _ => return,
        };
        if let Some((_, _, run)) = windows.get_mut(&dest) {
            run(ev, flow)
        }
        if *flow == ControlFlow::Exit {
            windows.remove(&dest);
            if !windows.is_empty() {
                *flow = ControlFlow::Wait
            }
        }
    });
}
fn build_window(
    event_loop: &tao::event_loop::EventLoopWindowTarget<Msg>,
    base: Router,
    key: usize,
    shared: Shared,
) -> WindowEntry {
    let downloads = shared.downloads;
    let launch = (key == 1).then(|| env::args().nth(1)).flatten();

    let root = std::path::PathBuf::from(env::var_os("LOCALAPPDATA").unwrap()).join("Sova");

    let ext = root.join("Extensions");
    fs::create_dir_all(&ext).unwrap();
    let path = root.join("settings.json");
    let mut prefs = settings::load(&path);
    let mut ready = false;
    let mut waiting = Vec::new();
    let mut modal = false;
    let mut updater = update::Updater::default();

    let mut retired: Vec<Tab> = vec![];
    let mut pending: Option<store::Package> = None;
    let mut downloading = false;
    let separate = fs::read_dir(&ext)
        .unwrap()
        .flatten()
        .any(|e| e.path().join("manifest.json").is_file());
    let mut shell = WebContext::new(Some(root.join(if separate { "Shell" } else { "Profile" })));
    let mut isolated = WebContext::new(Some(root.join("InPrivate")));
    let mut profile = WebContext::new(Some(root.join("Profile")));

    let win = WindowBuilder::new()
        .with_visible(false)
        .with_decorations(false)
        .with_background_color((21, 22, 26, 255))
        .with_title("Sova")
        .with_window_icon(
            tao::window::Icon::from_rgba(include_bytes!("owl.rgba").to_vec(), 128, 128).ok(),
        )
        .with_inner_size(tao::dpi::LogicalSize::new(1140., 750.))
        .with_min_inner_size(tao::dpi::LogicalSize::new(560., 380.))
        .build(&event_loop)
        .unwrap();
    let proxy = base.clone();
    let eco_start = prefs["eco"] == true;
    let ui = memory::engine(WebViewBuilder::new_with_web_context(&mut shell), eco_start)
        .with_browser_extensions_enabled(!separate)
        .with_html(shell_html())
        .with_ipc_handler(move |r| {
            let _ = proxy.send_event(Msg::Ui(r.body().clone()));
        })
        .with_bounds(rect(1140., 750., 0.))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .build_as_child(&win)
        .unwrap();
    let proxy = base.clone();

    let mut screen = fullscreen::Screen::default();
    let _ = fullscreen::bind(&ui, proxy.clone());
    let _ = ui.set_memory_usage_level(MemoryUsageLevel::Low);
    let manager = manager::Manager::new(ext.clone(), proxy.clone());
    let mut host: Option<WebView> = None;
    let mut attached = false;
    let pins = root.join("pinned.json");
    let mut fly: Option<panel::Panel> = None;
    let mut ac_draw = String::new();
    let mut generation = 0u64;
    let mut pending_launch: Option<(String, String)> = None;
    if separate {
        host = manager.start_host(&mut profile, &win, eco_start);
        attached = host.is_some();
    }
    let on = Rc::new(Cell::new(prefs["block"] == true));
    let (mut tabs, mut active, mut seq, mut hits) =
        (vec![Tab::new(key << 32)], 0usize, key << 32, 0usize);
    let lifetime = Arc::new(());
    let weak = Arc::downgrade(&lifetime);
    let timer = proxy.clone();
    let polling = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let fast = polling.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(
            if fast.load(std::sync::atomic::Ordering::Relaxed) {
                350
            } else {
                1800
            },
        ));
        if weak.upgrade().is_none() || timer.send_event(Msg::Tick).is_err() {
            break;
        }
    });
    (
        win.id(),
        win.hwnd(),
        Box::new(move |event, flow| {
            let _ = &lifetime;
            let mut lib = shared.library.borrow_mut();
            *flow = ControlFlow::Wait;
            let old_id = tabs[active].id;
            let mut navigate = None;
            let mut layout = false;
            if matches!(&event, Event::UserEvent(Msg::Ui(_) | Msg::Open(_))) {
                pending_launch = None;
            }
            let dismiss = matches!(
                &event,
                Event::UserEvent(
                    Msg::Open(_) | Msg::ToggleFullscreen | Msg::PlayerFullscreen(_, true)
                )
            ) || matches!(&event,Event::UserEvent(Msg::Ui(s)) if !s.starts_with("quick ")&&!s.starts_with("flyout ")&&!s.starts_with("zoom")&&!s.starts_with("ac"));
            if dismiss && fly.as_ref().is_some_and(|p| p.key == "ac") {
                let _ = ui.evaluate_script("ac.close()");
            }
            if dismiss && fly.take().is_some() {
                let _ = ui.evaluate_script("markTools('')");
            }
            if matches!(&event,Event::UserEvent(Msg::Ui(s)) if s=="outside") {
                return;
            }
            match event {
                Event::WindowEvent {
                    event: WindowEvent::CloseRequested,
                    ..
                } => {
                    lib.flush(&tabs, true);
                    *flow = ControlFlow::Exit;
                    return;
                }
                Event::WindowEvent {
                    event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. },
                    ..
                } => layout = true,
                Event::UserEvent(msg) => match msg {
                    Msg::Routed(..) | Msg::NewWindow | Msg::Take(..) => return,
                    Msg::Detach(token, dest, hwnd) => {
                        let Some(i) = tabs.iter().position(|t| t.drag == token) else {
                            return;
                        };
                        if let Some(v) = &tabs[i].view {
                            if v.reparent(hwnd).is_err() {
                                return;
                            }
                        }
                        let moved = std::mem::replace(&mut tabs[i], Tab::new(0));
                        if let Some(route) = &moved.route {
                            route.dest.store(dest, Ordering::Relaxed)
                        }
                        *shared.transfer.borrow_mut() = Some(moved);
                        active = close_tab(&mut tabs, i, active, &mut seq);
                        layout = true;
                    }
                    Msg::TearOff(..) => return,
                    Msg::Receive(point) => {
                        let Some(t) = shared.transfer.borrow_mut().take() else {
                            return;
                        };
                        fly = None;
                        if let Some((x, y)) = point {
                            // A newly created window has only its initial blank tab.
                            tabs.clear();
                            let mut pos = tao::dpi::PhysicalPosition::new(x - 100, y - 18);
                            for m in win.available_monitors() {
                                let p = m.position();
                                let size = m.size();
                                let right = p.x + size.width as i32;
                                let bottom = p.y + size.height as i32;
                                if (p.x..right).contains(&x) && (p.y..bottom).contains(&y) {
                                    let w = win.outer_size();
                                    pos.x = pos.x.clamp(p.x, (right - w.width as i32).max(p.x));
                                    pos.y = pos.y.clamp(p.y, (bottom - w.height as i32).max(p.y));
                                    break;
                                }
                            }
                            win.set_outer_position(pos);
                        }
                        active = if t.pinned {
                            tabs.iter().take_while(|t| t.pinned).count()
                        } else {
                            tabs.len()
                        };
                        tabs.insert(active, t);
                        win.set_focus();
                        if let Some(v) = &tabs[active].view {
                            let _ = v.focus();
                        }
                        layout = true;
                    }
                    Msg::Shortcut(cmd) => {
                        if !modal {
                            if screen.active() && matches!(cmd.as_str(), "address" | "menu") {
                                let _ = proxy.send_event(Msg::ToggleFullscreen);
                            }
                            let _ = proxy.send_event(Msg::Ui(cmd));
                        }
                        return;
                    }
                    Msg::Update(result) => {
                        updater.finished(result, &ui, prefs["autoUpdate"] == true);
                        return;
                    }
                    Msg::ToggleFullscreen => {
                        pending_launch = None;
                        if screen.player.is_some() {
                            if let Some(view) = &tabs[active].view {
                                fullscreen::exit_player(view);
                            }
                        }
                        screen.toggle();
                        if let Some(view) = tabs[active].view.as_ref().filter(|_| !modal) {
                            let _ = view.focus();
                        } else {
                            let _ = ui.focus();
                        }
                        layout = true;
                    }
                    Msg::PlayerFullscreen(id, enter) => {
                        if id != tabs[active].id || modal || tabs[active].view.is_none() {
                            if enter {
                                if let Some(view) = tabs
                                    .iter()
                                    .find(|t| t.id == id)
                                    .and_then(|t| t.view.as_ref())
                                {
                                    fullscreen::exit_player(view);
                                }
                            }
                            return;
                        }
                        screen.player = enter.then_some(id);
                        layout = true;
                    }
                    Msg::Transfer | Msg::Tick => {
                        lib.flush(&tabs, false);
                        let jobs = downloads.active_count();
                        if jobs > 0 {
                            downloads.update(&ui, false);
                            if downloads.active_count() != jobs {
                                let _ = proxy.send_event(Msg::HistoryChanged(false));
                            }
                            if let Some(p) = fly.as_ref().filter(|p| p.key == ":") {
                                downloads.preview(p, &prefs["color"]);
                            }
                        }
                        polling.store(downloads.running(), std::sync::atomic::Ordering::Relaxed);
                        retired.retain(|t| downloads.busy(t.id));
                        if prefs["eco"] == true {
                            memory::check(&mut tabs, active, &downloads, &proxy)
                        }
                        return;
                    }
                    Msg::Sleep(id, used, url) => {
                        if tabs[active].id == id || prefs["eco"] != true || downloads.busy(id) {
                            return;
                        }
                        if let Some(t) = tabs
                            .iter_mut()
                            .find(|t| t.id == id && t.used == used && t.url == url)
                        {
                            t.view = None
                        }
                    }
                    Msg::ForgetDownload(id) => {
                        downloads.update(&ui, true);
                        if downloads.forget(id).is_err() {
                            let _ = ui.evaluate_script(
                                "downloadNotice('Не удалось сохранить изменения истории загрузок')",
                            );
                            let _ = proxy.send_event(Msg::Ui("downloads".into()));
                            return;
                        }
                        let _ = proxy.send_event(Msg::HistoryChanged(id.is_none()));
                        if id.is_none() {
                            // The shell can be running in its own profile. Clear the site profile.
                            if separate
                                && host.is_none()
                                && !tabs.iter().any(|t| t.normal_view().is_some())
                            {
                                host = manager.start_host(&mut profile, &win, eco_start);
                                attached = host.is_some();
                            }
                            let view = if separate {
                                tabs.iter().find_map(Tab::normal_view).or(host.as_ref())
                            } else {
                                Some(&ui)
                            };
                            let notify = proxy.clone();
                            if !view.is_some_and(|v| {
                                downloads::clear_native(v, move |ok| {
                                    if !ok {
                                        let _ = notify.send_event(Msg::ClearFailed);
                                    }
                                })
                                .is_ok()
                            }) {
                                let _ = proxy.send_event(Msg::ClearFailed);
                            }
                        }
                        return;
                    }
                    Msg::HistoryChanged(clear_all) => {
                        if clear_all {
                            let _ = ui.evaluate_script("historyCleared()");
                        }
                        downloads.update(&ui, true);
                        if let Some(p) = fly.as_ref().filter(|p| p.key == ":") {
                            downloads.preview(p, &prefs["color"]);
                        }
                        return;
                    }
                    Msg::ClearFailed => {
                        let _=ui.evaluate_script("downloadNotice('Список Sova очищен. Не удалось очистить журнал загрузок WebView2.')");
                        let _ = proxy.send_event(Msg::Ui("downloads".into()));
                        return;
                    }
                    Msg::DownloadStarted => {
                        let _ = ui.evaluate_script("flyDownload()");
                        return;
                    }
                    Msg::DownloadError => {
                        let _=ui.evaluate_script("downloadNotice('Не удалось выбрать путь для сохранения. Проверьте папку загрузок.')");
                        let _ = proxy.send_event(Msg::Ui("downloads".into()));
                        return;
                    }

                    Msg::VolumeStatus(g, n, status) => {
                        if let Some(p) = fly.as_ref().filter(|p| {
                            p.generation == g && p.key == panel::VOLUME && tabs[active].volume == n
                        }) {
                            let text = match status.trim_matches('"') {
                                "empty" => "Запустите аудио или видео на странице",
                                "media" if n > 100 => {
                                    "Этот источник не поддерживает усиление выше 100%"
                                }
                                "media" | "boost" => "Регулятор Sova · для аудио и видео страницы",
                                _ => "На этой странице управление звуком недоступно",
                            };
                            let _ = p.view.evaluate_script(&format!(
                                "document.querySelector('small').textContent={}",
                                json!(text)
                            ));
                        }
                        return;
                    }
                    Msg::Panel(g, s) => {
                        let Some(current) = fly.as_ref().filter(|f| f.generation == g) else {
                            return;
                        };
                        let (cmd, key) = s.split_once(' ').unwrap_or((&s, ""));
                        match cmd {
                            "ready" if current.key == panel::VOLUME => {
                                let _ = current.view.evaluate_script(&format!(
                                    "draw({},{})",
                                    tabs[active].volume,
                                    json!(panel::accent_color(&prefs["color"]))
                                ));
                            }
                            "volume" if current.key == panel::VOLUME => {
                                let Ok(n) = key.parse::<u32>() else { return };
                                if n > 600 {
                                    return;
                                }
                                if tabs[active].incognito || tabs[active].view.is_none() {
                                    let _=current.view.evaluate_script("draw(100);document.querySelector('small').textContent='Откройте сайт в обычной вкладке'");
                                    return;
                                }
                                tabs[active].volume = n;
                                let v = tabs[active].view.as_ref().unwrap();
                                let _ = v.evaluate_script(include_str!("volume.js"));
                                let sender = proxy.clone();
                                let _ = v.evaluate_script_with_callback(
                                    &format!("window.__sovaVolume?.({n})"),
                                    move |status| {
                                        let _ = sender.send_event(Msg::VolumeStatus(g, n, status));
                                    },
                                );
                            }
                            "ready" if current.key == "ac" => {
                                let _ = current.view.evaluate_script(&ac_draw);
                            }
                            "choose" if current.key == "ac" => {
                                if let Some((n, i)) = key.split_once(' ').and_then(|(n, i)| {
                                    Some((n.parse::<u64>().ok()?, i.parse::<usize>().ok()?))
                                }) {
                                    let _ = ui.evaluate_script(&format!("ac.choose({n},{i})"));
                                }
                            }
                            "ready" if current.key == "menu" => {
                                let mut zoom = 1.;
                                if let Some(v) = &tabs[active].view {
                                    unsafe {
                                        let _ = v.controller().ZoomFactor(&mut zoom);
                                    }
                                }
                                let _ = current.view.evaluate_script(&format!(
                                    "init({},{},{},{},{},{})",
                                    json!(panel::accent_color(&prefs["color"])),
                                    (zoom * 100.).round(),
                                    tabs[active].pinned,
                                    !lib.closed.is_empty(),
                                    tabs[active].view.is_some(),
                                    http(&tabs[active].url)
                                ));
                            }
                            "action" if current.key == "menu" => {
                                if matches!(
                                    key,
                                    "new"
                                        | "window"
                                        | "incognito"
                                        | "history"
                                        | "bookmarks"
                                        | "downloads"
                                        | "restore"
                                        | "duplicate"
                                        | "pinTab"
                                        | "settingsPage"
                                        | "extensionsPage"
                                        | "full"
                                        | "zoomIn"
                                        | "zoomOut"
                                        | "zoomReset"
                                        | "exit"
                                ) {
                                    let _ = proxy.send_event(Msg::Ui(key.into()));
                                }
                            }
                            "ready" if current.key == ":" => {
                                downloads.preview(current, &prefs["color"])
                            }
                            "allFiles" if current.key == ":" => {
                                let _ = proxy.send_event(Msg::Ui("downloads".into()));
                            }
                            "fileAction" if current.key == ":" => {
                                let (action, id) = key.split_once(' ').unwrap_or((key, "0"));
                                match action {
                                    "clear" => {
                                        let _ = proxy.send_event(Msg::ForgetDownload(None));
                                    }
                                    "forget" => {
                                        if let Ok(id) = id.parse() {
                                            let _ = proxy.send_event(Msg::ForgetDownload(Some(id)));
                                        }
                                    }
                                    _ => downloads.command(action, id.parse().unwrap_or(0), &ui),
                                }
                                downloads.preview(current, &prefs["color"]);
                            }
                            "ready" => {
                                panel::update(&ui, fly.as_ref(), &manager, &pins, &prefs["color"])
                            }
                            "size" => {
                                if let Some((w, h)) = key.split_once(' ') {
                                    if let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>()) {
                                        let _ = current.view.set_bounds(panel::bounds(
                                            &win,
                                            current.anchor,
                                            w as f64,
                                            h as f64,
                                        ));
                                        current.round_downloads(&win);
                                    }
                                }
                            }
                            "pin" => {
                                panel::toggle(&pins, key);
                                panel::update(&ui, fly.as_ref(), &manager, &pins, &prefs["color"]);
                            }
                            "launch" | "manage" | "add" | "dismiss" => {
                                fly = None;
                                let _ = ui.evaluate_script("markTools('')");
                                if cmd == "launch" {
                                    let _ =
                                        ui.evaluate_script(&format!("launchAt({})", json!(key)));
                                }
                                if cmd == "manage" || cmd == "add" {
                                    let _ = ui.evaluate_script(&format!(
                                        "quickManage({},{})",
                                        json!(key),
                                        cmd == "add"
                                    ));
                                }
                            }
                            _ => {}
                        }
                        return;
                    }
                    Msg::RefreshExtensions => {
                        let view = if !separate {
                            Some(&ui)
                        } else {
                            tabs.iter().find_map(Tab::normal_view).or(host.as_ref())
                        };
                        if let Some(v) = view {
                            let _ = manager.sync(v, false);
                        } else {
                            panel::update(&ui, fly.as_ref(), &manager, &pins, &prefs["color"]);
                        }
                        return;
                    }
                    Msg::Manager(message) => {
                        if let Some((key, request)) = &pending_launch {
                            if manager.resolved(key) {
                                let _ = proxy.send_event(Msg::Ui(request.clone()));
                                pending_launch = None;
                            }
                        }
                        panel::update(&ui, fly.as_ref(), &manager, &pins, &prefs["color"]);
                        let _ = ui.evaluate_script(&format!(
                            "showInstalled({},{})",
                            manager.list(),
                            json!(message)
                        ));
                        return;
                    }
                    Msg::Package(result) => {
                        downloading = false;
                        match result {
                            Ok(package) => {
                                let _ = ui.evaluate_script(&format!("review({})", package.info));
                                pending = Some(package);
                            }
                            Err(reason) => {
                                let _ = ui.evaluate_script(&format!("progress({})", json!(reason)));
                            }
                        }
                        return;
                    }
                    Msg::Suggestions(id, ticket, rows) => {
                        if tabs[active].id == id
                            && !tabs[active].incognito
                            && prefs["suggestions"] == true
                        {
                            let _ = ui
                                .evaluate_script(&format!("ac.receive({ticket},{})", json!(rows)));
                        }
                        return;
                    }
                    Msg::Youtube(id) => {
                        if let Some(v) = tabs
                            .iter()
                            .find(|t| t.id == id)
                            .and_then(|t| t.view.as_ref())
                        {
                            youtube::apply(v, on.get());
                        }
                        return;
                    }
                    Msg::Hit => {
                        hits += 1;

                        let _ = ui.evaluate_script(&format!("count({hits})"));
                        return;
                    }
                    Msg::Title(id, s) => {
                        if let Some(t) = tabs.iter_mut().find(|t| t.id == id && t.view.is_some()) {
                            t.title = s
                        }
                    }
                    Msg::Url(id, s) => {
                        if let Some(t) = tabs.iter_mut().find(|t| t.id == id && t.view.is_some()) {
                            if let Some(v) = &t.view {
                                if t.volume != 100 {
                                    let _ = v.evaluate_script(include_str!("volume.js"));
                                    let _ = v.evaluate_script(&format!(
                                        "window.__sovaVolume?.({})",
                                        t.volume
                                    ));
                                }
                                appearance::apply(v, &s, &prefs);
                                if s.starts_with("https://www.youtube.com/") {
                                    youtube::apply(v, on.get());
                                }
                            }
                            t.url = s;
                            if prefs["keepHistory"] == true {
                                lib.visit(t);
                            }
                        }
                    }
                    Msg::PrivateOpen(s) => {
                        seq += 1;
                        let mut tab = Tab::new(seq);
                        tab.incognito = true;
                        tabs.push(tab);
                        active = tabs.len() - 1;
                        navigate = Some(s);
                    }
                    Msg::External(url) => {
                        if !ready {
                            waiting.push(url);
                            return;
                        }
                        if win.is_minimized() {
                            win.set_minimized(false);
                        }
                        win.set_focus();
                        let _ = proxy.send_event(Msg::Open(url));
                        return;
                    }
                    Msg::Open(s) => {
                        seq += 1;
                        tabs.push(Tab::new(seq));
                        active = tabs.len() - 1;
                        navigate = Some(s);
                    }
                    Msg::Ui(s) => {
                        let (cmd, arg) = s.split_once(' ').unwrap_or((&s, ""));
                        let idx = arg.parse::<usize>().unwrap_or(active).min(tabs.len() - 1);
                        match cmd {
                            "checkUpdate" | "fetchUpdate" | "restartUpdate" if modal => {
                                if cmd == "restartUpdate" {
                                    lib.flush(&tabs, true);
                                }
                                if updater.action(
                                    cmd,
                                    &ui,
                                    &proxy,
                                    downloads.running() || downloading,
                                ) {
                                    *flow = ControlFlow::Exit;
                                }
                                return;
                            }

                            "acRequest" => {
                                if prefs["suggestions"] == true && !tabs[active].incognito {
                                    if let Some((n, q)) = arg.split_once(' ') {
                                        if let Ok(n) = n.parse::<u64>() {
                                            if q.len() <= 256 {
                                                suggest::request(
                                                    tabs[active].id,
                                                    n,
                                                    q.into(),
                                                    root.clone(),
                                                    proxy.clone(),
                                                );
                                            }
                                        }
                                    }
                                }
                                return;
                            }
                            "acClose" => {
                                if fly.as_ref().is_some_and(|p| p.key == "ac") {
                                    fly = None;
                                }
                                return;
                            }
                            "acShow" => {
                                if modal || tabs[active].view.is_none() {
                                    return;
                                }
                                let Ok((right, width, rows, index, ticket)) =
                                    serde_json::from_str::<(u32, u32, Vec<String>, i32, u64)>(arg)
                                else {
                                    return;
                                };
                                if !fly.as_ref().is_some_and(|p| p.key == "ac") {
                                    generation += 1;
                                    fly = panel::Panel::new(
                                        &win,
                                        ui.environment(),
                                        proxy.clone(),
                                        generation,
                                        right as f64,
                                        "ac",
                                        "",
                                        width as usize,
                                    )
                                    .ok();
                                    let _ = ui.focus();
                                }
                                ac_draw = format!("draw({},{index},{ticket})", json!(rows));
                                if let Some(p) = fly.as_mut() {
                                    p.anchor = right as f64;
                                    let _ = p.view.set_bounds(panel::bounds(
                                        &win,
                                        p.anchor,
                                        width as f64,
                                        12. + 34. * rows.len() as f64,
                                    ));
                                    p.round_downloads(&win);
                                    let _ = p.view.evaluate_script(&ac_draw);
                                }
                                return;
                            }
                            "history" | "bookmarks" => {
                                lib.flush(&tabs, true);
                                let url = format!("sova://{cmd}");
                                if let Some(i) = tabs.iter().position(|t| t.url == url) {
                                    active = i
                                } else {
                                    seq += 1;
                                    let mut t = Tab::new(seq);
                                    t.url = url;
                                    t.title = if cmd == "history" {
                                        "История"
                                    } else {
                                        "Закладки"
                                    }
                                    .into();
                                    tabs.push(t);
                                    active = tabs.len() - 1;
                                }
                                layout = true;
                            }
                            "list" | "erase" | "eraseAll" | "rename" => {
                                let kind = match tabs[active].url.as_str() {
                                    "sova://history" => "history",
                                    "sova://bookmarks" => "bookmarks",
                                    _ => return,
                                };
                                if lib.show(&ui, kind, cmd, arg).is_err() {
                                    let _ = ui.evaluate_script("shelf.error()");
                                }
                                if kind == "bookmarks" {
                                    lib.bar(&ui);
                                }
                                return;
                            }
                            "bookmarkBar" => {
                                let _ = proxy.send_event(Msg::Ui(format!(
                                    "pref {}",
                                    json!({"bookmarkBar":prefs["bookmarkBar"]!=true})
                                )));
                                return;
                            }
                            "bookmark" => {
                                if lib.toggle(&tabs[active]).is_err() {
                                    let _ = ui.evaluate_script("shelf.error()");
                                }
                                lib.bar(&ui);
                            }
                            "address" => {
                                let _ = ui.focus();
                                let _ =
                                    ui.evaluate_script("get('bar').focus();get('bar').select()");
                                return;
                            }
                            "settingsPage" => {
                                let _ = ui.evaluate_script("get('settings').click()");
                                return;
                            }
                            "extensionsPage" => {
                                let _ = ui.evaluate_script("openExtensions()");
                                return;
                            }
                            "menu" => {
                                let _ = ui.evaluate_script("get('more').click()");
                                return;
                            }
                            "nextTab" | "prevTab" | "number" => {
                                let n = tabs.len();
                                active = match cmd {
                                    "nextTab" => (active + 1) % n,
                                    "prevTab" => (active + n - 1) % n,
                                    _ if arg == "9" => n - 1,
                                    _ => arg
                                        .parse::<usize>()
                                        .unwrap_or(1)
                                        .saturating_sub(1)
                                        .min(n - 1),
                                };
                                layout = true;
                            }
                            "tearOff" if !modal => {
                                use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
                                use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
                                let mut pt = windows::Win32::Foundation::POINT::default();
                                if unsafe {
                                    GetAsyncKeyState(1) < 0
                                        || GetAsyncKeyState(27) < 0
                                        || GetCursorPos(&mut pt).is_err()
                                } {
                                    return;
                                }
                                let Ok(origin) = win.inner_position() else {
                                    return;
                                };
                                if !should_detach(
                                    pt.x - origin.x,
                                    pt.y - origin.y,
                                    win.inner_size().width,
                                    win.scale_factor(),
                                ) {
                                    return;
                                }
                                if tabs.iter().any(|t| t.drag == arg) {
                                    let _ = proxy.send_event(Msg::TearOff(arg.into(), pt.x, pt.y));
                                }
                                return;
                            }
                            "takeTab" if !modal => {
                                if let Some((source, token)) = arg.split_once(' ') {
                                    if let Ok(source) = source.parse() {
                                        let _ = proxy.send_event(Msg::Take(source, token.into()));
                                    }
                                }
                                return;
                            }
                            "dropLink" if !modal && http(arg) => {
                                let _ = proxy.send_event(if tabs[active].incognito {
                                    Msg::PrivateOpen(arg.into())
                                } else {
                                    Msg::Open(arg.into())
                                });
                                return;
                            }
                            "moveTab" => {
                                if let Some((from, to)) = arg
                                    .split_once(' ')
                                    .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
                                {
                                    active = library::move_tab(&mut tabs, active, from, to);
                                }
                                layout = true;
                            }
                            "pinTab" => {
                                tabs[idx].pinned = !tabs[idx].pinned;
                                let pos = tabs
                                    .iter()
                                    .filter(|t| t.pinned)
                                    .count()
                                    .saturating_sub(tabs[idx].pinned as usize);
                                active = library::move_tab(&mut tabs, active, idx, pos);
                                layout = true;
                            }
                            "restore" => {
                                let Some(url) = lib.closed.pop() else { return };
                                seq += 1;
                                tabs.push(Tab::new(seq));
                                active = tabs.len() - 1;
                                navigate = Some(url);
                            }
                            "duplicate" if http(&tabs[idx].url) => {
                                let mut t = Tab::new(seq + 1);
                                seq += 1;
                                t.incognito = tabs[idx].incognito;
                                navigate = Some(tabs[idx].url.clone());
                                tabs.push(t);
                                active = tabs.len() - 1;
                            }
                            "incognito" => {
                                seq += 1;
                                let mut t = Tab::new(seq);
                                t.incognito = true;
                                t.title = "Инкогнито".into();
                                tabs.push(t);
                                active = tabs.len() - 1;
                                layout = true;
                            }
                            "zoomIn" | "zoomOut" | "zoomReset" => {
                                if let Some(v) = &tabs[active].view {
                                    let mut z = 1.0;
                                    unsafe {
                                        let _ = v.controller().ZoomFactor(&mut z);
                                    }
                                    let pct = (z * 100.0).round() as i32;
                                    let next = match cmd {
                                        "zoomIn" => pct + 10,
                                        "zoomOut" => pct - 10,
                                        _ => 100,
                                    }
                                    .clamp(25, 500);
                                    let _ = v.zoom(next as f64 / 100.);
                                    if let Some(panel) = fly.as_ref().filter(|f| f.key == "menu") {
                                        let _ =
                                            panel.view.evaluate_script(&format!("percent({next})"));
                                    }
                                }
                                return;
                            }
                            "window" => {
                                let _ = proxy.send_event(Msg::NewWindow);
                                return;
                            }
                            "full" => {
                                let _ = proxy.send_event(Msg::ToggleFullscreen);
                                return;
                            }

                            "transfer" => {
                                let (action, id) = arg.split_once(' ').unwrap_or((arg, "0"));
                                match action {
                                    "clear" => {
                                        let _ = proxy.send_event(Msg::ForgetDownload(None));
                                    }
                                    "forget" => {
                                        if let Ok(id) = id.parse() {
                                            let _ = proxy.send_event(Msg::ForgetDownload(Some(id)));
                                        }
                                    }
                                    _ => downloads.command(action, id.parse().unwrap_or(0), &ui),
                                }
                                return;
                            }
                            "downloads" => {
                                if let Some(i) =
                                    tabs.iter().position(|t| t.url == "sova://downloads")
                                {
                                    active = i;
                                } else {
                                    seq += 1;
                                    let mut tab = Tab::new(seq);
                                    tab.title = "Загрузки".into();
                                    tab.url = "sova://downloads".into();
                                    tabs.push(tab);
                                    active = tabs.len() - 1;
                                }
                                layout = true;
                                downloads.update(&ui, true);
                            }

                            "quick" | "flyout" => {
                                let (pos, key) = if cmd == "quick" {
                                    (arg, "*")
                                } else {
                                    arg.split_once(' ').unwrap_or(("0", ""))
                                };
                                let Ok(x) = pos.parse::<u32>() else { return };
                                if fly.as_ref().is_some_and(|f| {
                                    f.key == key
                                        || f.key.split_once(':').is_some_and(|(_, folder)| {
                                            !folder.is_empty() && folder == key
                                        })
                                }) {
                                    fly = None;
                                    let _ = ui.evaluate_script("markTools('')");
                                    return;
                                }
                                fly = None;
                                generation += 1;
                                if key == "menu" {
                                    fly = panel::Panel::new(
                                        &win,
                                        ui.environment(),
                                        proxy.clone(),
                                        generation,
                                        x as f64,
                                        key,
                                        "",
                                        0,
                                    )
                                    .ok();
                                    let _ = ui.evaluate_script("markTools('menu')");
                                    return;
                                }
                                if key == ":" {
                                    fly = panel::Panel::new(
                                        &win,
                                        ui.environment(),
                                        proxy.clone(),
                                        generation,
                                        x as f64,
                                        key,
                                        "",
                                        0,
                                    )
                                    .ok();
                                    let _ = ui.evaluate_script(if fly.is_some() {
                                        "markTools(':')"
                                    } else {
                                        "markTools('');send('downloads')"
                                    });
                                    return;
                                }
                                if separate
                                    && (!attached
                                        || (host.is_none()
                                            && !tabs.iter().any(|t| t.normal_view().is_some())))
                                {
                                    host = manager.start_host(&mut profile, &win, eco_start);
                                    attached = host.is_some();
                                }
                                let (page, folder) = match key.split_once(':') {
                                    Some((p @ ("options" | "side" | "launch"), folder)) => {
                                        (p, folder)
                                    }
                                    _ => ("launch", key),
                                };
                                if folder != "*"
                                    && attached
                                    && !manager.resolved(folder)
                                    && ext.join(folder).join("manifest.json").is_file()
                                {
                                    pending_launch = Some((folder.to_owned(), s.clone()));
                                    return;
                                }
                                let items = manager.list();
                                let rows = items.as_array().unwrap();
                                let extension = rows
                                    .iter()
                                    .find(|r| r["folder"] == folder && r["enabled"] == true);
                                let url = extension.and_then(|r| r[page].as_str()).unwrap_or("");
                                if key != "*" && url.is_empty() {
                                    let _ = ui.evaluate_script("quickManage('',false)");
                                    return;
                                }
                                let page_key;
                                let key = if page == "launch"
                                    && key == folder
                                    && key != "*"
                                    && key != panel::VOLUME
                                {
                                    if let Some(kind) = extension.and_then(|r| {
                                        ["options", "side"].into_iter().find(|k| r[*k] == url)
                                    }) {
                                        page_key = format!("{kind}:{folder}");
                                        page_key.as_str()
                                    } else {
                                        key
                                    }
                                } else {
                                    key
                                };
                                let env = if key == "*" || key == panel::VOLUME {
                                    ui.environment()
                                } else {
                                    tabs[active]
                                        .normal_view()
                                        .or_else(|| tabs.iter().find_map(Tab::normal_view))
                                        .or(host.as_ref())
                                        .map(|v| v.environment())
                                        .unwrap_or_else(|| ui.environment())
                                };
                                if let Ok(p) = panel::Panel::new(
                                    &win,
                                    env,
                                    proxy.clone(),
                                    generation,
                                    x as f64,
                                    key,
                                    url,
                                    rows.len(),
                                ) {
                                    fly = Some(p);
                                    let _ =
                                        ui.evaluate_script(&format!("markTools({})", json!(key)));
                                } else {
                                    let _ = ui.evaluate_script(
                                        "shelf.error('Не удалось открыть панель расширения')",
                                    );
                                }
                                return;
                            }
                            "listExt" if modal => {
                                if separate
                                    && (!attached
                                        || (host.is_none()
                                            && !tabs.iter().any(|t| t.normal_view().is_some())))
                                {
                                    host = manager.start_host(&mut profile, &win, eco_start);
                                    attached = host.is_some();
                                }
                                let _ = ui.evaluate_script(&format!(
                                    "showInstalled({},'')",
                                    manager.list()
                                ));
                                return;
                            }
                            "enableExt" | "disableExt" | "removeExt" if modal => {
                                manager.action(cmd, arg);
                                return;
                            }
                            "store" => {
                                seq += 1;
                                tabs.push(Tab::new(seq));
                                active = tabs.len() - 1;
                                navigate = Some(store::HOME.into());
                            }
                            "fetchExt" if modal && !downloading => {
                                pending = None;
                                let Some(key) = store::id(arg) else {
                                    let _=ui.evaluate_script("progress('Вставьте полную ссылку Chrome Web Store или ID из 32 букв.')");
                                    return;
                                };
                                if ext.join(&key).exists() {
                                    let _ =
                                        ui.evaluate_script("progress('Расширение уже добавлено.')");
                                    return;
                                }
                                let sender = proxy.clone();
                                let base = root.clone();
                                downloading = true;
                                std::thread::spawn(move || {
                                    let result = store::download(base, key);
                                    let _ = sender.send_event(Msg::Package(result));
                                });
                                return;
                            }
                            "cancelExt" => {
                                pending = None;
                                return;
                            }
                            "approveExt" if modal => {
                                if let Some(package) = pending.take().filter(|p| p.id == arg) {
                                    let message = match package.install(&ext) {
                                        Ok(()) => {
                                            attached = if !separate {
                                                manager.attach(&ui).is_ok()
                                            } else if let Some(v) = tabs
                                                .iter()
                                                .find_map(Tab::normal_view)
                                                .or(host.as_ref())
                                            {
                                                manager.attach(v).is_ok()
                                            } else {
                                                host = manager.start_host(
                                                    &mut profile,
                                                    &win,
                                                    eco_start,
                                                );
                                                host.is_some()
                                            };
                                            if attached {
                                                "Подключаем расширение. Обновите уже открытые сайты.".to_string()
                                            } else {
                                                "Не удалось подключить расширение. Перезапустите Sova.".to_string()
                                            }
                                        }
                                        Err(reason) => reason,
                                    };
                                    let _ = ui
                                        .evaluate_script(&format!("progress({})", json!(message)));
                                }
                                return;
                            }
                            "bonus" if tabs[active].view.is_none() => {
                                let _ = ui.evaluate_script(concat!(
                                    "reveal('data:image/jpeg;base64,",
                                    include_str!("extra.dat"),
                                    "')"
                                ));
                                return;
                            }
                            "panel" => {
                                modal = arg == "show";
                                if let Some(v) = &tabs[active].view {
                                    let _ = v.set_visible(arg == "hide");
                                }
                                return;
                            }
                            "defaultBrowser" => {
                                let _ = Command::new("explorer.exe")
                                    .arg("ms-settings:defaultapps")
                                    .spawn();
                                return;
                            }
                            "min" => {
                                win.set_minimized(true);
                                return;
                            }
                            "max" => {
                                win.set_maximized(!win.is_maximized());
                                return;
                            }
                            "exit" => {
                                lib.flush(&tabs, true);
                                *flow = ControlFlow::Exit;
                                return;
                            }
                            "drag" => {
                                let _ = win.drag_window();
                                return;
                            }
                            "resize" => {
                                use tao::window::ResizeDirection::*;
                                if !win.is_maximized() {
                                    let _ = win.drag_resize_window(match arg {
                                        "n" => North,
                                        "ne" => NorthEast,
                                        "nw" => NorthWest,
                                        "e" => East,
                                        "w" => West,
                                        "sw" => SouthWest,
                                        "s" => South,
                                        "se" => SouthEast,
                                        _ => return,
                                    });
                                }
                                return;
                            }
                            "ready" => {
                                let _ = ui.evaluate_script(&format!("configure({prefs})"));
                                let _ = ui.evaluate_script(&format!(
                                    "get('updateVersion').textContent='Sova {}'",
                                    env!("CARGO_PKG_VERSION")
                                ));
                                if key == 1 && prefs["autoUpdate"] == true {
                                    updater.start(&ui, &proxy, false);
                                }
                                lib.bar(&ui);
                                downloads.update(&ui, true);
                                panel::update(&ui, None, &manager, &pins, &prefs["color"]);
                                ready = true;
                                for url in waiting.drain(..) {
                                    let _ = proxy.send_event(Msg::External(url));
                                }
                                win.set_visible(true);
                                let _ = ui.focus();
                                if launch.clone().as_deref() == Some("--extensions") {
                                    let _ = ui.evaluate_script("openExtensions()");
                                }
                                layout = true;
                                if launch.clone().as_deref() == Some("--settings") {
                                    let _ = ui.evaluate_script("get('settings').click()");
                                } else if launch.clone().as_deref() == Some("--search") {
                                    if let Some(q) = env::args().nth(2) {
                                        let _ = proxy.send_event(Msg::Ui(format!("go {q}")));
                                    }
                                } else {
                                    navigate = launch.clone().and_then(startup_url);
                                }
                            }
                            "new" => {
                                seq += 1;
                                tabs.push(Tab::new(seq));
                                active = tabs.len() - 1;
                                layout = true
                            }
                            "select" => {
                                active = idx;
                                layout = true
                            }
                            "close" => {
                                lib.flush(&tabs, true);
                                lib.close(&tabs[idx]);
                                if downloads.busy(tabs[idx].id) {
                                    let old = std::mem::replace(&mut tabs[idx], Tab::new(0));
                                    if let Some(v) = &old.view {
                                        let _ = v.set_visible(false);
                                    }
                                    retired.push(old);
                                }
                                active = close_tab(&mut tabs, idx, active, &mut seq);
                                layout = true
                            }
                            "go" | "go18" if !arg.trim().is_empty() => {
                                if matches!(
                                    arg.trim(),
                                    "sova://history" | "sova://bookmarks" | "sova://downloads"
                                ) {
                                    let _ = proxy.send_event(Msg::Ui(arg.trim()[7..].into()));
                                    return;
                                }
                                if tabs[active].url.starts_with("sova://")
                                    || !tabs[active].incognito
                                        && prefs["newSearch"] == true
                                        && tabs[active].view.is_some()
                                        && !http(&address_candidate(arg))
                                {
                                    seq += 1;
                                    tabs.push(Tab::new(seq));
                                    active = tabs.len() - 1;
                                }
                                navigate = Some(address(arg, cmd == "go18"))
                            }
                            "ext" => {
                                let _ = Command::new("explorer.exe").arg(&ext).spawn();
                            }
                            "shield" | "pref" => {
                                let mut next = settings::load(&path);
                                if cmd == "shield" {
                                    next["block"] = json!(!on.get())
                                } else {
                                    next = settings::merge(next, arg);
                                }
                                let saved = settings::save(&path, &next).is_ok();
                                if ["searchStyle", "color", "motion"]
                                    .iter()
                                    .any(|&k| prefs[k] != next[k])
                                {
                                    for t in &tabs {
                                        if let Some(v) = &t.view {
                                            appearance::apply(v, &t.url, &next);
                                        }
                                    }
                                }
                                prefs = next;
                                let status = if saved {
                                    "Сохранено"
                                } else {
                                    "Не удалось сохранить на диск"
                                };
                                let _ = ui.evaluate_script(&format!(
                                    "configure({prefs});get('saved').textContent='{status}'"
                                ));
                                if on.replace(prefs["block"] == true) != on.get() {
                                    for view in tabs.iter().filter_map(|t| t.view.as_ref()) {
                                        youtube::apply(view, on.get());
                                    }
                                    if let Some(v) = &tabs[active].view {
                                        let _ = v.reload();
                                    }
                                }
                                layout = true;
                            }
                            _ => {
                                if let Some(v) = &tabs[active].view {
                                    unsafe {
                                        match cmd {
                                            "back" => {
                                                let _ = v.webview().GoBack();
                                            }
                                            "forward" => {
                                                let _ = v.webview().GoForward();
                                            }
                                            "reload" => {
                                                let _ = v.reload();
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            }
                        }
                    }
                },
                _ => return,
            }
            if tabs[active].id != old_id {
                if screen.player.take().is_some() {
                    if let Some(view) = tabs
                        .iter()
                        .find(|t| t.id == old_id)
                        .and_then(|t| t.view.as_ref())
                    {
                        fullscreen::exit_player(view);
                    }
                }
                if let Some(t) = tabs.iter_mut().find(|t| t.id == old_id) {
                    t.used = Instant::now()
                }
                tabs[active].used = Instant::now();
                if navigate.is_none() && tabs[active].view.is_none() && http(&tabs[active].url) {
                    navigate = Some(tabs[active].url.clone());
                }
            }
            if let Some(url) = navigate {
                if url == "sova://downloads" {
                    let _ = proxy.send_event(Msg::Ui("downloads".into()));
                    return;
                }
                if tabs[active].url == "sova://downloads" {
                    tabs[active].title = "Загрузка…".into();
                }
                tabs[active].used = Instant::now();
                let tab = &mut tabs[active];
                if tab.view.is_none() {
                    let id = tab.id;
                    let proxy = Router::new(base.bus.clone(), key);
                    tab.route = Some(proxy.clone());
                    let (a, b, c) = (proxy.clone(), proxy.clone(), proxy.clone());

                    let incognito = tab.incognito;
                    let local = url.starts_with("file:").then(|| url.clone());
                    let outside = proxy.clone();
                    let mut builder = memory::engine(
                        WebViewBuilder::new_with_web_context(if incognito {
                            &mut isolated
                        } else {
                            &mut profile
                        }),
                        eco_start,
                    )
                    .with_ipc_handler(move |req| {
                        if req.body() == "sova-yt-ready" {
                            let _ = outside.send_event(Msg::Youtube(id));
                        } else if req.body() == "sova-downloads" {
                            let _ = outside.send_event(Msg::Ui("downloads".into()));
                        } else if req.body() == "sova-close-overlay" {
                            let _ = outside.send_event(Msg::Ui("outside".into()));
                        }
                    })
                    .with_initialization_script(include_str!("outside.js"))
                    .with_initialization_script(include_str!("youtube.js"))
                    .with_browser_extensions_enabled(!incognito)
                    .with_incognito(incognito)
                    .with_navigation_handler(move |s| {
                        http(&s)
                            || s.starts_with("blob:")
                            || s.starts_with("data:")
                            || s == "about:blank"
                            || local.as_ref() == Some(&s)
                    })
                    .with_document_title_changed_handler(move |s| {
                        let _ = a.send_event(Msg::Title(id, s));
                    })
                    .with_on_page_load_handler(move |_, s| {
                        if http(&s) {
                            let _ = b.send_event(Msg::Url(id, s));
                        }
                    })
                    .with_new_window_req_handler(move |s, _| {
                        if http(&s) {
                            let _ = c.send_event(if incognito {
                                Msg::PrivateOpen(s)
                            } else {
                                Msg::Open(s)
                            });
                        }
                        NewWindowResponse::Deny
                    });
                    if incognito {
                        if let Some(v) = tabs
                            .iter()
                            .find(|t| t.incognito && t.view.is_some())
                            .and_then(|t| t.view.as_ref())
                        {
                            builder = builder.with_environment(v.environment());
                        }
                    } else if !separate {
                        builder = builder.with_environment(ui.environment());
                    } else if let Some(v) = tabs.iter().find_map(Tab::normal_view) {
                        builder = builder.with_environment(v.environment());
                    } else if let Some(h) = &host {
                        builder = builder.with_environment(h.environment());
                    }
                    let Ok(v) = builder.build_as_child(&win) else {
                        active = close_tab(&mut tabs, active, active, &mut seq);
                        let _ = ui
                            .evaluate_script("shelf.error('Не удалось создать вкладку WebView2')");
                        let _ = proxy.send_event(Msg::Ui(format!("select {active}")));
                        return;
                    };
                    if incognito && !private::confirmed(&v)
                        || filter(&v, on.clone(), proxy.clone()).is_err()
                    {
                        active = close_tab(&mut tabs, active, active, &mut seq);
                        let _ =
                            ui.evaluate_script("shelf.error('Не удалось включить защиту вкладки')");
                        let _ = proxy.send_event(Msg::Ui(format!("select {active}")));
                        return;
                    }
                    if !incognito {
                        if separate
                            && (!attached
                                || (host.is_none()
                                    && !tabs.iter().any(|t| t.normal_view().is_some())))
                        {
                            attached = manager.attach(&v).is_ok();
                        }
                        host = None;
                    }
                    // Store listings can change via history.pushState without loading a new document.
                    let changed = proxy.clone();
                    let mut token = 0;
                    unsafe {
                        let _ = v.webview().add_SourceChanged(
                            &webview2_com::SourceChangedEventHandler::create(Box::new(
                                move |sender, _| {
                                    if let Some(core) = sender {
                                        let mut source = PWSTR::null();
                                        core.Source(&mut source)?;
                                        let s = take_pwstr(source);
                                        if http(&s) {
                                            let _ = changed.send_event(Msg::Url(id, s));
                                        }
                                    }
                                    Ok(())
                                },
                            )),
                            &mut token,
                        );
                    }
                    let _ = fullscreen::bind(&v, proxy.clone());
                    let _ = fullscreen::watch_player(&v, id, proxy.clone());
                    if downloads.attach(&v, id, incognito, proxy.clone()).is_err() {
                        let _ = proxy.send_event(Msg::DownloadError);
                    }
                    tabs[active].view = Some(v);
                }
                let tab = &mut tabs[active];
                tab.url = url.clone();
                let _ = tab.view.as_ref().unwrap().load_url(&url);
                layout = true;
            }
            if layout {
                if old_id != tabs[active].id && tabs[active].url.is_empty() {
                    let _ = ui.focus();
                }
                let full = screen.active();
                if full != win.fullscreen().is_some() {
                    screen.apply(&win);
                    let _ = ui.evaluate_script(&format!(
                        "document.body.classList.toggle('fullscreen',{full})"
                    ));
                }
                let size = win.inner_size().to_logical::<f64>(win.scale_factor());
                let (w, h) = (size.width, size.height);
                let _ = ui.set_bounds(rect(w, h, 0.));
                if let Some(f) = &fly {
                    if let Ok(bounds) = f.view.bounds() {
                        let size = bounds.size.to_logical::<f64>(win.scale_factor());
                        let _ = f.view.set_bounds(panel::bounds(
                            &win,
                            f.anchor,
                            size.width,
                            size.height,
                        ));
                        f.round_downloads(&win);
                    }
                }
                for (i, t) in tabs.iter().enumerate() {
                    if let Some(v) = &t.view {
                        let _ = v.set_visible(i == active && !modal);
                        let _ = v.set_memory_usage_level(if prefs["eco"] == false {
                            MemoryUsageLevel::Normal
                        } else {
                            MemoryUsageLevel::Low
                        });
                        if i == active {
                            let _ = v.set_bounds(fullscreen::site_bounds(
                                w,
                                h,
                                win.is_maximized(),
                                full,
                                prefs["bookmarkBar"] == true,
                            ));
                        }
                    }
                }
            }
            let data = tabs
                .iter()
                .map(|t| {
                    json!([
                        appearance::title(&t.title, &t.url, &prefs),
                        t.url,
                        t.id,
                        t.view.is_none() && http(&t.url),
                        t.pinned,
                        t.incognito,
                        lib.starred(t),
                        key,
                        t.drag
                    ])
                })
                .collect::<Vec<_>>();
            let _ = ui.evaluate_script(&format!(
                "render({},{active},{},{hits},{})",
                json!(data),
                on.get(),
                win.is_maximized()
            ));
        }),
    )
}
fn should_detach(x: i32, y: i32, width: u32, scale: f64) -> bool {
    x < 0 || x >= width as i32 || y < 0 || y as f64 >= 72.0 * scale
}
#[test]
fn drag_out_of_strip() {
    assert!(!should_detach(200, 20, 900, 1.0));
    assert!(!should_detach(200, 90, 900, 1.5));
    assert!(should_detach(200, 130, 900, 1.5));
    assert!(should_detach(-10, 25, 900, 1.0));
    assert!(should_detach(910, 25, 900, 1.0));
}
#[test]
fn domains() {
    assert!(blocked("https://a.doubleclick.net/ad"));
    assert!(!blocked("https://notdoubleclick.net/ad"));
    assert!(!blocked("https://example.org/doubleclick.net/"));
}
#[test]
fn search() {
    assert_eq!(
        address("test", true),
        "https://www.google.com/search?q=test&safe=off"
    );
    assert_eq!(address("https://example.org", true), "https://example.org");
    assert_eq!(address("example.org", false), "https://example.org");
    assert_eq!(
        address("a & b", false),
        "https://www.google.com/search?q=a+%26+b"
    );
    assert_eq!(
        Url::parse(&address("сова 67", false))
            .unwrap()
            .query_pairs()
            .next()
            .unwrap()
            .1,
        "сова 67"
    );
}

#[test]
fn closing_last_tab_returns_home() {
    let mut seq = 1;
    let mut tabs = vec![Tab::new(0), Tab::new(1)];
    tabs[1].url = "https://example.org".into();
    assert_eq!(close_tab(&mut tabs, 0, 1, &mut seq), 0);
    assert_eq!(tabs[0].id, 1);
    assert_eq!(close_tab(&mut tabs, 0, 0, &mut seq), 0);
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs[0].id, 2);
    assert!(tabs[0].view.is_none() && tabs[0].url.is_empty());
    assert_eq!(close_tab(&mut tabs, 0, 0, &mut seq), 0);
    assert_eq!(tabs.len(), 1);
}
