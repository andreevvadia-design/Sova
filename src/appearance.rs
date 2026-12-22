use serde_json::{json, Value};
use url::Url;

pub(crate) const SEARCH_ORIGINS: [&str; 4] = [
    "https://www.google.com",
    "https://google.com",
    "https://www.google.ru",
    "https://google.ru",
];
pub(crate) const SEARCH_PATHS: [&str; 5] = ["/", "/search", "/ai", "/ai/", "/webhp"];

fn google(raw: &str) -> Option<Url> {
    Url::parse(raw).ok().filter(|url| {
        url.scheme() == "https"
            && SEARCH_ORIGINS.contains(&url.origin().ascii_serialization().as_str())
    })
}

fn script(settings: &Value) -> String {
    let color = settings["color"].as_u64().unwrap_or(0).min(4);
    include_str!("appearance.js")
        .replace("SEARCH_ORIGINS", &json!(SEARCH_ORIGINS).to_string())
        .replace("SEARCH_PATHS", &json!(SEARCH_PATHS).to_string())
        .replace(
            "THEME_ENABLED",
            &(settings["searchStyle"] == true).to_string(),
        )
        .replace("/*DESIGN*/", include_str!("appearance.css"))
        .replace("COLOR_INDEX", &color.to_string())
        .replace("MOTION_ENABLED", &(settings["motion"] == true).to_string())
        .replace("ICON_DATA", include_str!("icon.txt").trim())
}

pub fn apply(view: &wry::WebView, url: &str, settings: &Value) {
    // Re-evaluate the live location after same-document navigation so that
    // leaving Search also removes any previously applied stylesheet.
    if google(url).is_some() {
        let _ = view.evaluate_script(&script(settings));
    }
}

pub fn title<'a>(name: &'a str, url: &str, settings: &Value) -> &'a str {
    if settings["searchStyle"] != true
        || !google(url).is_some_and(|url| SEARCH_PATHS.contains(&url.path()))
    {
        return name;
    }
    for suffix in [
        " - Поиск в Google",
        " – Поиск в Google",
        " — Поиск в Google",
        " – Google Search",
        " — Google Search",
        " - Google",
        " – Google",
        " — Google",
        " - Google Картинки",
        " - Google Images",
        " - Google Search",
        " – Google Поиск",
        " - Google Поиск",
        " — Google Поиск",
    ] {
        if let Some(short) = name.strip_suffix(suffix) {
            return short;
        }
    }
    if matches!(
        name,
        "Режим ИИ от Google" | "Google AI Mode" | "Google Режим ИИ"
    ) {
        return "Режим ИИ";
    }
    if matches!(
        name,
        "Google" | "Google Search" | "Google Поиск" | "Поиск в Google"
    ) || name == url
    {
        "Поиск Sova"
    } else {
        name
    }
}

