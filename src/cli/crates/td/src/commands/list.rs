use crate::output::{print_json, ForeignRef, ListResponse, PaneOut, SessionOut, WindowOut};
use crate::path::{Kind, Path};
use crate::snapshot::{self, Topology, WindowNode};

/// Build the label-hierarchy view with drift + foreign/unmanaged annotations,
/// optionally scoped to `filter` (only the subtree under that path or its ancestors).
pub fn build(topo: &Topology, filter: Option<&Path>) -> ListResponse {
    // A label node is in scope if it is in the subtree under `filter` OR is an
    // ancestor of `filter` (so a window/pane filter still shows its ancestor session).
    let in_scope = |lbl: &Path| match filter {
        None => true,
        Some(f) => lbl.is_under_or_eq(f) || f.is_under_or_eq(lbl),
    };

    let mut sessions: Vec<SessionOut> = topo.sessions.values()
        .filter_map(|s| {
            let sl = s.label.as_ref()?;
            if !in_scope(sl) { return None; }

            // Owned windows: any window whose label is under this session label and in scope.
            let mut windows: Vec<WindowOut> = topo.windows.values()
                .filter_map(|w| {
                    let wl = w.label.as_ref()?;
                    if wl.kind() != Kind::Window { return None; }
                    if !wl.is_under_or_eq(sl) { return None; }
                    if !in_scope(wl) { return None; }
                    Some(window_out(topo, w, wl, filter))
                })
                .collect();
            windows.sort_by(|a, b| a.path.cmp(&b.path));

            // Physical non-owned occupants of the session.
            // owned: parsed label under this session → already listed above
            // foreign: raw_label present but not owned (covers unparseable and parsed-not-under)
            // unmanaged: raw_label absent
            let mut foreign_windows = vec![];
            let mut unmanaged_windows = vec![];
            for wid in &s.window_ids {
                let Some(w) = topo.windows.get(wid) else { continue };
                match &w.label {
                    Some(wl) if wl.is_under_or_eq(sl) => {} // owned, already listed
                    Some(wl) => foreign_windows.push(ForeignRef { id: w.id.clone(), path: wl.to_string() }),
                    None => {
                        if let Some(raw) = &w.raw_label {
                            foreign_windows.push(ForeignRef { id: w.id.clone(), path: raw.clone() });
                        } else {
                            unmanaged_windows.push(w.id.clone());
                        }
                    }
                }
            }

            Some(SessionOut {
                path: sl.to_string(),
                stable_id: s.id.clone(),
                live_name: s.live_name.clone(),
                unmanaged_windows,
                foreign_windows,
                windows,
            })
        })
        .collect();
    sessions.sort_by(|a, b| a.path.cmp(&b.path));
    ListResponse { sessions }
}

fn window_out(topo: &Topology, w: &WindowNode, wlabel: &Path, filter: Option<&Path>) -> WindowOut {
    let in_scope = |lbl: &Path| match filter {
        None => true,
        Some(f) => lbl.is_under_or_eq(f) || f.is_under_or_eq(lbl),
    };

    // Owned panes: any pane whose label is under this window label and in scope.
    let mut panes: Vec<PaneOut> = topo.panes.values()
        .filter_map(|p| {
            let pl = p.label.as_ref()?;
            if pl.kind() != Kind::Pane { return None; }
            if !pl.is_under_or_eq(wlabel) { return None; }
            if !in_scope(pl) { return None; }
            Some(PaneOut {
                path: pl.to_string(),
                stable_id: p.id.clone(),
                kind: p.kind.clone(),
                drifted: pane_drifted(topo, p),
            })
        })
        .collect();
    panes.sort_by(|a, b| a.path.cmp(&b.path));

    // Physical non-owned occupants of the window.
    // owned: parsed label under this window → already listed above
    // foreign: raw_label present but not owned (covers unparseable and parsed-not-under)
    // unmanaged: raw_label absent
    let mut foreign_panes = vec![];
    let mut unmanaged_panes = vec![];
    for pid in &w.pane_ids {
        let Some(p) = topo.panes.get(pid) else { continue };
        match &p.label {
            Some(pl) if pl.is_under_or_eq(wlabel) => {} // owned, already listed
            Some(pl) => foreign_panes.push(ForeignRef { id: p.id.clone(), path: pl.to_string() }),
            None => {
                if let Some(raw) = &p.raw_label {
                    foreign_panes.push(ForeignRef { id: p.id.clone(), path: raw.clone() });
                } else {
                    unmanaged_panes.push(p.id.clone());
                }
            }
        }
    }

    WindowOut {
        path: wlabel.to_string(),
        stable_id: w.id.clone(),
        drifted: window_drifted(topo, w),
        unmanaged_panes,
        foreign_panes,
        panes,
    }
}

