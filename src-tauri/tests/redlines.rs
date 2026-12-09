use serde_json::Value;

#[test]
fn packaged_settings_keep_the_offline_and_startup_guards() {
    let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    assert_eq!(
        config["app"]["security"]["csp"],
        "default-src 'self'; connect-src 'none'; img-src 'self' data:; style-src 'self' 'unsafe-inline'"
    );
    assert!(config["build"]["frontendDist"]
        .as_str()
        .unwrap()
        .starts_with("../"));
    assert_eq!(
        config["bundle"]["windows"]["webviewInstallMode"]["type"],
        "offlineInstaller"
    );
    let windows = config["app"]["windows"].as_array().unwrap();
    let bar = windows
        .iter()
        .find(|window| window["label"] == "bar")
        .unwrap();
    for property in ["focus", "focusable", "visible"] {
        assert_eq!(bar[property], false, "{property}");
    }
    for property in ["skipTaskbar", "alwaysOnTop", "transparent"] {
        assert_eq!(bar[property], true, "{property}");
    }
    assert!(windows.iter().all(|window| window["visible"] == false));
    assert!(windows.iter().all(|window| window["create"] == false));
    let capabilities: Value =
        serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
    assert_eq!(
        capabilities["permissions"],
        serde_json::json!(["core:event:allow-listen", "core:event:allow-unlisten"])
    );
}
