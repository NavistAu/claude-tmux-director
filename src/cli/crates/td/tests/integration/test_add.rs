use crate::harness::Server;

/// Full session → window → pane hierarchy creation, then verify via `td list`.
#[test]
fn add_session_window_pane_then_list() {
    let s = Server::new();

    // Add session
    let r = s.td(&["add", "session", "proj"]);
    r.assert_success();
    let j = r.json();
    assert_eq!(j["path"], "proj", "add session path");

    // Add window
    let r = s.td(&["add", "window", "proj/marketing"]);
    r.assert_success();
    let j = r.json();
    assert_eq!(j["path"], "proj/marketing", "add window path");

    // Add pane (explicit name)
    let r = s.td(&["add", "pane", "proj/marketing/seo"]);
    r.assert_success();
    let j = r.json();
    assert_eq!(j["path"], "proj/marketing/seo", "add pane path");

    // List and verify hierarchy
    let r = s.td(&["list", "proj"]);
    r.assert_success();
    let j = r.json();

    let sessions = j["sessions"].as_array().expect("sessions array");
    let proj = sessions
        .iter()
        .find(|s| s["path"] == "proj")
        .expect("proj session in list");
    let windows = proj["windows"].as_array().expect("windows array");
    let marketing = windows
        .iter()
        .find(|w| w["path"] == "proj/marketing")
        .expect("marketing window in list");
    let panes = marketing["panes"].as_array().expect("panes array");
    assert!(
        panes.iter().any(|p| p["path"] == "proj/marketing/seo"),
        "seo pane missing in list output; panes={panes:?}"
    );
}

/// Adding the same session path twice must fail with `path_exists`.
#[test]
fn add_existing_path_fails() {
    let s = Server::new();

    let r = s.td(&["add", "session", "dup"]);
    r.assert_success();

    let r = s.td(&["add", "session", "dup"]);
    r.assert_failure();
    let j = r.json_err();
    assert_eq!(
        j["error"], "path_exists",
        "expected path_exists error, got {j:?}"
    );
}

/// `td add pane <session/window>` without a pane name should auto-index: first → 1, second → 2.
#[test]
fn add_pane_autoindex() {
    let s = Server::new();

    // Create the parent session + window
    s.td(&["add", "session", "proj"]).assert_success();
    s.td(&["add", "window", "proj/marketing"]).assert_success();

    // Auto-index pane 1
    let r = s.td(&["add", "pane", "proj/marketing"]);
    r.assert_success();
    let j = r.json();
    assert_eq!(
        j["path"], "proj/marketing/1",
        "first auto-indexed pane path"
    );

    // Auto-index pane 2
    let r = s.td(&["add", "pane", "proj/marketing"]);
    r.assert_success();
    let j = r.json();
    assert_eq!(
        j["path"], "proj/marketing/2",
        "second auto-indexed pane path"
    );
}
