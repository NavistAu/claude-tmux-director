use crate::output::{print_json, ForeignRef, ListResponse, PaneOut, SessionOut, WindowOut};
use crate::path::Path;
use crate::snapshot::{self, Topology};

/// Build the label-hierarchy view with drift + foreign/unmanaged annotations,
/// optionally scoped to `filter` (only the subtree under that path).
pub fn build(topo: &Topology, filter: Option<&Path>) -> ListResponse {
    let in_scope = |p: &Option<Path>| match (filter, p) {
        (None, _) => true,
        (Some(f), Some(lbl)) => lbl.is_under_or_eq(f),
        (Some(_), None) => false,
    };

    let mut sessions = vec![];
    for s in topo.sessions.values() {
        let Some(slabel) = &s.label else { continue };
        if !in_scope(&s.label) { continue; }

        let mut windows = vec![];
        let mut foreign_windows = vec![];
        let mut unmanaged_windows = vec![];
        for wid in &s.window_ids {
            let Some(w) = topo.windows.get(wid) else { continue };
            match &w.label {
                Some(wl) if wl.is_under_or_eq(slabel) => windows.push(window_out(topo, w, wl)),
                Some(wl) => foreign_windows.push(ForeignRef { id: w.id.clone(), path: wl.to_string() }),
                None => unmanaged_windows.push(w.id.clone()),
            }
        }
        sessions.push(SessionOut {
            path: slabel.to_string(), stable_id: s.id.clone(), live_name: s.live_name.clone(),
            unmanaged_windows, foreign_windows, windows,
        });
    }
    ListResponse { sessions }
}

fn window_out(topo: &Topology, w: &crate::snapshot::WindowNode, wlabel: &Path) -> WindowOut {
    let mut panes = vec![];
    let mut foreign_panes = vec![];
    let mut unmanaged_panes = vec![];
    for pid in &w.pane_ids {
        let Some(p) = topo.panes.get(pid) else { continue };
        match &p.label {
            Some(pl) if pl.is_under_or_eq(wlabel) => panes.push(PaneOut {
                path: pl.to_string(), stable_id: p.id.clone(), kind: p.kind.clone(),
                drifted: drifted(topo, p),
            }),
            Some(pl) => foreign_panes.push(ForeignRef { id: p.id.clone(), path: pl.to_string() }),
            None => unmanaged_panes.push(p.id.clone()),
        }
    }
    WindowOut { path: wlabel.to_string(), stable_id: w.id.clone(), unmanaged_panes, foreign_panes, panes }
}

/// A pane is drifted if its physical window's label != its own label's window.
fn drifted(topo: &Topology, p: &crate::snapshot::PaneNode) -> bool {
    match (&p.label, topo.windows.get(&p.window_id).and_then(|w| w.label.clone())) {
        (Some(pl), Some(wl)) => pl.segments()[..2] != wl.segments()[..],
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

    fn drifted_fixture() -> Topology {
        let mut t = Topology::default();
        t.sessions.insert("$1".into(), SessionNode { id:"$1".into(), live_name:"proj".into(), label:Path::parse("proj").ok(), window_ids:vec!["@1".into()] });
        t.windows.insert("@1".into(), WindowNode { id:"@1".into(), session_id:"$1".into(), label:Path::parse("proj/win").ok(), pane_ids:vec!["%1".into(),"%2".into()] });
        t.panes.insert("%1".into(), PaneNode { id:"%1".into(), window_id:"@1".into(), kind:"bash".into(), label:Path::parse("proj/win/main").ok() });
        t.panes.insert("%2".into(), PaneNode { id:"%2".into(), window_id:"@1".into(), kind:"bash".into(), label:Path::parse("proj/win/seo").ok() });
        t
    }

    #[test]
    fn lists_owned_tree_without_drift() {
        let r = build(&drifted_fixture(), None);
        assert_eq!(r.sessions.len(), 1);
        let w = &r.sessions[0].windows[0];
        assert_eq!(w.panes.len(), 2);
        assert!(w.panes.iter().all(|p| !p.drifted));
    }

    #[test]
    fn flags_foreign_pane_and_drift() {
        let mut t = drifted_fixture();
        t.panes.get_mut("%2").unwrap().label = Path::parse("other/foo/bar").ok();
        let r = build(&t, None);
        let w = &r.sessions[0].windows[0];
        assert_eq!(w.panes.len(), 1);
        assert_eq!(w.foreign_panes.len(), 1);
        assert_eq!(w.foreign_panes[0].path, "other/foo/bar");
    }

    #[test]
    fn scoped_filter_limits_to_subtree() {
        let mut t = drifted_fixture();
        t.sessions.insert("$2".into(), SessionNode { id:"$2".into(), live_name:"other".into(), label:Path::parse("other").ok(), window_ids:vec![] });
        let r = build(&t, Some(&Path::parse("proj").unwrap()));
        assert_eq!(r.sessions.len(), 1);
        assert_eq!(r.sessions[0].path, "proj");
    }
}
