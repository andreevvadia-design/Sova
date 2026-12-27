use super::*;
use serde_json::Value;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use webview2_com::DownloadStartingEventHandler;
use windows::core::{Interface, BOOL};

#[derive(Clone)]
pub struct Downloads(Rc<RefCell<State>>);
struct State {
    path: PathBuf,
    history: Vec<Value>,
    jobs: Vec<Job>,
    next: u64,
    last: String,
}
struct Job {
    private: bool,
    tab: usize,
    op: ICoreWebView2DownloadOperation,
    row: Value,
    speed: Speed,
    final_file: FinalFile,
}

// WebView2 can keep reporting IN_PROGRESS after renaming the completed file.
// Never infer completion from the progress counter alone.
#[derive(Default)]
struct FinalFile(Option<(SystemTime, u64, Instant)>);
impl FinalFile {
    fn stable(&mut self, path: &Path, bytes: i64, total: i64, now: Instant) -> bool {
        use std::os::windows::fs::OpenOptionsExt;
        let previous = self.0.take();
        if total <= 0 || bytes != total {
            return false;
        }
        let mut partial = path.as_os_str().to_owned();
        partial.push(".crdownload");
        if !matches!(Path::new(&partial).try_exists(), Ok(false)) {
            return false;
        }
        // FILE_SHARE_READ only: refuse a file still open for writing or deletion.
        let Ok(file) = fs::OpenOptions::new().read(true).share_mode(1).open(path) else {
            return false;
        };
        let Ok(meta) = file.metadata() else {
            return false;
        };
        if !meta.is_file() || meta.len() != total as u64 {
            return false;
        }
        let Ok(modified) = meta.modified() else {
            return false;
        };
        let since = previous
            .filter(|(m, len, _)| *m == modified && *len == meta.len())
            .map(|(_, _, t)| t)
            .unwrap_or(now);
        self.0 = Some((modified, meta.len(), since));
        now.duration_since(since) >= Duration::from_secs(2)
    }
}

