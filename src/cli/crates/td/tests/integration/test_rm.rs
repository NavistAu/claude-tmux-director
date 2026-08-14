use crate::harness::Server;

/// Removing a session must cull the entire subtree (windows + panes).
/// After removal, `td list` must not mention the removed session path.
#[test]
fn rm_session_culls_subtree() {
    let s = Server::new();

    s.td(&["add", "session", "proj"]).assert_success();
    s.td(&["add", "window", "proj/marketing"]).assert_success();
    s.td(&["add", "pane", "proj/marketing/seo"])
        .assert_success();

    let r = s.td(&["rm", "session", "proj"]);
    r.assert_success();
    let j = r.json();
    assert_eq!(j["status"], "removed", "rm response status");

    // proj must no longer appear in the flat list
    let r = s.td(&["list"]);
    r.assert_success();
    let j = r.json();
    let sessions = j["sessions"].as_array().expect("sessions array");
    assert!(
        !sessions.iter().any(|s| s["path"] == "proj"),
        "proj session still present after rm: {sessions:?}"
    );
}

/// Removing the last pane in a window must fail with `last_pane`.
#[test]
fn rm_pane_last_in_window_refuses() {
    let s = Server::new();

    s.td(&["add", "session", "proj"]).assert_success();
    s.td(&["add", "window", "proj/win"]).assert_success();

    // The window already has an auto-created pane `proj/win/main` (from td add window).
    // Attempting to remove it should be refused because it's the only pane.
    let r = s.td(&["rm", "pane", "proj/win/main"]);
    r.assert_failure();
    let j = r.json_err();
    assert_eq!(
        j["error"], "last_pane",
        "expected last_pane error, got {j:?}"
    );
}

/// Removing a path that doesn't exist must fail with `path_not_found`.
#[test]
fn rm_nonexistent_path_not_found() {
    let s = Server::new();

    let r = s.td(&["rm", "session", "ghost"]);
    r.assert_failure();
    let j = r.json_err();
    assert_eq!(
        j["error"], "path_not_found",
        "expected path_not_found error, got {j:?}"
    );
}
