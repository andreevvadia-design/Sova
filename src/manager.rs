use crate::{store, Msg};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};
use webview2_com::{
    take_pwstr, BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
    Microsoft::Web::WebView2::Win32::*, ProfileAddBrowserExtensionCompletedHandler,
    ProfileGetBrowserExtensionsCompletedHandler,
};
use windows::core::{Interface, BOOL, HSTRING, PWSTR};
use wry::{WebView, WebViewBuilderExtWindows, WebViewExtWindows};

#[derive(Clone)]
pub struct Manager {
    root: PathBuf,
    items: Rc<RefCell<BTreeMap<String, ICoreWebView2BrowserExtension>>>,
    pending: Rc<RefCell<BTreeSet<String>>>,
    errors: Rc<RefCell<BTreeMap<String, String>>>,
    proxy: crate::Router,
}
fn dirs(root: &Path) -> Vec<(String, PathBuf)> {
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let dir = e.path();
            if !e.file_type().ok()?.is_dir() || !dir.join("manifest.json").is_file() {
                return None;
            }
            Some((e.file_name().into_string().ok()?, dir))
        })
        .collect()
}
fn archive(root: &Path, key: &str) -> std::io::Result<()> {
    let source = dirs(root)
        .into_iter()
        .find(|(folder, _)| folder == key)
        .ok_or(std::io::ErrorKind::NotFound)?
        .1;
    let dest = root.parent().unwrap().join("RemovedExtensions");
    fs::create_dir_all(&dest)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    fs::rename(source, dest.join(format!("{key}-{stamp}")))
}
impl Manager {
    pub fn new(root: PathBuf, proxy: crate::Router) -> Self {
        Self {
            root,
            proxy,
            items: Default::default(),
            pending: Default::default(),
            errors: Default::default(),
        }
    }
    pub fn start_host(
        &self,
        profile: &mut wry::WebContext,
        win: &tao::window::Window,
        eco: bool,
    ) -> Option<WebView> {
        let v = crate::memory::engine(wry::WebViewBuilder::new_with_web_context(profile), eco)
            .with_visible(false)
            .with_browser_extensions_enabled(true)
            .build_as_child(win)
            .ok()?;
        self.attach(&v).ok()?;
        let _ = v.set_memory_usage_level(wry::MemoryUsageLevel::Low);
        Some(v)
    }
    pub fn resolved(&self, key: &str) -> bool {
        self.items.borrow().contains_key(key) || self.errors.borrow().contains_key(key)
    }
    fn notify(&self, text: &str) {
        let _ = self.proxy.send_event(Msg::Manager(text.to_string()));
    }
    fn failed(&self, key: &str) {
        self.pending.borrow_mut().remove(key);
        self.errors
            .borrow_mut()
            .insert(key.into(), "WebView2 не подключил расширение".into());
        self.notify("");
    }
    pub fn attach(&self, v: &WebView) -> windows::core::Result<()> {
        self.sync(v, true)
    }
    // Other windows refresh their handles after a profile change, without
    // starting another installation or emitting another change notification.
    pub fn sync(&self, v: &WebView, install: bool) -> windows::core::Result<()> {
        self.items
            .borrow_mut()
            .retain(|key, _| self.root.join(key).join("manifest.json").is_file());
        if install {
            self.errors.borrow_mut().clear();
        }
        let this = self.clone();
        unsafe {
            let profile = v
                .webview()
                .cast::<ICoreWebView2_13>()?
                .Profile()?
                .cast::<ICoreWebView2Profile7>()?;
            let prof = profile.clone();
            profile.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(
                Box::new(move |status, list| {
                    let mut known = BTreeMap::new();
                    if let (Ok(()), Some(list)) = (status, list) {
                        let mut n = 0;
                        list.Count(&mut n)?;
                        for i in 0..n {
                            let entry = list.GetValueAtIndex(i)?;
                            let mut p = PWSTR::null();
                            entry.Id(&mut p)?;
                            known.insert(take_pwstr(p), entry);
                        }
                    }
                    for (key, dir) in dirs(&this.root) {
                        if let Some(found) = known.remove(&key) {
                            this.errors.borrow_mut().remove(&key);
                            this.items.borrow_mut().insert(key, found);
                            continue;
                        }
                        if !install || !this.pending.borrow_mut().insert(key.clone()) {
                            continue;
                        }
                        let handler = this.clone();
                        let folder = key.clone();
                        let result = prof.AddBrowserExtension(
                            &HSTRING::from(dir.as_path()),
                            &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(
                                move |result, entry| {
                                    if let (Ok(()), Some(e)) = (result, entry) {
                                        handler.pending.borrow_mut().remove(&folder);
                                        handler.errors.borrow_mut().remove(&folder);
                                        handler.items.borrow_mut().insert(folder.clone(), e);
                                        handler.notify(
                                            "Расширение подключено. Обновите открытые сайты.",
                                        );
                                    } else {
                                        handler.failed(&folder)
                                    }
                                    Ok(())
                                },
                            )),
                        );
                        if result.is_err() {
                            this.failed(&key)
                        }
                    }
                    this.notify("");
                    Ok(())
                }),
            ))
        }
    }
    pub fn list(&self) -> Value {
        let mut rows = Vec::new();
        for (key, path) in dirs(&self.root) {
            let manifest: Value = fs::read(path.join("manifest.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default();
            let mut data = store::summary(&path, &key, &manifest).unwrap_or_else(
                || json!({"name":key,"version":"?","permissions":[],"optional":[]}),
            );
            data["folder"] = json!(key);
            if let Some(entry) = self.items.borrow().get(&key) {
                unsafe {
                    let mut enabled = BOOL::default();
                    let mut name = PWSTR::null();
                    let mut id = PWSTR::null();
                    if entry.IsEnabled(&mut enabled).is_ok() {
                        data["enabled"] = json!(enabled.as_bool())
                    }
                    if entry.Name(&mut name).is_ok() {
                        data["name"] = json!(take_pwstr(name))
                    }
                    if entry.Id(&mut id).is_ok() {
                        data["id"] = json!(take_pwstr(id))
                    }
                }
            }
            if let Some(error) = self.errors.borrow().get(&key) {
                data["error"] = json!(error)
            }

            data["icon"] = json!(icon(&path, &manifest));
            if let Some(id) = data["id"].as_str().map(str::to_owned) {
                data["launch"] = json!(launch_url(&manifest, &id));
                data["options"] = json!(options_url(&manifest, &id));
                data["side"] = json!(side_url(&manifest, &id));
            }
            if !self.resolved(&key) {
                data["preview"] = json!(data["launch"].is_string());
            }
            rows.push(data)
        }
        json!(rows)
    }
    pub fn action(&self, cmd: &str, key: &str) {
        let current = self.items.borrow().get(key).cloned();
        let this = self.clone();
        let folder = key.to_owned();
        if cmd == "removeExt" {
            let finish = move || {
                this.items.borrow_mut().remove(&folder);
                this.errors.borrow_mut().remove(&folder);
                if archive(&this.root, &folder).is_ok() {
                    this.notify("Расширение удалено из Sova. Файлы перенесены в RemovedExtensions.")
                } else {
                    this.notify("Не удалось переместить папку расширения.")
                }
            };
            if let Some(item) = current {
                let report = self.clone();
                let result = unsafe {
                    item.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(
                        move |status| {
                            if status.is_ok() {
                                finish()
                            } else {
                                report.notify("WebView2 не смог удалить расширение.")
                            }
                            Ok(())
                        },
                    )))
                };
                if result.is_err() {
                    self.notify("Не удалось удалить расширение.")
                }
            } else {
                finish()
            }
            return;
        }
        if let Some(item) = current {
            let enable = cmd == "enableExt";
            let result = unsafe {
                item.Enable(
                    enable,
                    &BrowserExtensionEnableCompletedHandler::create(Box::new(move |status| {
                        this.notify(if status.is_err() {
                            "Не удалось изменить состояние."
                        } else if enable {
                            "Включено. Обновите открытые сайты."
                        } else {
                            "Выключено. Обновите открытые сайты."
                        });
                        Ok(())
                    })),
                )
            };
            if result.is_err() {
                self.notify("WebView2 не смог изменить состояние.")
            }
        } else {
            self.notify("Перезапустите Sova для подключения.")
        }
    }
}
#[test]
fn archive_only_selected() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Extensions");
    for name in ["a", "b"] {
        fs::create_dir_all(root.join(name)).unwrap();
        fs::write(root.join(name).join("manifest.json"), "{}").unwrap();
    }
    assert!(archive(&root, "..").is_err());
    archive(&root, "a").unwrap();
    assert!(!root.join("a").exists());
    assert!(root.join("b").exists());
    assert_eq!(dirs(&tmp.path().join("RemovedExtensions")).len(), 1);
}
fn launch_url(m: &Value, id: &str) -> Option<String> {
    local_page(
        id,
        &[
            &m["action"]["default_popup"],
            &m["browser_action"]["default_popup"],
            &m["page_action"]["default_popup"],
        ],
    )
    .or_else(|| side_url(m, id))
    .or_else(|| options_url(m, id))
}
fn options_url(m: &Value, id: &str) -> Option<String> {
    local_page(id, &[&m["options_ui"]["page"], &m["options_page"]])
}
fn side_url(m: &Value, id: &str) -> Option<String> {
    local_page(id, &[&m["side_panel"]["default_path"]])
}
fn local_page(id: &str, paths: &[&Value]) -> Option<String> {
    if !store::valid(id) {
        return None;
    }
    let base = url::Url::parse(&format!("chrome-extension://{id}/")).ok()?;
    for v in paths {
        if let Some(path) = v.as_str().filter(|s| !s.trim().is_empty()) {
            if let Ok(dest) = base.join(path) {
                if dest.scheme() == base.scheme()
                    && dest.host_str() == Some(id)
                    && dest.port().is_none()
                    && dest.username().is_empty()
                    && dest.password().is_none()
                {
                    return Some(dest.into());
                }
            }
        }
    }
    None
}
#[test]
fn extension_pages() {
    let id = "a".repeat(32);
    let m = json!({"action":{"default_popup":"popup.html"},"options_ui":{"page":"settings.html"},"side_panel":{"default_path":"side.html"}});
    assert!(launch_url(&m, &id).unwrap().ends_with("/popup.html"));
    assert!(options_url(&m, &id).unwrap().ends_with("/settings.html"));
    assert!(side_url(&m, &id).unwrap().ends_with("/side.html"));
    assert!(
        launch_url(&json!({"page_action":{"default_popup":"page.html"}}), &id)
            .unwrap()
            .ends_with("/page.html")
    );
    assert!(
        launch_url(&json!({"side_panel":{"default_path":"side.html"}}), &id)
            .unwrap()
            .ends_with("/side.html")
    );
    assert!(options_url(&json!({"options_page":"https://example.org"}), &id).is_none());
    assert!(side_url(
        &json!({"side_panel":{"default_path":"//other/page.html"}}),
        &id
    )
    .is_none());
    assert!(launch_url(&m, "bad-id").is_none());
}
#[test]
fn launch_only_local_ui() {
    let id = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
    assert_eq!(
        launch_url(
            &json!({"action":{"default_popup":"ui/popup/index.html"}}),
            id
        ),
        Some(format!("chrome-extension://{id}/ui/popup/index.html"))
    );
    assert_eq!(
        launch_url(&json!({"options_page":"https://example.org"}), id),
        None
    );
    assert_eq!(
        launch_url(&json!({"action":{"default_popup":"//other/page.html"}}), id),
        None
    );
}
fn icon(dir: &Path, m: &Value) -> Option<String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let root = dir.canonicalize().ok()?;
    for icons in [
        &m["action"]["default_icon"],
        &m["browser_action"]["default_icon"],
        &m["page_action"]["default_icon"],
        &m["icons"],
    ] {
        let paths = ["32", "38", "48", "24", "19", "16", "64", "128"]
            .into_iter()
            .filter_map(|s| icons[s].as_str())
            .chain(icons.as_str());
        for path in paths {
            let Ok(full) = root.join(path.trim_start_matches('/')).canonicalize() else {
                continue;
            };
            if !full.starts_with(&root) || !full.is_file() || full.metadata().ok()?.len() > 131072 {
                continue;
            }
            let bytes = fs::read(full).ok()?;
            if bytes.starts_with(b"\x89PNG") {
                return Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes)));
            }
        }
    }
    None
}

