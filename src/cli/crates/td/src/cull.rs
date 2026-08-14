//! Pure teardown planner. Given a snapshot and a target path, compute exactly
//! what dies — including descendants of killed containers and containers
//! emptied by cascade — and classify foreign / unmanaged casualties.

use crate::path::Path;
use crate::snapshot::Topology;
use std::collections::BTreeSet;

#[derive(Debug, PartialEq)]
pub struct ForeignCasualty {
    pub id: String,
    pub path: String,
}

#[derive(Debug, PartialEq, Default)]
pub struct CullPlan {
    pub panes: Vec<String>,            // %N to kill, leaf order
    pub windows: Vec<String>,          // @N destroyed (target or emptied)
    pub sessions: Vec<String>,         // $N destroyed
    pub foreign: Vec<ForeignCasualty>, // labelled outside target → guard
    pub unmanaged: Vec<String>,        // unlabelled casualty ids (allowed)
    pub unmarked: Vec<String>,         // owned casualty paths (audit)
}

pub fn plan_cull(topo: &Topology, target: &Path) -> CullPlan {
    let under = |label: &Option<Path>| label.as_ref().is_some_and(|l| l.is_under_or_eq(target));

    // Target set (by label).
    let target_panes: BTreeSet<&String> = topo
        .panes
        .values()
        .filter(|p| under(&p.label))
        .map(|p| &p.id)
        .collect();
    let target_windows: BTreeSet<&String> = topo
        .windows
        .values()
        .filter(|w| under(&w.label))
        .map(|w| &w.id)
        .collect();
    let target_sessions: BTreeSet<&String> = topo
        .sessions
        .values()
        .filter(|s| under(&s.label))
        .map(|s| &s.id)
        .collect();

    // Downward: descendants of killed containers.
    let mut dead_panes: BTreeSet<String> = target_panes.iter().map(|s| (*s).clone()).collect();
    for wid in &target_windows {
        if let Some(w) = topo.windows.get(*wid) {
            dead_panes.extend(w.pane_ids.iter().cloned());
        }
    }
    for sid in &target_sessions {
        if let Some(s) = topo.sessions.get(*sid) {
            for wid in &s.window_ids {
                if let Some(w) = topo.windows.get(wid) {
                    dead_panes.extend(w.pane_ids.iter().cloned());
                }
            }
        }
    }

    // Upward cascade: a window dies if target or all its panes are dead;
    // a session dies if target or all its windows die.
    let mut dead_windows: BTreeSet<String> = target_windows.iter().map(|s| (*s).clone()).collect();
    for w in topo.windows.values() {
        if !w.pane_ids.is_empty() && w.pane_ids.iter().all(|p| dead_panes.contains(p)) {
            dead_windows.insert(w.id.clone());
        }
    }
    let mut dead_sessions: BTreeSet<String> =
        target_sessions.iter().map(|s| (*s).clone()).collect();
    for s in topo.sessions.values() {
        if !s.window_ids.is_empty() && s.window_ids.iter().all(|w| dead_windows.contains(w)) {
            dead_sessions.insert(s.id.clone());
        }
    }

    // Classify every casualty using both label (parsed) and raw_label (presence indicator).
    // - owned (unmarked): parsed label is under target
    // - foreign: raw_label is present but label is either None or not under target
    // - unmanaged: raw_label is None (no mark at all)
    let mut plan = CullPlan::default();
    let classify =
        |id: &str, label: &Option<Path>, raw_label: &Option<String>, plan: &mut CullPlan| {
            match label {
                Some(l) if l.is_under_or_eq(target) => plan.unmarked.push(l.to_string()),
                Some(l) => plan.foreign.push(ForeignCasualty {
                    id: id.into(),
                    path: l.to_string(),
                }),
                None => {
                    if let Some(raw) = raw_label {
                        // present mark, not parseable as a td path → treat as foreign
                        plan.foreign.push(ForeignCasualty {
                            id: id.into(),
                            path: raw.clone(),
                        });
                    } else {
                        plan.unmanaged.push(id.into());
                    }
                }
            }
        };

    let pane_ids: Vec<String> = dead_panes.iter().cloned().collect(); // BTreeSet → sorted, deterministic
    let window_ids: Vec<String> = dead_windows.iter().cloned().collect();
    let session_ids: Vec<String> = dead_sessions.iter().cloned().collect();
    for id in &pane_ids {
        let p = &topo.panes[id];
        classify(id, &p.label, &p.raw_label, &mut plan);
    }
    for id in &window_ids {
        let w = &topo.windows[id];
        classify(id, &w.label, &w.raw_label, &mut plan);
    }
    for id in &session_ids {
        let s = &topo.sessions[id];
        classify(id, &s.label, &s.raw_label, &mut plan);
    }
    plan.panes = pane_ids;
    plan.windows = window_ids;
    plan.sessions = session_ids;
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::*;

    fn sess(topo: &mut Topology, id: &str, name: &str, label: Option<&str>) {
        let raw_label = label.map(|l| l.to_string());
        let parsed = label.map(|l| Path::parse(l).unwrap());
        topo.sessions.insert(
            id.into(),
            SessionNode {
                id: id.into(),
                live_name: name.into(),
                raw_label,
                label: parsed,
                window_ids: vec![],
            },
        );
    }
    fn win(topo: &mut Topology, id: &str, sid: &str, label: Option<&str>) {
        let raw_label = label.map(|l| l.to_string());
        let parsed = label.map(|l| Path::parse(l).unwrap());
        topo.windows.insert(
            id.into(),
            WindowNode {
                id: id.into(),
                session_id: sid.into(),
                raw_label,
                label: parsed,
                pane_ids: vec![],
            },
        );
        topo.sessions
            .get_mut(sid)
            .unwrap()
            .window_ids
            .push(id.into());
    }
    fn pane(topo: &mut Topology, id: &str, wid: &str, label: Option<&str>) {
        let raw_label = label.map(|l| l.to_string());
        let parsed = label.map(|l| Path::parse(l).unwrap());
        topo.panes.insert(
            id.into(),
            PaneNode {
                id: id.into(),
                window_id: wid.into(),
                kind: "bash".into(),
                raw_label,
                label: parsed,
            },
        );
        topo.windows.get_mut(wid).unwrap().pane_ids.push(id.into());
    }

    /// Insert a pane with an unparseable raw_label (foreign-but-not-td-path).
    fn pane_raw(topo: &mut Topology, id: &str, wid: &str, raw: &str) {
        topo.panes.insert(
            id.into(),
            PaneNode {
                id: id.into(),
                window_id: wid.into(),
                kind: "bash".into(),
                raw_label: Some(raw.to_string()),
                label: None, // "my.server" won't parse as a td path
            },
        );
        topo.windows.get_mut(wid).unwrap().pane_ids.push(id.into());
    }

    fn fixture() -> Topology {
        let mut t = Topology::default();
        sess(&mut t, "$1", "proj", Some("proj"));
        win(&mut t, "@1", "$1", Some("proj/marketing"));
        pane(&mut t, "%1", "@1", Some("proj/marketing/main"));
        pane(&mut t, "%2", "@1", Some("proj/marketing/seo"));
        win(&mut t, "@2", "$1", Some("proj/infra"));
        pane(&mut t, "%3", "@2", Some("proj/infra/main"));
        sess(&mut t, "$9", "other", Some("other"));
        win(&mut t, "@9", "$9", Some("other/foo"));
        pane(&mut t, "%9", "@9", Some("other/foo/bar"));
        t
    }

    #[test]
    fn rm_session_takes_whole_subtree() {
        let plan = plan_cull(&fixture(), &Path::parse("proj").unwrap());
        assert_eq!(plan.panes, vec!["%1", "%2", "%3"]);
        assert_eq!(plan.windows, vec!["@1", "@2"]);
        assert_eq!(plan.sessions, vec!["$1"]);
        assert!(plan.foreign.is_empty());
        assert!(plan.unmanaged.is_empty());
    }

    #[test]
    fn rm_window_only_its_panes() {
        let plan = plan_cull(&fixture(), &Path::parse("proj/marketing").unwrap());
        assert_eq!(plan.panes, vec!["%1", "%2"]);
        assert_eq!(plan.windows, vec!["@1"]);
        assert!(
            plan.sessions.is_empty(),
            "session survives (proj/infra remains)"
        );
    }

    #[test]
    fn foreign_occupant_inside_killed_window_flagged() {
        let mut t = fixture();
        t.panes.get_mut("%9").unwrap().window_id = "@1".into();
        t.windows.get_mut("@9").unwrap().pane_ids.clear();
        t.windows.get_mut("@1").unwrap().pane_ids.push("%9".into());
        let plan = plan_cull(&t, &Path::parse("proj/marketing").unwrap());
        assert!(plan.panes.contains(&"%9".to_string()));
        assert_eq!(
            plan.foreign,
            vec![ForeignCasualty {
                id: "%9".into(),
                path: "other/foo/bar".into()
            }]
        );
    }

    #[test]
    fn cascade_destroys_foreign_host_container_flagged() {
        let mut t = fixture();
        t.panes.get_mut("%2").unwrap().window_id = "@9".into();
        t.windows
            .get_mut("@1")
            .unwrap()
            .pane_ids
            .retain(|p| p != "%2");
        t.windows.get_mut("@9").unwrap().pane_ids = vec!["%2".into()];
        let plan = plan_cull(&t, &Path::parse("proj").unwrap());
        assert!(plan.panes.contains(&"%2".to_string()));
        assert!(plan.windows.contains(&"@9".to_string()));
        assert!(
            plan.foreign
                .iter()
                .any(|f| f.id == "@9" && f.path == "other/foo")
        );
    }

    #[test]
    fn unlabelled_host_emptied_is_unmanaged_not_foreign() {
        let mut t = fixture();
        t.windows.get_mut("@9").unwrap().label = None;
        t.windows.get_mut("@9").unwrap().raw_label = None;
        t.sessions.get_mut("$9").unwrap().label = None;
        t.sessions.get_mut("$9").unwrap().raw_label = None;
        t.panes.get_mut("%2").unwrap().window_id = "@9".into();
        t.windows
            .get_mut("@1")
            .unwrap()
            .pane_ids
            .retain(|p| p != "%2");
        t.windows.get_mut("@9").unwrap().pane_ids = vec!["%2".into()];
        let plan = plan_cull(&t, &Path::parse("proj").unwrap());
        assert!(plan.foreign.is_empty(), "unlabelled host is not foreign");
        assert!(plan.unmanaged.contains(&"@9".to_string()));
    }

    /// Fix 1d: a pane with an unparseable raw_label (e.g. "my.server") that is
    /// physically inside a target window must appear in plan.foreign, not plan.unmanaged.
    #[test]
    fn unparseable_label_inside_killed_window_is_foreign() {
        let mut t = Topology::default();
        sess(&mut t, "$1", "proj", Some("proj"));
        win(&mut t, "@1", "$1", Some("proj/win"));
        pane(&mut t, "%1", "@1", Some("proj/win/main"));
        // %2 has a raw mark "my.server" which does not parse as a td path
        pane_raw(&mut t, "%2", "@1", "my.server");

        let plan = plan_cull(&t, &Path::parse("proj/win").unwrap());
        // %2 is inside the killed window, so it must be a casualty
        assert!(
            plan.panes.contains(&"%2".to_string()),
            "unparseable-labelled pane must be in kill list"
        );
        // It has a raw_label but no parsed label → foreign, not unmanaged
        assert!(
            plan.foreign
                .iter()
                .any(|f| f.id == "%2" && f.path == "my.server"),
            "pane with unparseable mark must appear in foreign, got: {:?}",
            plan.foreign
        );
        assert!(
            !plan.unmanaged.contains(&"%2".to_string()),
            "pane with mark must NOT be in unmanaged"
        );
    }
}
