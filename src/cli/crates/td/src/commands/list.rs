use crate::output::{ForeignRef, ListResponse, PaneOut, SessionOut, WindowOut, print_json};
use crate::path::{Kind, Path};
use crate::snapshot::{self, Topology, WindowNode};
use std::collections::BTreeSet;

/// Build the label-hierarchy view, optionally scoped to `filter`.
///
/// The tree is **reconstructed purely from labels**, not from physical tmux
/// containment: every labelled object contributes its ancestor session/window
/// roots, so a labelled object survives in the output even if its label-root
/// session was destroyed or it drifted into an unlabelled physical host (an
/// "orphan"). Live objects supply `stable_id`/`live_name` and the physical
/// non-owned occupant lists (`unmanaged_*`/`foreign_*`); a synthesized root that
/// has no live object gets an empty `stable_id` and `live_name = "(orphan)"`.
///
/// Scope: a label node is in scope if it is in the subtree under `filter` OR is
/// an ancestor of `filter` (so a window/pane filter still shows its ancestor
/// session as a container).
pub fn build(topo: &Topology, filter: Option<&Path>) -> ListResponse {
    let in_scope = |lbl: &Path| match filter {
        None => true,
        Some(f) => lbl.is_under_or_eq(f) || f.is_under_or_eq(lbl),
    };

    // Collect every session-root and window-root implied by ANY labelled object.
    let mut session_roots: BTreeSet<String> = BTreeSet::new();
    let mut window_roots: BTreeSet<String> = BTreeSet::new(); // "session/window"
    let mut note = |lbl: &Path| {
        session_roots.insert(lbl.session().to_string());
        if lbl.segments().len() >= 2 {
            window_roots.insert(lbl.segments()[..2].join("/"));
        }
    };
    for s in topo.sessions.values() {
        if let Some(l) = &s.label {
            note(l);
        }
    }
    for w in topo.windows.values() {
        if let Some(l) = &w.label {
            note(l);
        }
    }
    for p in topo.panes.values() {
        if let Some(l) = &p.label {
            note(l);
        }
    }

    let mut sessions: Vec<SessionOut> = Vec::new();
    for sroot in &session_roots {
        let Ok(sp) = Path::parse(sroot) else { continue };
        if !in_scope(&sp) {
            continue;
        }

        // Owned windows: every window-root under this session, in scope. Built from
        // labels so drifted/orphan windows still appear.
        let mut windows: Vec<WindowOut> = window_roots
            .iter()
            .filter_map(|wr| Path::parse(wr).ok())
            .filter(|wp| wp.is_under_or_eq(&sp) && in_scope(wp))
            .map(|wp| window_out(topo, &wp, filter))
            .collect();
        windows.sort_by(|a, b| a.path.cmp(&b.path));

        // Physical non-owned occupants come from the LIVE session (if one carries
        // this label); an orphan root has no live session, so none.
        let live = topo
            .sessions
            .values()
            .find(|s| s.label.as_ref() == Some(&sp));
        let (stable_id, live_name, unmanaged_windows, foreign_windows) = match live {
            Some(s) => {
                let mut foreign = vec![];
                let mut unmanaged = vec![];
                for wid in &s.window_ids {
                    let Some(w) = topo.windows.get(wid) else {
                        continue;
                    };
                    match &w.label {
                        Some(wl) if wl.is_under_or_eq(&sp) => {} // owned, listed above
                        Some(wl) => foreign.push(ForeignRef {
                            id: w.id.clone(),
                            path: wl.to_string(),
                        }),
                        None => match &w.raw_label {
                            Some(raw) => foreign.push(ForeignRef {
                                id: w.id.clone(),
                                path: raw.clone(),
                            }),
                            None => unmanaged.push(w.id.clone()),
                        },
                    }
                }
                (s.id.clone(), s.live_name.clone(), unmanaged, foreign)
            }
            None => (String::new(), "(orphan)".to_string(), vec![], vec![]),
        };

        sessions.push(SessionOut {
            path: sp.to_string(),
            stable_id,
            live_name,
            unmanaged_windows,
            foreign_windows,
            windows,
        });
    }
    // `session_roots` is a BTreeSet, so iteration (and thus `sessions`) is already
    // sorted by path.
    ListResponse { sessions }
}