/// A pane is drifted if its physical window's label (window part) != the pane label's window part.
fn pane_drifted(topo: &Topology, p: &crate::snapshot::PaneNode) -> bool {
    match (&p.label, topo.windows.get(&p.window_id).and_then(|w| w.label.clone())) {
        (Some(pl), Some(wl)) => pl.segments()[..2] != wl.segments()[..],
        (Some(_), None) => true,
        _ => false,
    }
}

/// A window is drifted if its physical session's label session-part != the window label's session-part.
fn window_drifted(topo: &Topology, w: &WindowNode) -> bool {
    match (&w.label, topo.sessions.get(&w.session_id).and_then(|s| s.label.clone())) {
        (Some(wl), Some(sl)) => wl.session() != sl.session(),
        (Some(_), None) => true,
        _ => false,
    }
}

pub fn run(path: Option<&str>, _plain: bool) {
    let filter = path.map(|p| Path::parse(p).unwrap_or_else(|e| die_bad(e)));
    let topo = snapshot::capture().unwrap_or_else(|e| crate::output::die("tmux", &e.to_string()));
    print_json(&build(&topo, filter.as_ref()));
}

fn die_bad(e: crate::path::PathError) -> ! { crate::output::die("bad_path", &e.to_string()) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::*;

    fn mk_session(id: &str, name: &str, label: Option<&str>, window_ids: Vec<String>) -> SessionNode {
        let raw_label = label.map(|l| l.to_string());
        let parsed = label.and_then(|l| Path::parse(l).ok());
        SessionNode { id: id.into(), live_name: name.into(), raw_label, label: parsed, window_ids }
    }
    fn mk_window(id: &str, sid: &str, label: Option<&str>, pane_ids: Vec<String>) -> WindowNode {
        let raw_label = label.map(|l| l.to_string());
        let parsed = label.and_then(|l| Path::parse(l).ok());
        WindowNode { id: id.into(), session_id: sid.into(), raw_label, label: parsed, pane_ids }
    }
    fn mk_pane(id: &str, wid: &str, label: Option<&str>) -> PaneNode {
        let raw_label = label.map(|l| l.to_string());
        let parsed = label.and_then(|l| Path::parse(l).ok());
        PaneNode { id: id.into(), window_id: wid.into(), kind: "bash".into(), raw_label, label: parsed }
    }

    fn drifted_fixture() -> Topology {
        let mut t = Topology::default();
        t.sessions.insert("$1".into(), mk_session("$1", "proj", Some("proj"), vec!["@1".into()]));
        t.windows.insert("@1".into(), mk_window("@1", "$1", Some("proj/win"), vec!["%1".into(), "%2".into()]));
        t.panes.insert("%1".into(), mk_pane("%1", "@1", Some("proj/win/main")));
        t.panes.insert("%2".into(), mk_pane("%2", "@1", Some("proj/win/seo")));
        t
    }

    #[test]
    fn lists_owned_tree_without_drift() {
        let r = build(&drifted_fixture(), None);
        assert_eq!(r.sessions.len(), 1);
        let w = &r.sessions[0].windows[0];
        assert_eq!(w.panes.len(), 2);
        assert!(w.panes.iter().all(|p| !p.drifted));
        assert!(!w.drifted);
    }

    #[test]
    fn flags_foreign_pane_and_drift() {
        let mut t = drifted_fixture();
        t.panes.get_mut("%2").unwrap().label = Path::parse("other/foo/bar").ok();
        t.panes.get_mut("%2").unwrap().raw_label = Some("other/foo/bar".into());
        let r = build(&t, None);
        let w = &r.sessions[0].windows[0];
        assert_eq!(w.panes.len(), 1);
        assert_eq!(w.foreign_panes.len(), 1);
        assert_eq!(w.foreign_panes[0].path, "other/foo/bar");
    }

    #[test]
    fn scoped_filter_limits_to_subtree() {
        let mut t = drifted_fixture();
        t.sessions.insert("$2".into(), mk_session("$2", "other", Some("other"), vec![]));
        let r = build(&t, Some(&Path::parse("proj").unwrap()));
        assert_eq!(r.sessions.len(), 1);
        assert_eq!(r.sessions[0].path, "proj");
    }

    // FIX 1 new test: a window-scoped filter shows its ancestor session and only
    // the matching window.
    #[test]
    fn scoped_window_filter_shows_ancestor_session() {
        let mut t = Topology::default();
        t.sessions.insert("$1".into(), mk_session("$1", "proj", Some("proj"), vec!["@1".into(), "@2".into()]));
        t.windows.insert("@1".into(), mk_window("@1", "$1", Some("proj/a"), vec![]));
        t.windows.insert("@2".into(), mk_window("@2", "$1", Some("proj/b"), vec![]));
        let r = build(&t, Some(&Path::parse("proj/a").unwrap()));
        assert_eq!(r.sessions.len(), 1, "ancestor session must appear");
        assert_eq!(r.sessions[0].path, "proj");
        assert_eq!(r.sessions[0].windows.len(), 1, "only proj/a should be listed");
        assert_eq!(r.sessions[0].windows[0].path, "proj/a");
    }

    // FIX 1 new test: a window whose physical session_id points to a different
    // session (drift) must still be listed under its label-session, with drifted:true.
    #[test]
    fn drifted_window_listed_under_label_session_not_dropped() {
        let mut t = Topology::default();
        // Label session "$1" (proj) — no physical windows
        t.sessions.insert("$1".into(), mk_session("$1", "proj", Some("proj"), vec![]));
        // Physical home of the drifted window is "$other"
        t.sessions.insert("$other".into(), mk_session("$other", "other", Some("other"), vec!["@1".into()]));
        // Window labelled proj/win but physically in $other
        t.windows.insert("@1".into(), mk_window("@1", "$other", Some("proj/win"), vec![]));
        let r = build(&t, None);
        // proj session should list proj/win as an owned (drifted) window
        let proj_sess = r.sessions.iter().find(|s| s.path == "proj").expect("proj session missing");
        assert_eq!(proj_sess.windows.len(), 1, "drifted window must appear under label-session");
        assert_eq!(proj_sess.windows[0].path, "proj/win");
        assert!(proj_sess.windows[0].drifted, "must be flagged drifted");
        // other session should NOT list proj/win as owned (it's in foreign_windows)
        let other_sess = r.sessions.iter().find(|s| s.path == "other").expect("other session missing");
        assert_eq!(other_sess.windows.len(), 0, "proj/win must not appear as owned under other");
        assert_eq!(other_sess.foreign_windows.len(), 1, "proj/win should appear as foreign");
    }

    /// Fix 1: a pane with an unparseable raw mark must appear as foreign in window_out,
    /// not unmanaged.
    #[test]
    fn unparseable_pane_mark_surfaces_as_foreign_in_list() {
        let mut t = drifted_fixture();
        // Replace %2 with one that has a raw but unparseable mark
        t.panes.insert("%2".into(), PaneNode {
            id: "%2".into(), window_id: "@1".into(), kind: "bash".into(),
            raw_label: Some("my.server".into()),
            label: None,
        });
        let r = build(&t, None);
        let w = &r.sessions[0].windows[0];
        assert_eq!(w.panes.len(), 1, "only owned pane should be listed");
        assert_eq!(w.foreign_panes.len(), 1, "unparseable-marked pane must be foreign");
        assert_eq!(w.foreign_panes[0].path, "my.server");
        assert!(w.unmanaged_panes.is_empty(), "must not be unmanaged");
    }
}
