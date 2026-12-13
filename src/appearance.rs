use serde_json::Value;
use url::Url;

fn supported(raw: &str) -> bool {
    Url::parse(raw).is_ok_and(|u| {
        u.scheme() == "https"
            && matches!(
                u.host_str(),
                Some("duckduckgo.com" | "www.duckduckgo.com" | "html.duckduckgo.com")
            )
    })
}
pub fn apply(view: &wry::WebView, url: &str, settings: &Value) {
    if !supported(url) {
        return;
    }
    let color = settings["color"].as_u64().unwrap_or(0).min(4);
    let js = include_str!("appearance.js")
        .replace(
            "THEME_ENABLED",
            if settings["searchStyle"] == true {
                "true"
            } else {
                "false"
            },
        )
        .replace("/*DESIGN*/", include_str!("appearance.css"))
        .replace("COLOR_INDEX", &color.to_string())
        .replace(
            "MOTION_ENABLED",
            if settings["motion"] == true {
                "true"
            } else {
                "false"
            },
        )
        .replace("ICON_DATA", include_str!("icon.txt"));
    let _ = view.evaluate_script(&js);
}
pub fn title<'a>(name: &'a str, url: &str, settings: &Value) -> &'a str {
    if settings["searchStyle"] != true || !supported(url) {
        return name;
    }
    for suffix in [
        " at DuckDuckGo",
        " на DuckDuckGo",
        " - DuckDuckGo",
        " | DuckDuckGo",
        " — DuckDuckGo",
        " в DuckDuckGo",
    ] {
        if let Some(short) = name.strip_suffix(suffix) {
            return short;
        }
    }
    if name == "DuckDuckGo" {
        "Sova"
    } else {
        name
    }
}
#[test]
fn only_search_host() {
    let p = crate::settings::defaults();
    let name = "Rust at DuckDuckGo";
    assert_eq!(title(name, "https://duckduckgo.com/?q=Rust", &p), "Rust");
    assert_eq!(title(name, "https://duckduckgo.com.example.org/", &p), name);
    assert_eq!(
        title(
            name,
            "https://duckduckgo.com/",
            &crate::settings::merge(p, r#"{"searchStyle":false}"#)
        ),
        name
    );
}