/// Build a `WindowOut` for the window-root label `wlabel`. Owned panes are
/// gathered by label (wherever they physically live). Physical non-owned
/// occupants come from the LIVE window carrying this label, if any.
///
/// Note (spec): the physical occupant lists cover only THIS window's live pane
/// set. If an owned pane has drifted into a *different* physical host window,
/// that host's own occupants are surfaced under the host's own `WindowOut` (when
/// the host is labelled) — `td list` is a best-effort preview; `td rm` is the
/// authoritative fail-closed gate for exactly what a teardown would take.
fn window_out(topo: &Topology, wlabel: &Path, filter: Option<&Path>) -> WindowOut {
    let in_scope = |lbl: &Path| match filter {
        None => true,
        Some(f) => lbl.is_under_or_eq(f) || f.is_under_or_eq(lbl),
    };

    // Owned panes: any pane whose label is under this window label and in scope.
    let mut panes: Vec<PaneOut> = topo
        .panes
        .values()
        .filter_map(|p| {
            let pl = p.label.as_ref()?;
            if pl.kind() != Kind::Pane || !pl.is_under_or_eq(wlabel) || !in_scope(pl) {
                return None;
            }
            Some(PaneOut {
                path: pl.to_string(),
                stable_id: p.id.clone(),
                kind: p.kind.clone(),
                drifted: pane_drifted(topo, p),
            })
        })
        .collect();
    panes.sort_by(|a, b| a.path.cmp(&b.path));

    let live = topo
        .windows
        .values()
        .find(|w| w.label.as_ref() == Some(wlabel));
    let (stable_id, drifted, unmanaged_panes, foreign_panes) = match live {
        Some(w) => {
            let mut foreign = vec![];
            let mut unmanaged = vec![];
            for pid in &w.pane_ids {
                let Some(p) = topo.panes.get(pid) else {
                    continue;
                };
                match &p.label {
                    Some(pl) if pl.is_under_or_eq(wlabel) => {} // owned, listed above
                    Some(pl) => foreign.push(ForeignRef {
                        id: p.id.clone(),
                        path: pl.to_string(),
                    }),
                    None => match &p.raw_label {
                        Some(raw) => foreign.push(ForeignRef {
                            id: p.id.clone(),
                            path: raw.clone(),
                        }),
                        None => unmanaged.push(p.id.clone()),
                    },
                }
            }
            (w.id.clone(), window_drifted(topo, w), unmanaged, foreign)
        }
        None => (String::new(), false, vec![], vec![]),
    };

    WindowOut {
        path: wlabel.to_string(),
        stable_id,
        drifted,
        unmanaged_panes,
        foreign_panes,
        panes,
    }
}

/// A pane is drifted if its physical window's label (window part) != the pane label's window part.
fn pane_drifted(topo: &Topology, p: &crate::snapshot::PaneNode) -> bool {
    match (
        &p.label,
        topo.windows.get(&p.window_id).and_then(|w| w.label.clone()),
    ) {
        (Some(pl), Some(wl)) => pl.segments()[..2] != wl.segments()[..],
        (Some(_), None) => true,
        _ => false,
    }
}