#[derive(Default)]
struct Speed {
    sample: Option<(Instant, i64)>,
    rate: f64,
}
impl Speed {
    fn remaining(&mut self, now: Instant, bytes: i64, total: i64) -> String {
        if total > 0 && bytes >= total {
            return "Завершение…".into();
        }
        let (start, prev) = *self.sample.get_or_insert((now, bytes));
        let elapsed = now.duration_since(start).as_secs_f64();
        if elapsed >= 0.3 && bytes > prev {
            let speed = (bytes - prev) as f64 / elapsed;
            self.rate = if self.rate <= 0. {
                speed
            } else {
                0.65 * self.rate + 0.35 * speed
            };
            self.sample = Some((now, bytes));
        } else if elapsed >= 4. && bytes == prev {
            self.rate = 0.;
            return "Ожидание данных…".into();
        }
        if total <= 0 {
            return "Загрузка".into();
        }
        if self.rate <= 0. {
            return "Оценка времени…".into();
        }
        let seconds = ((total - bytes) as f64 / self.rate).ceil() as u64;
        match seconds {
            0..=59 => format!("Осталось ≈ {seconds} с"),
            60..=3599 => format!("Осталось ≈ {} мин", seconds.div_ceil(60)),
            _ => format!(
                "Осталось ≈ {} ч {} мин",
                seconds / 3600,
                seconds % 3600 / 60
            ),
        }
    }
}
fn choose(path: &Path, active: &[Job]) -> Option<PathBuf> {
    if !path.is_absolute() || !path.parent()?.is_dir() {
        return None;
    }
    let stem = path.file_stem()?.to_string_lossy();
    let ext = path
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    for n in 0..10000 {
        let p = if n == 0 {
            path.to_path_buf()
        } else {
            path.with_file_name(format!("{stem} ({n}){ext}"))
        };
        if !p.exists()
            && !active
                .iter()
                .any(|j| j.row["path"] == p.to_string_lossy().as_ref())
        {
            return Some(p);
        }
    }
    None
}
impl Downloads {
    pub fn new(path: PathBuf) -> Self {
        let history: Vec<Value> = fs::read(&path)
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default();
        let next = history
            .iter()
            .filter_map(|r| r["id"].as_u64())
            .max()
            .unwrap_or(0)
            + 1;
        Self(Rc::new(RefCell::new(State {
            path,
            history,
            jobs: vec![],
            next,
            last: String::new(),
        })))
    }
    pub fn attach(
        &self,
        v: &WebView,
        tab: usize,
        private: bool,
        proxy: crate::Router,
    ) -> windows::core::Result<()> {
        let jobs = self.clone();
        unsafe {
            let mut token = 0;
            v.webview().cast::<ICoreWebView2_4>()?.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(move|_,args|{
 let Some(args)=args else{return Ok(())};
 let op=args.DownloadOperation()?;
 let mut raw=PWSTR::null();args.ResultFilePath(&mut raw)?;
 let target=PathBuf::from(take_pwstr(raw));
 let Some(file)=choose(&target,&jobs.0.borrow().jobs) else{
 args.SetCancel(true)?;
 let _=proxy.send_event(Msg::DownloadError);return Ok(())};
 let mut uri=PWSTR::null();op.Uri(&mut uri)?;
 let src=take_pwstr(uri);
 let domain=if private{String::from("Приватная вкладка")}else{Url::parse(&src).ok().and_then(|u|u.host_str().map(str::to_string)).unwrap_or_default()};
 args.SetResultFilePath(&HSTRING::from(file.as_path()))?;
 args.SetHandled(true)?;
 let mut state=jobs.0.borrow_mut();let id=state.next;state.next+=1;
 let row=json!({"id":id,"path":file,"name":file.file_name().unwrap().to_string_lossy(),"source":domain,"time":SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64,"state":"running"});
 let changed=proxy.clone();
 let mut state_token=0;
 let _=op.add_StateChanged(&webview2_com::StateChangedEventHandler::create(Box::new(move|_,_|{
 let _=changed.send_event(Msg::Transfer);Ok(())
 })),&mut state_token);
 state.jobs.push(Job{private,tab,op,row,speed:Speed::default(),final_file:FinalFile::default()});
 let _=proxy.send_event(Msg::DownloadStarted);
 let _=proxy.send_event(Msg::Transfer);
 Ok(())
 })),&mut token)?;
        }
        Ok(())
    }
    pub fn busy(&self, id: usize) -> bool {
        self.0.borrow().jobs.iter().any(|j| j.tab == id)
    }
    pub fn active_count(&self) -> usize {
        self.0.borrow().jobs.len()
    }
    pub fn running(&self) -> bool {
        self.active_count() != 0
    }
    pub fn update(&self, ui: &WebView, force: bool) {
        let mut state = self.0.borrow_mut();
        let mut finished = Vec::new();
        state.jobs.retain_mut(|j| {
            let mut status = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
            let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
            let mut resumable = BOOL::default();
            let (mut bytes, mut total) = (0, -1);
            unsafe {
                if j.op.State(&mut status).is_err() {
                    status = COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED
                }
                let _ = j.op.BytesReceived(&mut bytes);
                let _ = j.op.TotalBytesToReceive(&mut total);
                if status == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
                    let _ = j.op.InterruptReason(&mut reason);
                    let _ = j.op.CanResume(&mut resumable);
                }
            }
            let finalizing =
                status == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS && total > 0 && bytes == total;
            let saved = if finalizing {
                j.row["path"].as_str().is_some_and(|path| {
                    j.final_file
                        .stable(Path::new(path), bytes, total, Instant::now())
                })
            } else {
                j.final_file = FinalFile::default();
                false
            };
            let label = if status == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED || saved {
                "done"
            } else if status == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                "running"
            } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                "cancelled"
            } else if resumable.as_bool() {
                "paused"
            } else {
                "failed"
            };
            j.row["bytes"] = json!(bytes);
            j.row["total"] = json!(total);
            j.row["state"] = json!(label);
            if label == "running" {
                j.row["eta"] = json!(j.speed.remaining(Instant::now(), bytes, total));
            } else {
                j.speed = Speed::default();
                j.row.as_object_mut().unwrap().remove("eta");
            }
            if matches!(label, "running" | "paused") {
                true
            } else {
                if label == "failed" {
                    j.row["reason"] = json!(reason.0);
                }
                if !j.private {
                    finished.push(j.row.clone());
                }
                false
            }
        });
        if !finished.is_empty() {
            for item in finished {
                state.history.insert(0, item);
            }
            state.history.truncate(200);
            let _ = settings::save(&state.path, &json!(state.history));
        }
        let rows = state
            .jobs
            .iter()
            .rev()
            .map(|j| &j.row)
            .chain(state.history.iter())
            .collect::<Vec<_>>();
        let data = json!(rows).to_string();
        if force || data != state.last {
            let _ = ui.evaluate_script(&format!("showDownloads({data})"));
            state.last = data;
        }
    }
    pub fn preview(&self, p: &panel::Panel, color: &Value) {
        let s = self.0.borrow();
        let rows = s
            .jobs
            .iter()
            .rev()
            .map(|j| &j.row)
            .chain(s.history.iter())
            .take(5)
            .collect::<Vec<_>>();
        let _ = p.view.evaluate_script(&format!(
            "draw({},{},{})",
            json!(rows),
            json!(panel::accent_color(color)),
            !s.history.is_empty()
        ));
    }
    // Persist first, so a failed write cannot make deleted entries reappear on restart.
    pub fn forget(&self, id: Option<u64>) -> std::io::Result<()> {
        let mut state = self.0.borrow_mut();
        let next: Vec<_> = match id {
            None => Vec::new(),
            Some(id) => state
                .history
                .iter()
                .filter(|r| r["id"] != id)
                .cloned()
                .collect(),
        };
        settings::save(&state.path, &json!(next))?;
        state.history = next;
        Ok(())
    }
    pub fn command(&self, cmd: &str, id: u64, ui: &WebView) {
        let s = self.0.borrow();
        if cmd == "folder" {
            let _ = Command::new("explorer.exe").arg("shell:Downloads").spawn();
        } else if cmd == "reveal" {
            if let Some(p) = s
                .history
                .iter()
                .find(|r| r["id"] == id && r["state"] == "done")
                .and_then(|r| r["path"].as_str())
                .map(PathBuf::from)
            {
                if p.is_file() {
                    let _ = Command::new("explorer.exe").arg("/select,").arg(p).spawn();
                } else {
                    let _ = ui.evaluate_script("downloadNotice('Файл перемещён или удалён')");
                }
            }
        } else if let Some(j) = s.jobs.iter().find(|j| j.row["id"] == id) {
            unsafe {
                let _ = match cmd {
                    "pause" => j.op.Pause(),
                    "resume" => j.op.Resume(),
                    "cancel" => j.op.Cancel(),
                    _ => Ok(()),
                };
            }
        }
        drop(s);
        self.update(ui, true)
    }
}
#[test]
fn safe_duplicate() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("Файл.zip");
    fs::write(&p, "test").unwrap();
    assert_eq!(choose(&p, &[]), Some(t.path().join("Файл (1).zip")));
    assert!(choose(Path::new("test"), &[]).is_none());
}

