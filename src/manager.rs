use crate::{store, Msg};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::BTreeMap,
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
        self.errors
            .borrow_mut()
            .insert(key.into(), "WebView2 не подключил расширение".into());
        self.notify("");
    }
    pub fn attach(&self, v: &WebView) -> windows::core::Result<()> {
        self.items.borrow_mut().clear();
        self.errors.borrow_mut().clear();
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
                            this.items.borrow_mut().insert(key, found);
                            continue;
                        }
                        let handler = this.clone();
                        let folder = key.clone();
                        let result = prof.AddBrowserExtension(
                            &HSTRING::from(dir.as_path()),
                            &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(
                                move |result, entry| {
                                    if let (Ok(()), Some(e)) = (result, entry) {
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
            let mut data = store::summary(&path, &key).unwrap_or_else(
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

            if let Some(id) = data["id"].as_str().map(str::to_owned) {
                if let Ok(m) = serde_json::from_slice(
                    &fs::read(path.join("manifest.json")).unwrap_or_default(),
                ) {
                    data["icon"] = json!(icon(&path, &m));
                    data["launch"] = json!(launch_url(&m, &id));
                }
            }
            // Only the toolbar uses this placeholder. Launch requires a live extension.
            if !self.resolved(&key) {
                if let Ok(m) = serde_json::from_slice(
                    &fs::read(path.join("manifest.json")).unwrap_or_default(),
                ) {
                    data["preview"] = json!(launch_url(&m, &key).is_some());
                    data["icon"] = json!(icon(&path, &m));
                }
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
    if id.len() != 32 || !id.bytes().all(|x| (b'a'..=b'p').contains(&x)) {
        return None;
    }
    let base = url::Url::parse(&format!("chrome-extension://{id}/")).ok()?;
    for v in [
        &m["action"]["default_popup"],
        &m["browser_action"]["default_popup"],
        &m["options_ui"]["page"],
        &m["options_page"],
    ] {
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
    for icons in [&m["action"]["default_icon"], &m["icons"]] {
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
    fn probe(v: &WebView, url: &str, script: &str) -> String {
        let (tx, rx) = channel();
        let mut token = 0;
        unsafe {
            v.webview()
                .add_NavigationCompleted(
                    &webview2_com::NavigationCompletedEventHandler::create(Box::new(
                        move |_, _| {
                            let _ = tx.send(());
                            Ok(())
                        },
                    )),
                    &mut token,
                )
                .unwrap();
        }
        if !url.is_empty() {
            v.load_url(url).unwrap();
        }
        webview2_com::wait_with_pump(rx).unwrap();
        unsafe {
            v.webview().remove_NavigationCompleted(token).unwrap();
        }
        let (tx, rx) = channel();
        v.evaluate_script_with_callback(script, move |s| {
            let _ = tx.send(s);
        })
        .unwrap();
        webview2_com::wait_with_pump(rx).unwrap()
    }
    assert_eq!(
        probe(
            &v,
            "https://fixture.invalid/index.html",
            "document.documentElement.dataset.loaded==='yes'"
        ),
        "true"
    );
    let url = format!("chrome-extension://{id}/popup.html");
    let p = crate::panel::Panel::new(
        win,
        v.environment(),
        crate::Router::new(events.create_proxy(), 1),
        1,
        500.,
        &id,
        &url,
        1,
    )
    .unwrap();
    assert_eq!(
        probe(&p.view, "", "document.title==='Panel'&&!!chrome.runtime.id"),
        "true"
    );
}
