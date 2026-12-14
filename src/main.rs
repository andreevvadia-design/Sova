#![windows_subsystem = "windows"]
mod appearance;
mod downloads;
mod fullscreen;
mod memory;
use std::time::{Duration, Instant};
mod manager;
mod panel;
mod settings;
mod store;
mod update;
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
    LIST.lines()
        .any(|d| host == d || host.strip_suffix(d).is_some_and(|s| s.ends_with('.')))
}
fn filter(
    v: &WebView,
    on: Rc<Cell<bool>>,
    proxy: tao::event_loop::EventLoopProxy<Msg>,
) -> windows::core::Result<()> {
    let core = v.webview();
    let env = v.environment();
    unsafe {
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
                    if blocked(&take_pwstr(p)) {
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
    let mut u = Url::parse("https://duckduckgo.com/").unwrap();
    u.query_pairs_mut().append_pair("q", s);
    if adult {
        u.query_pairs_mut().append_pair("kp", "-2");
    }
    u.into()
}
enum Msg {
    Update(update::Event),
    ToggleFullscreen,
    PlayerFullscreen(usize, bool),
    Tick,
    Transfer,
    DownloadError,
    Sleep(usize, Instant, String),
    Ui(String),
    Title(usize, String),
    Url(usize, String),
    Open(String),
    Hit,
    Manager(String),
    Panel(u64, String),
    Package(Result<store::Package, String>),
}
struct Tab {
    used: Instant,
    check_after: Instant,
    id: usize,
    title: String,
    url: String,
    view: Option<WebView>,
}
impl Tab {
    fn new(id: usize) -> Self {
        Self {
            id,
            used: Instant::now(),
            check_after: Instant::now(),
            title: "Новая вкладка".into(),
            url: String::new(),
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
fn main() {
    let root = std::path::PathBuf::from(env::var_os("LOCALAPPDATA").unwrap()).join("Sova");
    let ext = root.join("Extensions");
    fs::create_dir_all(&ext).unwrap();
    let path = root.join("settings.json");
    let mut prefs = settings::load(&path);
    let mut modal = false;
    let mut updater = update::Updater::default();
    let downloads = downloads::Downloads::new(root.join("downloads.json"));
    let mut retired: Vec<Tab> = vec![];
    let mut pending: Option<store::Package> = None;
    let mut downloading = false;
    let separate = fs::read_dir(&ext)
        .unwrap()
        .flatten()
        .any(|e| e.path().join("manifest.json").is_file());
    let mut shell = WebContext::new(Some(root.join(if separate { "Shell" } else { "Profile" })));
    let mut profile = WebContext::new(Some(root.join("Profile")));
    let event_loop = EventLoopBuilder::<Msg>::with_user_event().build();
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
    let proxy = event_loop.create_proxy();
    let eco_start = prefs["eco"] == true;
    let ui = memory::engine(WebViewBuilder::new_with_web_context(&mut shell), eco_start)
        .with_browser_extensions_enabled(!separate)
        .with_html(
            include_str!("ui.html")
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
                .replace("ICON64", include_str!("icon.txt")),
        )
        .with_ipc_handler(move |r| {
            let _ = proxy.send_event(Msg::Ui(r.body().clone()));
        })
        .with_bounds(rect(1140., 750., 0.))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .build_as_child(&win)
        .unwrap();
    let proxy = event_loop.create_proxy();

    let mut screen = fullscreen::Screen::default();
    let _ = fullscreen::bind(&ui, proxy.clone());
    let _ = ui.set_memory_usage_level(MemoryUsageLevel::Low);
    let manager = manager::Manager::new(ext.clone(), proxy.clone());
    let mut host: Option<WebView> = None;
    let mut attached = false;
    let pins = root.join("pinned.json");
    let mut fly: Option<panel::Panel> = None;
    let mut generation = 0u64;
    let mut pending_launch: Option<(String, String)> = None;
    if separate && prefs["eco"] != true {
        host = manager.start_host(&mut profile, &win, eco_start);
        attached = host.is_some();
    }
    let on = Rc::new(Cell::new(prefs["block"] == true));
    let (mut tabs, mut active, mut seq, mut hits) = (vec![Tab::new(0)], 0usize, 0usize, 0usize);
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
        if timer.send_event(Msg::Tick).is_err() {
            break;
        }
    });
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let old_id=tabs[active].id;let mut navigate = None;
        let mut layout = false;
        if matches!(&event,Event::UserEvent(Msg::Ui(_)|Msg::Open(_))){pending_launch=None;}
 let dismiss=matches!(&event,Event::UserEvent(Msg::Open(_)|Msg::ToggleFullscreen|Msg::PlayerFullscreen(_,true)))||matches!(&event,Event::UserEvent(Msg::Ui(s)) if !s.starts_with("quick ")&&!s.starts_with("flyout "));
 if dismiss&&fly.take().is_some(){let _=ui.evaluate_script("markTools('')");}
 if matches!(&event,Event::UserEvent(Msg::Ui(s)) if s=="outside"){return;}
match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *flow = ControlFlow::Exit;
                return;
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. },
                ..
            } => layout = true,
            Event::UserEvent(msg) => match msg {
 Msg::Update(result)=>{updater.finished(result,&ui,prefs["autoUpdate"]==true);return;}
 Msg::ToggleFullscreen=>{
 pending_launch=None;
 if screen.player.is_some(){
 if let Some(view)=&tabs[active].view{fullscreen::exit_player(view);}
 }
 screen.toggle();
 if let Some(view)=tabs[active].view.as_ref().filter(|_|!modal){let _=view.focus();}else{let _=ui.focus();}
 layout=true;
 }
 Msg::PlayerFullscreen(id,enter)=>{
 if id!=tabs[active].id||modal||tabs[active].view.is_none(){
 if enter{if let Some(view)=tabs.iter().find(|t|t.id==id).and_then(|t|t.view.as_ref()){fullscreen::exit_player(view);}}
 return;
 }
 screen.player=enter.then_some(id);
 layout=true;
 }
 Msg::Transfer|Msg::Tick=>{
 if downloads.running(){
 downloads.update(&ui,false);
 if let Some(p)=fly.as_ref().filter(|p|p.key==":"){downloads.preview(p,&prefs["color"]);}
 }
 polling.store(downloads.running(),std::sync::atomic::Ordering::Relaxed);
 retired.retain(|t|downloads.busy(t.id));
 if prefs["eco"]==true{memory::check(&mut tabs,active,&downloads,&proxy)}
 return;
 }
 Msg::Sleep(id,used,url)=>{
 if tabs[active].id==id||prefs["eco"]!=true||downloads.busy(id){return}
 if let Some(t)=tabs.iter_mut().find(|t|t.id==id&&t.used==used&&t.url==url){t.view=None}
 }
 Msg::DownloadError=>{let _=ui.evaluate_script("downloadNotice('Не удалось выбрать путь для сохранения. Проверьте папку загрузок.')");let _=proxy.send_event(Msg::Ui("downloads".into()));return;}

                Msg::Panel(g,s)=>{
 let Some(current)=fly.as_ref().filter(|f|f.generation==g)else{return};
 let (cmd,key)=s.split_once(' ').unwrap_or((&s,""));
 match cmd{
 "ready" if current.key==":"=>downloads.preview(current,&prefs["color"]),
 "allFiles" if current.key==":"=>{let _=proxy.send_event(Msg::Ui("downloads".into()));}
 "fileAction" if current.key==":"=>{
 let (action,id)=key.split_once(' ').unwrap_or((key,"0"));
 downloads.command(action,id.parse().unwrap_or(0),&ui);
 downloads.preview(current,&prefs["color"]);
 }
 "ready"=>panel::update(&ui,fly.as_ref(),&manager,&pins,&prefs["color"]),
 "size"=>{if let Some((w,h))=key.split_once(' '){if let (Ok(w),Ok(h))=(w.parse::<u32>(),h.parse::<u32>()){let _=current.view.set_bounds(panel::bounds(&win,current.anchor,w as f64,h as f64));current.round_downloads(&win);}}}
 "pin"=>{panel::toggle(&pins,key);panel::update(&ui,fly.as_ref(),&manager,&pins,&prefs["color"]);}
 "launch"|"manage"|"add"|"dismiss"=>{

 fly=None;let _=ui.evaluate_script("markTools('')");
 if cmd=="launch"{let _=ui.evaluate_script(&format!("launchAt({})",json!(key)));}
 if cmd=="manage"||cmd=="add"{let _=ui.evaluate_script(&format!("quickManage({},{})",json!(key),cmd=="add"));}
 }
 _=>{}
 }
 return;
 }
 Msg::Manager(message)=>{
 if let Some((key,request))=&pending_launch{
 if manager.resolved(key){
 let _=proxy.send_event(Msg::Ui(request.clone()));pending_launch=None;
 }
 }
 panel::update(&ui,fly.as_ref(),&manager,&pins,&prefs["color"]); let _=ui.evaluate_script(&format!("showInstalled({},{})",manager.list(),json!(message)));return;}
Msg::Package(result)=>{
 downloading=false;
 match result{
 Ok(package)=>{let _=ui.evaluate_script(&format!("review({})",package.info));pending=Some(package);}
 Err(reason)=>{let _=ui.evaluate_script(&format!("progress({})",json!(reason)));}
 }
 return;
}
Msg::Hit=>{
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
                            appearance::apply(v, &s, &prefs);
                        }
                        t.url = s
                    }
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
"checkUpdate"|"fetchUpdate"|"restartUpdate" if modal=>{
 if updater.action(cmd,&ui,&proxy,downloads.running()||downloading){*flow=ControlFlow::Exit;}
 return;
}
"transfer"=>{let (action,id)=arg.split_once(' ').unwrap_or((arg,"0"));downloads.command(action,id.parse().unwrap_or(0),&ui);return;}
"downloads"=>{if let Some(i)=tabs.iter().position(|t|t.url=="sova://downloads"){active=i;}else{seq+=1;let mut tab=Tab::new(seq);tab.title="Загрузки".into();tab.url="sova://downloads".into();tabs.push(tab);active=tabs.len()-1;}layout=true;downloads.update(&ui,true);}



"quick"|"flyout"=>{
 let (pos,key)=if cmd=="quick"{(arg,"*")}else{arg.split_once(' ').unwrap_or(("0",""))};
 let Ok(x)=pos.parse::<u32>()else{return};
 if fly.as_ref().is_some_and(|f|f.key==key){
 fly=None;let _=ui.evaluate_script("markTools('')");return;
 }
 fly=None;generation+=1;
 if key==":"{
 fly=panel::Panel::new(&win,ui.environment(),proxy.clone(),generation,x as f64,key,"",0).ok();
 let _=ui.evaluate_script(if fly.is_some(){"markTools(':')"}else{"markTools('');send('downloads')"});
 return;
 }
 if separate && (!attached || (host.is_none()&&!tabs.iter().any(|t|t.view.is_some()))) {
 host=manager.start_host(&mut profile,&win,eco_start);
 attached=host.is_some();
 }
 if key!="*" && attached && !manager.resolved(key){
 pending_launch=Some((key.to_owned(),s.clone()));return;
 }
 let items=manager.list();
 let rows=items.as_array().unwrap();
 let url=rows.iter().find(|r|r["folder"]==key&&r["enabled"]==true).and_then(|r|r["launch"].as_str()).unwrap_or("");
 if key!="*"&&url.is_empty(){return}
 let env=if key=="*"{ui.environment()}else{tabs[active].view.as_ref().or_else(||tabs.iter().find_map(|t|t.view.as_ref())).or(host.as_ref()).map(|v|v.environment()).unwrap_or_else(||ui.environment())};
 if let Ok(p)=panel::Panel::new(&win,env,proxy.clone(),generation,x as f64,key,url,rows.len()){

 fly=Some(p);
 let _=ui.evaluate_script(&format!("markTools({})",json!(key)));
 }
 return;
}
"listExt" if modal=>{
 if separate&&(!attached||(host.is_none()&&!tabs.iter().any(|t|t.view.is_some()))){
 host=manager.start_host(&mut profile,&win,eco_start);
 attached=host.is_some();
 }
 let _=ui.evaluate_script(&format!("showInstalled({},'')",manager.list()));return;
}
"enableExt"|"disableExt"|"removeExt" if modal=>{manager.action(cmd,arg);return;}
"store"=>{seq+=1;tabs.push(Tab::new(seq));active=tabs.len()-1;navigate=Some(store::HOME.into());}
"fetchExt" if modal&&!downloading=>{
 pending=None;
 let Some(key)=store::id(arg) else {let _=ui.evaluate_script("progress('Вставьте полную ссылку Chrome Web Store или ID из 32 букв.')");return};
 if ext.join(&key).exists(){let _=ui.evaluate_script("progress('Расширение уже добавлено.')");return}
 let sender=proxy.clone();let base=root.clone();downloading=true;
 std::thread::spawn(move||{let result=store::download(base,key);let _=sender.send_event(Msg::Package(result));});
 return;
}
"cancelExt"=>{pending=None;return;}
"approveExt" if modal=>{
 if let Some(package)=pending.take().filter(|p|p.id==arg){
 let _=proxy.send_event(Msg::Manager(String::new()));let message=match package.install(&ext){Ok(())=>"Сохранено. Закройте все окна Sova и откройте браузер заново. WebView2 подключит расширение при открытии сайта.".to_string(),Err(reason)=>reason};
 let _=ui.evaluate_script(&format!("progress({})",json!(message)));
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
                        "defaultBrowser"=>{let _=Command::new("explorer.exe").arg("ms-settings:defaultapps").spawn();return;}
"min" => {
                            win.set_minimized(true);
                            return;
                        }
                        "max" => {
                            win.set_maximized(!win.is_maximized());
                            return;
                        }
                        "exit" => {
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
                            let _=ui.evaluate_script(&format!("get('updateVersion').textContent='Sova {}'",env!("CARGO_PKG_VERSION")));
                            if prefs["autoUpdate"]==true{updater.start(&ui,&proxy,false);}
                            downloads.update(&ui,true);panel::update(&ui,None,&manager,&pins,&prefs["color"]);win.set_visible(true);let _=ui.focus();if env::args().nth(1).as_deref()==Some("--extensions"){let _=ui.evaluate_script("openExtensions()");}
                            layout = true;
                            if env::args().nth(1).as_deref() == Some("--settings") {
                                let _ = ui.evaluate_script("get('settings').click()");
                            } else if env::args().nth(1).as_deref() == Some("--search") {
                                if let Some(q) = env::args().nth(2) {
                                    let _ = proxy.send_event(Msg::Ui(format!("go {q}")));
                                }
                            } else {
                                navigate = env::args().nth(1).and_then(startup_url);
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
                            if downloads.busy(tabs[idx].id){
 let old=std::mem::replace(&mut tabs[idx],Tab::new(0));if let Some(v)=&old.view{let _=v.set_visible(false);}retired.push(old);
 }active = close_tab(&mut tabs, idx, active, &mut seq);
                            layout = true
                        }
                        "go" | "go18" if !arg.trim().is_empty() => {
                            if prefs["newSearch"] == true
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
        if tabs[active].id!=old_id{
 if screen.player.take().is_some(){
 if let Some(view)=tabs.iter().find(|t|t.id==old_id).and_then(|t|t.view.as_ref()){fullscreen::exit_player(view);}
 }
 if let Some(t)=tabs.iter_mut().find(|t|t.id==old_id){t.used=Instant::now()}
 tabs[active].used=Instant::now();
 if navigate.is_none()&&tabs[active].view.is_none()&&http(&tabs[active].url){navigate=Some(tabs[active].url.clone());}
 }
 if let Some(url) = navigate {
 if url=="sova://downloads"{let _=proxy.send_event(Msg::Ui("downloads".into()));return}
 if tabs[active].url=="sova://downloads"{tabs[active].title="Загрузка…".into();}
 tabs[active].used=Instant::now();
            let tab = &mut tabs[active];
            if tab.view.is_none() {
                let id = tab.id;
                let (a, b, c) = (proxy.clone(), proxy.clone(), proxy.clone());

 let local=url.starts_with("file:").then(||url.clone());let outside=proxy.clone();
 let mut builder = memory::engine(WebViewBuilder::new_with_web_context(&mut profile),eco_start)
 .with_ipc_handler(move|req|{if req.body()=="sova-downloads"{let _=outside.send_event(Msg::Ui("downloads".into()));}else if req.body()=="sova-close-overlay"{let _=outside.send_event(Msg::Ui("outside".into()));}})
 .with_initialization_script(include_str!("outside.js"))
                    .with_browser_extensions_enabled(true)
                    .with_navigation_handler(move|s|http(&s)||s.starts_with("blob:")||s.starts_with("data:")||s=="about:blank"||local.as_ref()==Some(&s))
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
                            let _ = c.send_event(Msg::Open(s));
                        }
                        NewWindowResponse::Deny
                    });
                if !separate {
                    builder = builder.with_environment(ui.environment());
                } else if let Some(v) = tabs.iter().find_map(|t| t.view.as_ref()) {
                    builder = builder.with_environment(v.environment());
                } else if let Some(h)=&host{builder=builder.with_environment(h.environment());
                }
                let v = builder.build_as_child(&win).unwrap();
                if separate&&(!attached||(host.is_none()&&!tabs.iter().any(|t|t.view.is_some()))){attached=manager.attach(&v).is_ok();}host=None;filter(&v, on.clone(), proxy.clone()).unwrap();
 // Store listings can change via history.pushState without loading a new document.
 let changed=proxy.clone();let mut token=0;
 unsafe{
 let _=v.webview().add_SourceChanged(&webview2_com::SourceChangedEventHandler::create(Box::new(move|sender,_|{
 if let Some(core)=sender{
 let mut source=PWSTR::null();core.Source(&mut source)?;
 let s=take_pwstr(source);
 if http(&s){let _=changed.send_event(Msg::Url(id,s));}
 }
 Ok(())
 })),&mut token);
 }
                let _=fullscreen::bind(&v,proxy.clone());
                let _=fullscreen::watch_player(&v,id,proxy.clone());
                if downloads.attach(&v,id,proxy.clone()).is_err(){let _=proxy.send_event(Msg::DownloadError);} tabs[active].view = Some(v);
            }
            let tab = &mut tabs[active];
            tab.url = url.clone();
            let _ = tab.view.as_ref().unwrap().load_url(&url);
            layout = true;
        }
        if layout {
            let full=screen.active();
            if full!=win.fullscreen().is_some(){
                win.set_fullscreen(full.then_some(tao::window::Fullscreen::Borderless(None)));
                let _=ui.evaluate_script(&format!("document.body.classList.toggle('fullscreen',{full})"));
            }
            let size = win.inner_size().to_logical::<f64>(win.scale_factor());
            let (w, h) = (size.width, size.height);
            let _ = ui.set_bounds(rect(w, h, 0.));
 if let Some(f)=&fly{
 if let Ok(bounds)=f.view.bounds(){
 let size=bounds.size.to_logical::<f64>(win.scale_factor());
 let _=f.view.set_bounds(panel::bounds(&win,f.anchor,size.width,size.height));f.round_downloads(&win);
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
                        let _ = v.set_bounds(fullscreen::site_bounds(w,h,win.is_maximized(),full));
                    }
                }
            }
        }
        let data = tabs
            .iter()
            .map(|t| json!([appearance::title(&t.title, &t.url, &prefs), t.url, t.id,t.view.is_none()&&http(&t.url)]))
            .collect::<Vec<_>>();
        let _ = ui.evaluate_script(&format!(
            "render({},{active},{},{hits},{})",
            json!(data),
            on.get(),
            win.is_maximized()
        ));
    });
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
        "https://duckduckgo.com/?q=test&kp=-2"
    );
    assert_eq!(address("https://example.org", true), "https://example.org");
    assert_eq!(address("example.org", false), "https://example.org");
    assert_eq!(address("a & b", false), "https://duckduckgo.com/?q=a+%26+b");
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
