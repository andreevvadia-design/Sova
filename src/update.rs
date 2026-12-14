use crate::Msg;
use rsa::sha2::{Digest, Sha256};
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{Cursor, Read},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
use tao::event_loop::EventLoopProxy;
use wry::WebView;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "andreevvadia-design/Sova";
const INVALID: &str = "Не удалось проверить пакет обновления. Файлы Sova не изменены.";
const NETWORK: &str = "GitHub недоступен. Проверьте подключение и повторите попытку.";
const LIMIT: u64 = 32 * 1024 * 1024;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Debug)]
pub struct Release {
    version: String,
    url: String,
    digest: String,
    size: u64,
}
pub struct Package {
    dir: tempfile::TempDir,
    digest: String,
}
pub enum Event {
    Checked(Result<Option<Release>>),
    Downloaded(Result<Package>),
}

fn version(s: &str) -> Option<[u32; 4]> {
    let fields: Vec<_> = s.split('.').collect();
    if !(3..=4).contains(&fields.len()) {
        return None;
    }
    let mut v = [0; 4];
    for (i, n) in fields.iter().enumerate() {
        if n.is_empty()
            || !n.bytes().all(|b| b.is_ascii_digit())
            || n.len() > 1 && n.starts_with('0')
        {
            return None;
        }
        v[i] = n.parse().ok()?;
    }
    Some(v)
}
fn parse(r: &Value, current: &str) -> Result<Option<Release>> {
    if r["draft"] != false || r["prerelease"] != false {
        return Ok(None);
    }
    let tag = r["tag_name"].as_str().ok_or(INVALID)?;
    let v = tag.strip_prefix('v').ok_or(INVALID)?;
    if version(v).ok_or(INVALID)? <= version(current).ok_or(INVALID)? {
        return Ok(None);
    }
    let name = format!("Sova-Update-{v}-x64.zip");
    let url = format!("https://github.com/{REPO}/releases/download/{tag}/{name}");
    let asset = r["assets"]
        .as_array()
        .ok_or(INVALID)?
        .iter()
        .find(|a| a["name"] == name)
        .ok_or("Пакет новой версии ещё не опубликован. Повторите проверку позже.")?;
    let digest = asset["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .ok_or(INVALID)?;
    let size = asset["size"].as_u64().ok_or(INVALID)?;
    if asset["browser_download_url"] != url
        || digest.len() != 64
        || !digest.bytes().all(|b| b.is_ascii_hexdigit())
        || !(1..=LIMIT).contains(&size)
    {
        return Err(INVALID);
    }
    Ok(Some(Release {
        version: v.into(),
        url,
        digest: digest.to_ascii_lowercase(),
        size,
    }))
}
fn fetch(url: &str, limit: u64) -> Result<Vec<u8>> {
    let curl = PathBuf::from(env::var_os("SystemRoot").ok_or(NETWORK)?).join("System32/curl.exe");
    let out = Command::new(curl)
        .creation_flags(0x08000000)
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-redirs",
            "4",
            "--connect-timeout",
            "10",
            "--max-time",
            "90",
            "--max-filesize",
            &limit.to_string(),
            "-A",
            concat!("Sova/", env!("CARGO_PKG_VERSION")),
            url,
        ])
        .output()
        .map_err(|_| NETWORK)?;
    if !out.status.success() || out.stdout.len() as u64 > limit {
        return Err(NETWORK);
    }
    Ok(out.stdout)
}
fn check() -> Result<Option<Release>> {
    let b = fetch(
        &format!("https://api.github.com/repos/{REPO}/releases/latest"),
        1024 * 1024,
    )?;
    parse(&serde_json::from_slice(&b).map_err(|_| INVALID)?, VERSION)
}
fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn stage(release: &Release, data: &[u8], parent: &Path) -> Result<Package> {
    if data.len() as u64 != release.size || hash(data) != release.digest {
        return Err(INVALID);
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| INVALID)?;
    if zip.len() != 1 {
        return Err(INVALID);
    }
    let mut exe = zip.by_name("sova.exe").map_err(|_| INVALID)?;
    let mut bytes = Vec::new();
    (&mut exe)
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() as u64 > LIMIT || !bytes.starts_with(b"MZ") {
        return Err(INVALID);
    }
    let dir = tempfile::Builder::new()
        .prefix(".sova-update-")
        .tempdir_in(parent)
        .map_err(|_| "Нет прав на запись в папку Sova.")?;
    fs::write(dir.path().join("sova.exe"), &bytes)
        .map_err(|_| "Не удалось сохранить обновление.")?;
    Ok(Package {
        dir,
        digest: hash(&bytes),
    })
}
fn installed_at(exe: &Path) -> bool {
    let Some(dir) = exe.parent() else {
        return false;
    };
    exe.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("sova.exe"))
        && dir.join("Uninstall.exe").is_file()
        && dir.join("WebView2Loader.dll").is_file()
}
fn installed() -> Result<PathBuf> {
    let exe = env::current_exe().map_err(|_| INVALID)?;
    if !installed_at(&exe) {
        return Err("Обновление доступно для установленной Sova.");
    }
    Ok(exe)
}
fn download(r: Release) -> Result<Package> {
    let exe = installed()?;
    stage(&r, &fetch(&r.url, r.size)?, exe.parent().ok_or(INVALID)?)
}
fn replace(
    exe: &Path,
    package: &Package,
    launch: impl FnOnce(&Path) -> std::io::Result<()>,
) -> Result<()> {
    let new = package.dir.path().join("sova.exe");
    if hash(&fs::read(&new).map_err(|_| INVALID)?) != package.digest {
        return Err(INVALID);
    }
    let backup = exe.with_file_name("sova.previous.exe");
    if backup.exists() {
        fs::remove_file(&backup).map_err(|_| "Закройте другие окна Sova и повторите попытку.")?;
    }
    fs::rename(exe, &backup)
        .map_err(|_| "Не удалось заменить Sova. Закройте другие окна и повторите попытку.")?;
    if fs::rename(&new, exe).is_err() || launch(exe).is_err() {
        if exe.exists() {
            let _ = fs::rename(exe, &new);
        }
        fs::rename(&backup, exe).map_err(|_| "Восстановите sova.previous.exe из папки Sova.")?;
        return Err("Обновление не запустилось. Возвращена прежняя версия.");
    }
    Ok(())
}

