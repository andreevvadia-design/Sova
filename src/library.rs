use super::*;
use serde_json::Value;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Library {
    root: PathBuf,
    pub stars: Vec<Value>,
    pub closed: Vec<String>,
    pending: std::collections::HashMap<usize, Instant>,
}
fn load(path: &std::path::Path) -> Vec<Value> {
    fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
fn eligible(t: &Tab) -> bool {
    !t.incognito
        && Url::parse(&t.url).is_ok_and(|u| {
            matches!(u.scheme(), "https" | "http")
                && u.username().is_empty()
                && u.password().is_none()
        })
}
fn entry(t: &Tab) -> Value {
    let title = if t.title == "Новая вкладка" || t.title.is_empty() {
        t.url.as_str()
    } else {
        &t.title
    };
    json!({"title":title.chars().take(240).collect::<String>(),"url":t.url,"time":SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64})
}
impl Library {
    pub fn new(root: PathBuf) -> Self {
        Self {
            stars: load(&root.join("bookmarks.json")),
            root,
            closed: vec![],
            pending: Default::default(),
        }
    }
    pub fn starred(&self, t: &Tab) -> bool {
        eligible(t) && self.stars.iter().any(|r| r["url"] == t.url)
    }
    pub fn toggle(&mut self, t: &Tab) -> std::io::Result<()> {
        if !eligible(t) {
            return Ok(());
        }
        self.stars = load(&self.root.join("bookmarks.json"));
        let mut next = self.stars.clone();
        if self.starred(t) {
            next.retain(|r| r["url"] != t.url)
        } else {
            next.insert(0, entry(t))
        }
        settings::save(&self.root.join("bookmarks.json"), &json!(next))?;
        self.stars = next;
        Ok(())
    }
    pub fn bar(&self, ui: &WebView) {
        let _ = ui.evaluate_script(&format!(
            "paintStars({})",
            json!(self.stars.iter().take(36).collect::<Vec<_>>())
        ));
    }
    pub fn visit(&mut self, t: &Tab) {
        if eligible(t) {
            self.pending.insert(t.id, Instant::now());
        }
    }
    pub fn close(&mut self, t: &Tab) {
        if eligible(t) {
            self.closed.insert(0, t.url.clone());
            self.closed.truncate(25);
        }
    }
    pub fn flush(&mut self, tabs: &[Tab], force: bool) {
        if self.pending.is_empty() {
            return;
        }
        let mut changed = vec![];
        self.pending.retain(|id, at| {
            if !force && at.elapsed() < Duration::from_millis(450) {
                return true;
            }
            if let Some(t) = tabs.iter().find(|t| t.id == *id && eligible(t)) {
                changed.push(entry(t));
            }
            false
        });
        if changed.is_empty() {
            return;
        }
        let path = self.root.join("history.json");
        let mut history = load(&path);
        for row in changed {
            history.retain(|r| r["url"] != row["url"]);
            history.insert(0, row);
        }
        history.truncate(1000);
        let _ = settings::save(&path, &json!(history));
    }
    pub fn show(&mut self, ui: &WebView, kind: &str, cmd: &str, arg: &str) -> std::io::Result<()> {
        let history = kind == "history";
        let path = self.root.join(if history {
            "history.json"
        } else {
            "bookmarks.json"
        });
        let mut rows = load(&path);
        match cmd {
            "eraseAll" if history => {
                rows.clear();
                self.closed.clear();
                self.pending.clear();
            }
            "erase" => rows.retain(|r| r["url"] != arg),
            "rename" if !history => {
                if let Ok((url, title)) = serde_json::from_str::<(String, String)>(arg) {
                    if let Some(row) = rows.iter_mut().find(|r| r["url"] == url) {
                        if !title.trim().is_empty() {
                            row["title"] =
                                json!(title.trim().chars().take(240).collect::<String>());
                        }
                    }
                }
            }
            _ => {}
        }
        if cmd != "list" {
            settings::save(&path, &json!(rows))?;
        }
        if !history {
            self.stars = rows.clone();
        }
        let _ = ui.evaluate_script(&format!("shelf.draw({}, {})", json!(kind), json!(rows)));
        Ok(())
    }
}

pub fn move_tab(tabs: &mut Vec<Tab>, active: usize, from: usize, to: usize) -> usize {
    if from >= tabs.len() || to >= tabs.len() {
        return active;
    }
    let id = tabs[active].id;
    let pinned = tabs.iter().filter(|t| t.pinned).count();
    let dest = if tabs[from].pinned {
        to.min(pinned.saturating_sub(1))
    } else {
        to.max(pinned)
    };
    let item = tabs.remove(from);
    tabs.insert(dest.min(tabs.len()), item);
    tabs.iter().position(|t| t.id == id).unwrap()
}

#[test]
fn separate_history_and_stars() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = Library::new(dir.path().into());
    let mut tabs = vec![Tab::new(1), Tab::new(2), Tab::new(3)];
    tabs[0].url = "https://example.org/a".into();
    tabs[1].url = "https://example.org/b".into();
    tabs[1].incognito = true;
    tabs[2].url = "https://example.org/c".into();
    tabs[2].incognito = true;
    for t in &tabs {
        lib.toggle(t).unwrap();
        lib.visit(t);
        lib.close(t);
    }
    lib.flush(&tabs, true);
    assert_eq!(lib.closed, vec![tabs[0].url.clone()]);
    assert_eq!(load(&dir.path().join("history.json")).len(), 1);
    assert_eq!(Library::new(dir.path().into()).stars.len(), 1);
    lib.toggle(&tabs[0]).unwrap();
    assert!(lib.stars.is_empty());
    tabs[0].pinned = true;
    assert_eq!(move_tab(&mut tabs, 2, 2, 0), 1);
    assert_eq!(tabs[0].id, 1);
    assert_eq!(tabs[1].id, 3);
}