#[test]
fn only_search_host() {
    let prefs = crate::settings::defaults();
    let name = "Rust - Поиск в Google";
    let search = "https://www.google.com/search?q=Rust";
    assert_eq!(title(name, search, &prefs), "Rust");
    assert_eq!(
        title(
            "Rust - Google Search",
            "https://google.ru/search?udm=50&q=Rust",
            &prefs
        ),
        "Rust"
    );
    for url in [
        "https://www.google.com.example.org/search",
        "https://accounts.google.com/",
        "https://www.google.com/maps",
        "https://www.google.com:8080/search",
        "http://www.google.com/search",
    ] {
        assert_eq!(title(name, url, &prefs), name);
    }
    assert_eq!(
        title(
            name,
            search,
            &crate::settings::merge(prefs, r#"{"searchStyle":false}"#)
        ),
        name
    );
}

#[cfg(test)]
pub fn smoke(view: &wry::WebView) {
    use std::sync::mpsc::channel;
    use wry::WebViewExtWindows;

    let navigate = |url: Option<&str>| {
        let (tx, rx) = channel();
        let mut token = 0;
        unsafe {
            view.webview()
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
        if let Some(url) = url {
            view.load_url(url).unwrap();
        } else {
            view.load_html(r#"<!doctype html><body class="srp">
                <a id="home" href="/webhp" aria-label="Главная страница Google"><svg width="26" height="26"></svg></a>
                <div id="searchform"><a id="logo" title="Поиск в Google"><img alt="Google"></a></div>
                <div id="rso"><div class="MjjYud"><div class="yuRUbf"><a title="Google" href="https://example.org/"><h3>Example</h3></a></div></div></div>
                <a id="ai" href="/search?udm=50">AI Mode</a>
                <script>window.clicks=0;document.querySelector('#ai').onclick=e=>{e.preventDefault();window.clicks++}</script>"#).unwrap();
        }
        webview2_com::wait_with_pump(rx).unwrap();
        unsafe {
            view.webview().remove_NavigationCompleted(token).unwrap();
        }
    };
    let eval = |code: &str| {
        let (tx, rx) = channel();
        view.evaluate_script_with_callback(code, move |s| {
            let _ = tx.send(s);
        })
        .unwrap();
        let result = webview2_com::wait_with_pump(rx).unwrap();
        serde_json::from_str::<Value>(&result).unwrap_or(Value::Null)
    };
    navigate(None);
    let design = |enabled, path: &str| {
        let js = script(&json!({"searchStyle":enabled,"color":1,"motion":false}));
        let page = json!({"origin":SEARCH_ORIGINS[0],"pathname":path});
        eval(&js.replace("})(location)", &format!("}})({page})")));
    };
    design(true, "/search");
    design(true, "/search");
    assert_eq!(
        eval(
            r#"(()=>{
        const ai=document.getElementById('ai');ai.click();
        return [document.adoptedStyleSheets.length,getComputedStyle(document.querySelector('.MjjYud')).borderRadius,
          getComputedStyle(document.querySelector('h3')).color,!!ai.offsetWidth,ai.href.includes('udm=50'),window.clicks,
          getComputedStyle(document.querySelector('#logo')).backgroundImage.includes('data:image/png')];
    })()"#
        ),
        json!([1, "18px", "rgb(128, 215, 255)", true, true, 1, true])
    );
    assert_eq!(eval("document.getElementById('logo').title"), "Поиск Sova");
    assert_eq!(
        eval(
            r#"[document.querySelector('#home').getAttribute('aria-label'),getComputedStyle(document.querySelector('#home')).backgroundImage.includes('data:image/png'),document.querySelector('#rso a').title]"#
        ),
        json!(["Sova", true, "Google"])
    );
    design(true, "/maps");
    assert_eq!(
        eval("document.getElementById('logo').title"),
        "Поиск в Google"
    );
    assert_eq!(eval("document.adoptedStyleSheets.length"), 0);
    design(true, "/ai");
    assert_eq!(eval("document.adoptedStyleSheets.length"), 1);
    design(false, "/ai");
    assert_eq!(eval("document.adoptedStyleSheets.length"), 0);

    if std::env::var_os("SOVA_SEARCH_SMOKE").is_some() {
        let url = crate::address("rust programming language", false);
        navigate(Some(&url));
        for _ in 0..45 {
            if eval(
                "document.readyState==='complete'&&!!document.querySelector('#rso h3, #search h3')",
            ) == true
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let links = "Array.from(document.links).filter(a=>a.href.includes('udm=50')).length";
        let before = eval(links);
        apply(view, &url, &crate::settings::defaults());
        let stats = eval(
            r#"(()=>{
          const style = el=>el?getComputedStyle(el):{};
          return {
            hostname: location.hostname, search: location.pathname==='/search',
            results: document.querySelectorAll('#rso h3').length,
            cards: Array.from(document.querySelectorAll('#rso .MjjYud,#rso > .g')).filter(e=>style(e).borderRadius==='18px').length,
            owl: Array.from(document.links).some(a=>a.offsetWidth&&style(a).backgroundImage?.includes('data:image/png') && (a.pathname==='/webhp'||a.id==='logo'||a.classList.contains('logo'))),
            ai: Array.from(document.links).filter(a=>a.href.includes('udm=50')).length,
            theme: style(document.body).backgroundColor==='rgb(21, 22, 26)'
          }
        })()"#,
        );
        println!("Google search probe {stats}");
        assert_eq!(stats["search"], true, "Google redirected away from results");
        assert_eq!(stats["theme"], true);
        assert!(
            stats["cards"].as_u64().unwrap_or_default() > 0,
            "No result cards in live search"
        );
        assert_eq!(stats["owl"], true, "Owl logo missing");
        assert_eq!(stats["ai"], before);
    }
}
