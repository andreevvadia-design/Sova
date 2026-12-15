use serde_json::{json, Value};
use std::{fs, path::Path};

pub fn defaults() -> Value {
    json!({"color":0,"motion":true,"owl3d":true,"tiles":true,"statusLine":true,"newSearch":false,"bookmarkBar":false,"keepHistory":true,"suggestions":true,"autoUpdate":true,"eco":true,"block":true,"searchStyle":true})
}
pub fn merge(mut current: Value, patch: &str) -> Value {
    if patch == "reset" {
        return defaults();
    }
    if let Ok(Value::Object(map)) = serde_json::from_str(patch) {
        for (key, v) in map {
            if (current[&key].is_boolean() && v.is_boolean())
                || (key == "color" && v.as_u64().is_some_and(|n| n < 5))
            {
                current[key] = v;
            }
        }
    }
    current
}
pub fn load(path: &Path) -> Value {
    merge(defaults(), &fs::read_to_string(path).unwrap_or_default())
}
pub fn save(path: &Path, settings: &Value) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, settings.to_string())?;
    fs::rename(tmp, path)
}
#[test]
fn round_trip() {
    let file = std::env::temp_dir().join(format!("sova-pref-test-{}.json", std::process::id()));
    let prefs = merge(
        defaults(),
        r#"{"eco":false,"color":3,"block":"bad","test":true}"#,
    );
    assert_eq!(prefs["block"], true);
    assert!(prefs.get("test").is_none());
    save(&file, &prefs).unwrap();
    assert_eq!(load(&file), prefs);
    save(&file, &merge(prefs, "reset")).unwrap();
    assert_eq!(load(&file), defaults());
    std::fs::remove_file(file).unwrap();
}