#[test]
fn remaining_time() {
    let mut speed = Speed::default();
    let t = Instant::now();
    assert_eq!(speed.remaining(t, 0, 100), "Оценка времени…");
    assert_eq!(
        speed.remaining(t + Duration::from_secs(1), 20, 100),
        "Осталось ≈ 4 с"
    );
    assert_eq!(
        speed.remaining(t + Duration::from_secs(6), 20, 100),
        "Ожидание данных…"
    );
    assert_eq!(
        speed.remaining(t + Duration::from_secs(7), 100, 100),
        "Завершение…"
    );
    assert_eq!(Speed::default().remaining(t, 100, -1), "Загрузка");
}

#[test]
fn verify_finished_download() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Sova.exe");
    let partial = dir.path().join("Sova.exe.crdownload");
    let mut check = FinalFile::default();
    let start = Instant::now();
    let later = |n| start + Duration::from_secs(n);
    assert!(!check.stable(&path, 4, 4, start));
    fs::write(&path, b"abc").unwrap();
    assert!(!check.stable(&path, 4, 4, later(3)));
    fs::write(&path, b"abcd").unwrap();
    fs::write(&partial, b"part").unwrap();
    assert!(!check.stable(&path, 4, 4, later(6)));
    fs::remove_file(&partial).unwrap();
    let writer = fs::OpenOptions::new().write(true).open(&path).unwrap();
    assert!(!check.stable(&path, 4, 4, later(9)));
    drop(writer);
    assert!(!check.stable(&path, 4, 4, later(12)));
    assert!(!check.stable(&path, 4, 4, later(13)));
    assert!(check.stable(&path, 4, 4, later(14)));
    assert!(!check.stable(&path, 3, 4, later(15)));
    assert!(!check.stable(&path, 4, -1, later(16)));
}

pub fn clear_native(
    view: &WebView,
    complete: impl Fn(bool) + 'static,
) -> windows::core::Result<()> {
    unsafe {
        let profile = view
            .webview()
            .cast::<ICoreWebView2_13>()?
            .Profile()?
            .cast::<ICoreWebView2Profile2>()?;
        profile.ClearBrowsingData(
            COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY,
            &webview2_com::ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
                complete(result.is_ok());
                Ok(())
            })),
        )
    }
}

#[test]
fn clear_all_download_history() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("downloads.json");
    let file = root.path().join("keep.txt");
    fs::write(&file, b"keep").unwrap();
    let rows: Vec<_> = (1..=16)
        .map(|id| json!({"id":id,"path":file,"state":(["done","failed","cancelled"][id%3])}))
        .collect();
    settings::save(&path, &json!(rows)).unwrap();
    let dl = Downloads::new(path.clone());
    assert_eq!(dl.0.borrow().history.len(), 16);
    dl.forget(Some(2)).unwrap();
    assert_eq!(dl.0.borrow().history.len(), 15);
    dl.forget(None).unwrap();
    assert!(Downloads::new(path).0.borrow().history.is_empty());
    assert_eq!(fs::read(file).unwrap(), b"keep");
}
#[test]
fn clear_failure_preserves_history() {
    let dir = tempfile::tempdir().unwrap();
    let dl = Downloads::new(dir.path().join("missing").join("downloads.json"));
    dl.0.borrow_mut().history.push(json!({"id":1}));
    assert!(dl.forget(None).is_err());
    assert_eq!(dl.0.borrow().history.len(), 1);
}