#[derive(Default)]
pub struct Updater {
    busy: bool,
    manual: bool,
    release: Option<Release>,
    package: Option<Package>,
}
impl Updater {
    fn show(&self, ui: &WebView, state: &str, message: &str, popup: bool) {
        let data = json!({"current":VERSION,"version":self.release.as_ref().map(|r|&r.version),"state":state,"message":message,"popup":popup});
        let _ = ui.evaluate_script(&format!("updateStatus({data})"));
    }
    pub fn start(&mut self, ui: &WebView, proxy: &EventLoopProxy<Msg>, manual: bool) {
        if self.busy || self.package.is_some() {
            return;
        }
        self.manual = manual;
        self.busy = true;
        self.release = None;
        self.show(ui, "checking", "Проверяем обновления…", false);
        let tx = proxy.clone();
        std::thread::spawn(move || {
            let _ = tx.send_event(Msg::Update(Event::Checked(check())));
        });
    }
    pub fn finished(&mut self, event: Event, ui: &WebView, auto: bool) {
        self.busy = false;
        match event {
            Event::Checked(Ok(Some(r))) => {
                self.release = Some(r);
                self.show(
                    ui,
                    "offer",
                    "Доступна новая версия Sova.",
                    auto && !self.manual,
                );
            }
            Event::Checked(Ok(None)) => {
                self.show(ui, "idle", "Установлена последняя версия.", false)
            }
            Event::Downloaded(Ok(p)) => {
                self.package = Some(p);
                self.show(ui,"ready","Обновление проверено. При перезапуске это окно и его вкладки закроются. Сохраните работу.",false)
            }
            Event::Checked(Err(e)) | Event::Downloaded(Err(e)) => self.show(ui, "error", e, false),
        }
    }
    pub fn action(
        &mut self,
        cmd: &str,
        ui: &WebView,
        proxy: &EventLoopProxy<Msg>,
        busy: bool,
    ) -> bool {
        if self.busy {
            return false;
        }
        match cmd {
            "checkUpdate" => self.start(ui, proxy, true),
            "fetchUpdate" if self.package.is_none() => {
                if let Some(r) = self.release.clone() {
                    self.busy = true;
                    self.show(ui, "loading", "Скачиваем и проверяем обновление…", false);
                    let tx = proxy.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send_event(Msg::Update(Event::Downloaded(download(r))));
                    });
                }
            }
            "restartUpdate" => {
                if let Some(p) = self.package.as_ref() {
                    if busy {
                        self.show(ui, "ready", "Сначала дождитесь завершения загрузок.", false);
                        return false;
                    }
                    let result = installed().and_then(|exe| {
                        replace(&exe, p, |path| Command::new(path).spawn().map(|_| ()))
                    });
                    match result {
                        Ok(()) => {
                            self.package = None;
                            return true;
                        }
                        Err(e) => {
                            self.package = None;
                            self.show(ui, "error", e, false)
                        }
                    }
                }
            }
            _ => {}
        }
        false
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn fixture() -> (Value, Vec<u8>) {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("sova.exe", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"MZtest version").unwrap();
        let data = zip.finish().unwrap().into_inner();
        let name = "Sova-Update-0.1.10-x64.zip";
        (
            json!({"draft":false,"prerelease":false,"tag_name":"v0.1.10","assets":[{"name":name,"browser_download_url":format!("https://github.com/{REPO}/releases/download/v0.1.10/{name}"),"digest":format!("sha256:{}",hash(&data)),"size":data.len()}]}),
            data,
        )
    }
    #[test]
    fn custom_install_directory() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("Мои программы").join("Sova");
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("sova.exe");
        fs::write(&exe, b"test").unwrap();
        assert!(!installed_at(&exe));
        for file in ["Uninstall.exe", "WebView2Loader.dll"] {
            fs::write(dir.join(file), b"test").unwrap();
        }
        assert!(installed_at(&exe));
        assert!(!installed_at(&dir.join("sova.previous.exe")));
    }
    #[test]
    fn versions_and_origin() {
        let (mut meta, _) = fixture();
        assert!(parse(&meta, "0.1.9").unwrap().is_some());
        assert!(parse(&meta, "0.1.10").unwrap().is_none());
        assert!(parse(&meta, "0.1.10.1").unwrap().is_none());
        assert!(version("0.1.10-rc").is_none());
        meta["prerelease"] = json!(true);
        assert!(parse(&meta, "0.1.9").unwrap().is_none());
        meta["prerelease"] = json!(false);
        meta["assets"][0]["browser_download_url"] = json!("https://example.org/file.zip");
        assert!(parse(&meta, "0.1.9").is_err());
    }
    #[test]
    fn reject_changed_bytes() {
        let (meta, mut data) = fixture();
        let r = parse(&meta, "0.1.9").unwrap().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let package = stage(&r, &data, dir.path()).unwrap();
        data[0] ^= 1;
        assert!(stage(&r, &data, dir.path()).is_err());
        fs::write(package.dir.path().join("sova.exe"), "changed").unwrap();
        let exe = dir.path().join("sova.exe");
        fs::write(&exe, b"original").unwrap();
        assert!(replace(&exe, &package, |_| panic!()).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"original");
    }
    #[test]
    fn rollback_and_replace() {
        let (meta, data) = fixture();
        let r = parse(&meta, "0.1.9").unwrap().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let package = stage(&r, &data, dir.path()).unwrap();
        let exe = dir.path().join("sova.exe");
        fs::write(&exe, b"original").unwrap();
        assert!(replace(&exe, &package, |_| Err(std::io::Error::other(
            "launch failed"
        )))
        .is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"original");
        replace(&exe, &package, |p| {
            assert_eq!(fs::read(p)?, b"MZtest version");
            Ok(())
        })
        .unwrap();
        assert_eq!(
            fs::read(dir.path().join("sova.previous.exe")).unwrap(),
            b"original"
        );
    }
}
