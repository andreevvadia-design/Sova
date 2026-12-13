use base64::{engine::general_purpose::STANDARD, Engine};
use rsa::{
    pkcs8::DecodePublicKey,
    sha2::{Digest, Sha256},
    signature::Verifier,
};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Cursor, Read},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;
use url::Url;

pub const HOME: &str = "https://chromewebstore.google.com/category/extensions?hl=ru";
type Result<T> = std::result::Result<T, String>;
const INVALID: &str = "Не удалось подтвердить подпись CRX3 или ID расширения.";
fn valid(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|x| (b'a'..=b'p').contains(&x))
}
pub fn id(s: &str) -> Option<String> {
    let s = s.trim();
    if valid(s) {
        return Some(s.into());
    }
    let url = Url::parse(s).ok()?;
    if url.scheme() != "https"
        || url.host_str() != Some("chromewebstore.google.com")
        || !url.path().starts_with("/detail/")
    {
        return None;
    }
    let key = url.path().trim_end_matches('/').rsplit('/').next()?;
    valid(key).then(|| key.to_owned())
}
// CRX3 headers contain length-delimited protobuf fields.
fn varint(buf: &mut &[u8]) -> Option<usize> {
    let mut n = 0;
    for shift in (0..35).step_by(7) {
        let (&b, rest) = buf.split_first()?;
        *buf = rest;
        n |= ((b & 127) as usize) << shift;
        if b < 128 {
            return Some(n);
        }
    }
    None
}
fn fields(mut buf: &[u8]) -> Option<Vec<(usize, &[u8])>> {
    let mut out = Vec::new();
    while !buf.is_empty() {
        let key = varint(&mut buf)?;
        if key & 7 != 2 || out.len() >= 128 {
            return None;
        }
        let len = varint(&mut buf)?;
        out.push((key >> 3, buf.get(..len)?));
        buf = &buf[len..];
    }
    Some(out)
}
fn field<'a>(items: &[(usize, &'a [u8])], n: usize) -> Option<&'a [u8]> {
    items.iter().find(|f| f.0 == n).map(|f| f.1)
}
fn verify<'a>(data: &'a [u8], id: &str) -> Option<(&'a [u8], String)> {
    if !data.starts_with(b"Cr24\x03\0\0\0") {
        return None;
    }
    let offset = 12 + u32::from_le_bytes(data.get(8..12)?.try_into().ok()?) as usize;
    if offset > 1024 * 1024 {
        return None;
    }
    let header = fields(data.get(12..offset)?)?;
    let signed = field(&header, 10000)?;
    let raw = field(&fields(signed)?, 1)?;
    let name: String = raw
        .iter()
        .flat_map(|b| [char::from(b'a' + (b >> 4)), char::from(b'a' + (b & 15))])
        .collect();
    if name != id || raw.len() != 16 {
        return None;
    }
    let archive = &data[offset..];
    if !archive.starts_with(b"PK\x03\x04") {
        return None;
    }
    let msg = [
        b"CRX3 SignedData\0".as_slice(),
        &(signed.len() as u32).to_le_bytes(),
        signed,
        archive,
    ]
    .concat();
    for (algo, bytes) in header {
        if !matches!(algo, 2 | 3) {
            continue;
        }
        let proof = fields(bytes)?;
        let key = field(&proof, 1)?;
        let sig = field(&proof, 2)?;
        if &Sha256::digest(key)[..16] != raw {
            continue;
        }
        let ok = if algo == 2 {
            let public = rsa::RsaPublicKey::from_public_key_der(key).ok()?;
            rsa::pkcs1v15::VerifyingKey::<Sha256>::new(public)
                .verify(&msg, &rsa::pkcs1v15::Signature::try_from(sig).ok()?)
                .is_ok()
        } else {
            p256::ecdsa::VerifyingKey::from_public_key_der(key)
                .ok()?
                .verify(&msg, &p256::ecdsa::Signature::from_der(sig).ok()?)
                .is_ok()
        };
        if ok {
            return Some((archive, STANDARD.encode(key)));
        }
    }
    None
}
pub struct Package {
    pub info: Value,
    pub id: String,
    stage: TempDir,
}
impl Package {
    pub fn install(self, dir: &Path) -> Result<()> {
        let dest = dir.join(&self.id);
        if dest.exists() {
            return Err("Расширение уже установлено.".into());
        }
        fs::rename(self.stage.path(), dest).map_err(|_| "Не удалось сохранить расширение.".into())
    }
}
fn unpack(data: &[u8], id: &str, root: &Path) -> Result<Package> {
    let (bytes, key) = verify(data, id).ok_or(INVALID)?;
    let bad = "Повреждённый или слишком большой архив.";
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| bad)?;
    if zip.len() > 12000 {
        return Err(bad.into());
    }
    let stage = tempfile::Builder::new()
        .prefix("review-")
        .tempdir_in(root)
        .map_err(|_| "Нет места для распаковки")?;
    let mut left = 180 * 1024 * 1024u64;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|_| bad)?;
        if file.is_symlink() || file.size() > left {
            return Err(bad.into());
        }
        let rel = file.enclosed_name().ok_or(bad)?;
        if rel.starts_with("_metadata") {
            continue;
        }
        if rel
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
            || file.name().contains(':')
        {
            return Err(bad.into());
        }
        let path = stage.path().join(rel);
        if file.is_dir() {
            continue;
        }
        fs::create_dir_all(path.parent().ok_or(bad)?).map_err(|_| bad)?;
        let mut out = fs::File::create_new(path).map_err(|_| bad)?;
        let size = file.size();
        if std::io::copy(&mut file.by_ref().take(size + 1), &mut out).map_err(|_| bad)? != size {
            return Err(bad.into());
        }
        left -= size;
    }
    let path = stage.path().join("manifest.json");
    let mut m: Value =
        serde_json::from_slice(&fs::read(&path).map_err(|_| bad)?).map_err(|_| bad)?;
    if m["manifest_version"] != 3 || m.get("theme").is_some() || m.get("app").is_some() {
        return Err("Поддерживаются расширения Manifest V3. Темы и приложения недоступны.".into());
    }
    m["key"] = json!(key);
    fs::write(path, m.to_string()).map_err(|_| bad)?;
    let info = summary(stage.path(), id).ok_or(bad)?;
    Ok(Package {
        info,
        id: id.into(),
        stage,
    })
}
pub fn download(root: PathBuf, id: String) -> Result<Package> {
    if !valid(&id) {
        return Err("Проверьте ID.".into());
    }
    let url=format!("https://clients2.google.com/service/update2/crx?response=redirect&prodversion=158.0.4370.61&acceptformat=crx3&x=id%3D{id}%26installsource%3Dondemand%26uc");
    let curl = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows недоступна")?)
        .join("System32/curl.exe");
    let out = Command::new(curl)
        .creation_flags(0x08000000)
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--max-time",
            "60",
            "--max-filesize",
            "52428800",
            &url,
        ])
        .output()
        .map_err(|_| "Не удалось запустить curl.exe")?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err(
            "Google не вернул пакет. Проверьте подключение и доступность расширения (до 50 МБ)."
                .into(),
        );
    }
    unpack(&out.stdout, &id, &root)
}
#[test]
fn links() {
    let k = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
    assert_eq!(
        id(&format!(
            "https://chromewebstore.google.com/detail/dark-reader/{k}?hl=ru"
        ))
        .as_deref(),
        Some(k)
    );
    assert!(id(&format!("https://example.org/detail/{k}")).is_none());
    assert!(verify(b"Cr24", k).is_none());
}
#[test]
#[ignore]
fn sample() {
    let k = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
    let temp = tempfile::tempdir().unwrap();
    let mut data = fs::read(".tools/check.crx").unwrap();
    let p = unpack(&data, k, temp.path()).unwrap();
    println!("{}", p.info);
    assert!(verify(&data, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").is_none());
    *data.last_mut().unwrap() ^= 1;
    assert!(verify(&data, k).is_none());
    p.install(temp.path()).unwrap();
    assert!(temp.path().join(k).join("manifest.json").is_file());
}

pub fn summary(folder: &Path, id: &str) -> Option<Value> {
    let m: Value = serde_json::from_slice(&fs::read(folder.join("manifest.json")).ok()?).ok()?;
    let mut name = m["name"].as_str()?.to_owned();
    if let Some(code) = name
        .strip_prefix("__MSG_")
        .and_then(|s| s.strip_suffix("__"))
    {
        for lang in ["ru", m["default_locale"].as_str().unwrap_or("en"), "en"] {
            if !lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                continue;
            }
            let p = folder.join("_locales").join(lang).join("messages.json");
            if let Ok(dict) = serde_json::from_slice::<Value>(&fs::read(p).unwrap_or_default()) {
                if let Some(value) = dict[code]["message"].as_str() {
                    name = value.to_string();
                    break;
                }
            }
        }
    }
    let mut permissions = std::collections::BTreeSet::new();
    for v in [&m["permissions"], &m["host_permissions"]]
        .into_iter()
        .chain(
            m["content_scripts"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| &s["matches"]),
        )
    {
        for item in v.as_array().into_iter().flatten() {
            if let Some(t) = item.as_str() {
                permissions.insert(t);
            }
        }
    }
    let info = json!({"name":name,"id":id,"version":m["version"],"permissions":permissions,"optional":[&m["optional_permissions"],&m["optional_host_permissions"]]});
    Some(info)
}