#[cfg(test)]
pub fn smoke(win: &tao::window::Window, events: &tao::event_loop::EventLoop<Msg>, root: &Path) {
    use std::sync::mpsc::channel;
    let folder = root.join("sample");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("manifest.json"),r#"{"manifest_version":3,"name":"Sova test","version":"1.0","action":{"default_popup":"popup.html"},"content_scripts":[{"matches":["https://fixture.invalid/*"],"js":["test.js"],"run_at":"document_end"}]}"#).unwrap();
    fs::write(
        folder.join("test.js"),
        "document.documentElement.dataset.loaded='yes'",
    )
    .unwrap();
    fs::write(
        folder.join("popup.html"),
        "<title>Panel</title><body>Extension</body>",
    )
    .unwrap();
    let www = root.join("site");
    fs::create_dir_all(&www).unwrap();
    fs::write(www.join("index.html"), "<body>Web</body>").unwrap();
    let mut ctx = wry::WebContext::new(Some(root.join("Engine")));
    let v = wry::WebViewBuilder::new_with_web_context(&mut ctx)
        .with_browser_extensions_enabled(true)
        .build_as_child(win)
        .unwrap();
    let (tx, rx) = channel();
    unsafe {
        let core = v.webview();
        core.cast::<ICoreWebView2_3>()
            .unwrap()
            .SetVirtualHostNameToFolderMapping(
                &HSTRING::from("fixture.invalid"),
                &HSTRING::from(www.as_path()),
                COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY,
            )
            .unwrap();
        let profile = core
            .cast::<ICoreWebView2_13>()
            .unwrap()
            .Profile()
            .unwrap()
            .cast::<ICoreWebView2Profile7>()
            .unwrap();
        profile
            .AddBrowserExtension(
                &HSTRING::from(folder.as_path()),
                &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(
                    move |result, ext| {
                        let mut p = PWSTR::null();
                        if let (Ok(()), Some(e)) = (result, ext) {
                            e.Id(&mut p)?;
                        }
                        let _ = tx.send(take_pwstr(p));
                        Ok(())
                    },
                )),
            )
            .unwrap();
    }
    let id = webview2_com::wait_with_pump(rx).unwrap();
    assert_eq!(id.len(), 32);
    // A cached extension page can finish navigating before Panel::new returns.
    // Wait for the actual document and runtime instead of a potentially missed event.
    fn inspect(v: &WebView, script: &str) -> String {
        let (tx, rx) = channel();
        v.evaluate_script_with_callback(script, move |s| {
            let _ = tx.send(s);
        })
        .unwrap();
        webview2_com::wait_with_pump(rx).unwrap()
    }
    fn wait_for(mut ready: impl FnMut() -> bool, message: &str) {
        let start = std::time::Instant::now();
        while !ready() {
            assert!(
                start.elapsed() < std::time::Duration::from_secs(15),
                "{message}"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    v.load_url("https://fixture.invalid/index.html").unwrap();
    wait_for(
        || inspect(&v, "document.documentElement?.dataset.loaded==='yes'") == "true",
        "No content script in fixture",
    );
    let router = crate::Router::new(events.create_proxy(), 1);
    let open = |key: &str, url: &str| {
        crate::panel::Panel::new(win, v.environment(), router.clone(), 1, 500., key, url, 1)
            .unwrap()
    };
    let url = format!("chrome-extension://{id}/popup.html");
    for key in [id.clone(), format!("options:{id}"), format!("side:{id}")] {
        let p = open(&key, &url);
        wait_for(
            || inspect(&p.view, "document.title==='Panel'&&!!chrome.runtime?.id") == "true",
            "Extension panel did not open",
        );
    }
    if std::env::var_os("SOVA_READER_SMOKE").is_some() {
        let reader = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        let dir = root.join("Extensions");
        fs::create_dir_all(&dir).unwrap();
        let crx =
            fs::read(".tools/check.crx").expect("Dark Reader test fixture in .tools/check.crx");
        store::unpack(&crx, reader, &dir)
            .unwrap()
            .install(&dir)
            .unwrap();
        let manager = Manager::new(dir.clone(), router.clone());
        manager.attach(&v).unwrap();
        let await_extension = |m: &Manager| {
            wait_for(
                || {
                    inspect(&v, "true");
                    m.resolved(reader)
                },
                "Dark Reader not resolved",
            );
            let row = m.list()[0].clone();
            assert_eq!(
                row["enabled"], true,
                "Dark Reader failed to enable: {}",
                row["error"]
            );
            assert_eq!(row["id"], reader);
            row
        };
        let row = await_extension(&manager);
        v.load_url("https://fixture.invalid/index.html?reader")
            .unwrap();
        wait_for(
            || {
                inspect(&v,"location.search==='?reader' && document.documentElement.dataset.loaded==='yes'")=="true"
            },
            "Extension script on the new page",
        );
        let other = Manager::new(dir, router.clone());
        other.sync(&v, false).unwrap();
        assert_eq!(await_extension(&other)["launch"], row["launch"]);
        let p = open(
            reader,
            row["launch"].as_str().expect("Dark Reader popup URL"),
        );
        let test=format!("document.readyState==='complete'&&chrome.runtime?.id==='{reader}'&&document.body?.childElementCount>0");
        wait_for(
            || inspect(&p.view, &test) == "true",
            "Dark Reader popup not loaded",
        );
        let mut applied = false;
        for _ in 0..50 {
            applied = inspect(
                &v,
                "!!document.querySelector('style.darkreader,html[data-darkreader-mode]')",
            ) == "true";
            if applied {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(applied, "Dark Reader did not style the test site");
        println!("Reader theme applied on local website: {applied}");
        println!(
            "Dark Reader {} popup loaded. chrome.tabs.query type: {}",
            row["version"],
            inspect(&p.view, "typeof chrome.tabs?.query")
        );
    }
}