/// A window is drifted if its physical session's label session-part != the window label's session-part.
fn window_drifted(topo: &Topology, w: &WindowNode) -> bool {
    match (
        &w.label,
        topo.sessions
            .get(&w.session_id)
            .and_then(|s| s.label.clone()),
    ) {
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

fn die_bad(e: crate::path::PathError) -> ! {
    crate::output::die("bad_path", &e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::*;

    fn mk_session(
        id: &str,
        name: &str,
        label: Option<&str>,
        window_ids: Vec<String>,
    ) -> SessionNode {
        let raw_label = label.map(|l| l.to_string());
        let parsed = label.and_then(|l| Path::parse(l).ok());
        SessionNode {
            id: id.into(),
            live_name: name.into(),
            raw_label,
            label: parsed,
            window_ids,
        }
    }
    fn mk_window(id: &str, sid: &str, label: Option<&str>, pane_ids: Vec<String>) -> WindowNode {
        let raw_label = label.map(|l| l.to_string());
        let parsed = label.and_then(|l| Path::parse(l).ok());
        WindowNode {
            id: id.into(),
            session_id: sid.into(),
            raw_label,
            label: parsed,
            pane_ids,
        }
    }
    fn mk_pane(id: &str, wid: &str, label: Option<&str>) -> PaneNode {
        let raw_label = label.map(|l| l.to_string());
        let parsed = label.and_then(|l| Path::parse(l).ok());
        PaneNode {
            id: id.into(),
            window_id: wid.into(),
            kind: "bash".into(),
            raw_label,
            label: parsed,
        }
    }
    fn sess<'a>(r: &'a ListResponse, path: &str) -> &'a SessionOut {
        r.sessions
            .iter()
            .find(|s| s.path == path)
            .unwrap_or_else(|| {
                panic!(
                    "session {path} missing: {:?}",
                    r.sessions.iter().map(|s| &s.path).collect::<Vec<_>>()
                )
            })
    }

    fn drifted_fixture() -> Topology {
        let mut t = Topology::default();
        t.sessions.insert(
            "$1".into(),
            mk_session("$1", "proj", Some("proj"), vec!["@1".into()]),
        );
        t.windows.insert(
            "@1".into(),
            mk_window("@1", "$1", Some("proj/win"), vec!["%1".into(), "%2".into()]),
        );
        t.panes
            .insert("%1".into(), mk_pane("%1", "@1", Some("proj/win/main")));
        t.panes
            .insert("%2".into(), mk_pane("%2", "@1", Some("proj/win/seo")));
        t
    }

    #[test]
    fn lists_owned_tree_without_drift() {
        let r = build(&drifted_fixture(), None);
        assert_eq!(r.sessions.len(), 1);
        let w = &sess(&r, "proj").windows[0];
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
        let w = &sess(&r, "proj").windows[0];
        assert_eq!(w.panes.len(), 1);
        assert_eq!(w.foreign_panes.len(), 1);
        assert_eq!(w.foreign_panes[0].path, "other/foo/bar");
        // The relabelled pane is now an orphan under "other" (no live other session).
        let other = sess(&r, "other");
        assert_eq!(other.live_name, "(orphan)");
        assert_eq!(other.windows[0].path, "other/foo");
        assert_eq!(other.windows[0].panes[0].path, "other/foo/bar");
    }

    #[test]
    fn scoped_filter_limits_to_subtree() {
        let mut t = drifted_fixture();
        t.sessions.insert(
            "$2".into(),
            mk_session("$2", "other", Some("other"), vec![]),
        );
        let r = build(&t, Some(&Path::parse("proj").unwrap()));
        assert_eq!(r.sessions.len(), 1);
        assert_eq!(r.sessions[0].path, "proj");
    }

    #[test]
    fn scoped_window_filter_shows_ancestor_session() {
        let mut t = Topology::default();
        t.sessions.insert(
            "$1".into(),
            mk_session("$1", "proj", Some("proj"), vec!["@1".into(), "@2".into()]),
        );
        t.windows
            .insert("@1".into(), mk_window("@1", "$1", Some("proj/a"), vec![]));
        t.windows
            .insert("@2".into(), mk_window("@2", "$1", Some("proj/b"), vec![]));
        let r = build(&t, Some(&Path::parse("proj/a").unwrap()));
        assert_eq!(r.sessions.len(), 1, "ancestor session must appear");
        assert_eq!(r.sessions[0].path, "proj");
        assert_eq!(
            r.sessions[0].windows.len(),
            1,
            "only proj/a should be listed"
        );
        assert_eq!(r.sessions[0].windows[0].path, "proj/a");
    }

    #[test]
    fn drifted_window_listed_under_label_session_not_dropped() {
        let mut t = Topology::default();
        t.sessions
            .insert("$1".into(), mk_session("$1", "proj", Some("proj"), vec![]));
        t.sessions.insert(
            "$other".into(),
            mk_session("$other", "other", Some("other"), vec!["@1".into()]),
        );
        t.windows.insert(
            "@1".into(),
            mk_window("@1", "$other", Some("proj/win"), vec![]),
        );
        let r = build(&t, None);
        let proj_sess = sess(&r, "proj");
        assert_eq!(
            proj_sess.windows.len(),
            1,
            "drifted window must appear under label-session"
        );
        assert_eq!(proj_sess.windows[0].path, "proj/win");
        assert!(proj_sess.windows[0].drifted, "must be flagged drifted");
        let other_sess = sess(&r, "other");
        assert_eq!(
            other_sess.windows.len(),
            0,
            "proj/win must not appear as owned under other"
        );
        assert_eq!(
            other_sess.foreign_windows.len(),
            1,
            "proj/win should appear as foreign"
        );
    }

    #[test]
    fn unparseable_pane_mark_surfaces_as_foreign_in_list() {
        let mut t = drifted_fixture();
        t.panes.insert(
            "%2".into(),
            PaneNode {
                id: "%2".into(),
                window_id: "@1".into(),
                kind: "bash".into(),
                raw_label: Some("my.server".into()),
                label: None,
            },
        );
        let r = build(&t, None);
        let w = &sess(&r, "proj").windows[0];
        assert_eq!(w.panes.len(), 1, "only owned pane should be listed");
        assert_eq!(
            w.foreign_panes.len(),
            1,
            "unparseable-marked pane must be foreign"
        );
        assert_eq!(w.foreign_panes[0].path, "my.server");
        assert!(w.unmanaged_panes.is_empty(), "must not be unmanaged");
    }

    // FIX (codex pass 5): a labelled window whose label-root session no longer
    // exists (physically hosted in an unlabelled session) must still be visible
    // under a synthesized "(orphan)" session root — not dropped.
    #[test]
    fn orphan_labelled_object_in_unlabelled_host_is_visible() {
        let mut t = Topology::default();
        // Unlabelled physical host session (e.g. a human scratch session).
        t.sessions.insert(
            "$h".into(),
            mk_session("$h", "scratch", None, vec!["@1".into()]),
        );
        // A labelled window + pane survive inside it; no "proj" session exists.
        t.windows.insert(
            "@1".into(),
            mk_window("@1", "$h", Some("proj/win"), vec!["%1".into()]),
        );
        t.panes
            .insert("%1".into(), mk_pane("%1", "@1", Some("proj/win/main")));
        let r = build(&t, None);
        let proj = sess(&r, "proj");
        assert_eq!(proj.live_name, "(orphan)", "synthesized orphan root");
        assert_eq!(proj.stable_id, "");
        assert_eq!(proj.windows.len(), 1);
        assert_eq!(proj.windows[0].path, "proj/win");
        assert_eq!(proj.windows[0].panes[0].path, "proj/win/main");
    }
}
