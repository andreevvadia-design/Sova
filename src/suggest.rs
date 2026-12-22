use super::*;
use std::os::windows::process::CommandExt;

pub fn remote_ok(text: &str) -> bool {
    !text.trim().is_empty()
        && text.len() <= 256
        && !text.contains(['@', '/', '\\', ':', '?', '=', '#'])
        && address_candidate(text).is_empty()
}
fn fetch(text: &str) -> Option<Vec<String>> {
    let curl = std::path::PathBuf::from(env::var_os("SystemRoot")?).join("System32/curl.exe");
    let mut child = Command::new(curl)
        .creation_flags(0x08000000)
        .args([
            "-q",
            "-fsS",
            "--max-time",
            "6",
            "--max-filesize",
            "32768",
            "-G",
            "--data-urlencode",
            "q@-",
            "https://suggestqueries.google.com/complete/search?client=firefox&hl=ru&ie=utf-8&oe=utf-8",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    use std::io::Write;
    child.stdin.take()?.write_all(text.as_bytes()).ok()?;
    let output = child.wait_with_output().ok()?;
    let data: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    Some(
        data[1]
            .as_array()?
            .iter()
            .filter_map(|s| s.as_str())
            .filter(|s| s.len() < 512)
            .take(10)
            .map(String::from)
            .collect(),
    )
}
pub fn request(
    id: usize,
    ticket: u64,
    text: String,
    root: std::path::PathBuf,
    proxy: crate::Router,
) {
    std::thread::spawn(move || {
        let mut list = Vec::new();
        let needle = text.to_lowercase();
        for path in ["bookmarks.json", "history.json"] {
            let Some(rows) = fs::read(root.join(path))
                .ok()
                .and_then(|b| serde_json::from_slice::<Vec<serde_json::Value>>(&b).ok())
            else {
                continue;
            };
            for row in rows {
                let Some(url) = row["url"].as_str().and_then(|s| Url::parse(s).ok()) else {
                    continue;
                };
                let Some(host) = url.host_str() else { continue };
                let host = host.trim_start_matches("www.");
                if matches!(host, "google.com" | "google.ru" | "duckduckgo.com") {
                    continue;
                }
                let value = url.origin().ascii_serialization();
                if (host.starts_with(&needle) || value.starts_with(&needle))
                    && !list.contains(&value)
                {
                    list.push(value);
                }
                if list.len() >= 3 {
                    break;
                }
            }
            if list.len() >= 3 {
                break;
            }
        }
        if remote_ok(&text) {
            if !list.is_empty() {
                let _ = proxy.send_event(Msg::Suggestions(id, ticket, list.clone()));
            }
            if let Some(mut rows) = fetch(&text) {
                rows.append(&mut list);
                list = rows
            }
        }
        list.truncate(10);
        let _ = proxy.send_event(Msg::Suggestions(id, ticket, list));
    });
}
#[test]
fn checks() {
    for s in [
        "https://example.org",
        "user@example.org",
        "sova://history",
        "C:\\file",
        "example.com",
        "",
    ] {
        assert!(!remote_ok(s));
    }
    assert!(remote_ok("ю"));
    if env::var_os("SOVA_AC_TEST").is_some() {
        for word in ["ю", "погод", "rust", "как приготовить"] {
            let rows = fetch(word).or_else(|| fetch(word)).expect(word);
            println!("{} results", rows.len());
            assert!(!rows.is_empty());
        }
    }
}
