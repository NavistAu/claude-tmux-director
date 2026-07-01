use crate::cull::plan_cull;
use crate::output::{die, print_json, ForeignRef, KilledSet, RmResponse};
use crate::path::{Kind, Path};
use crate::snapshot::{self, Topology};
use crate::tmux_topo as tx;
use crate::RmWhat;

pub fn run(what: RmWhat, _plain: bool) {
    let (raw, kind_word, force, expect): (String, &str, bool, Kind) = match what {
        RmWhat::Session { name, force } => (name, "session", force, Kind::Session),
        RmWhat::Window { path, force } => (path, "window", force, Kind::Window),
        RmWhat::Pane { path } => (path, "pane", false, Kind::Pane),
    };
    let target = Path::parse(&raw).unwrap_or_else(|e| die("bad_path", &e.to_string()));
    if target.kind() != expect { die("bad_path", &format!("{kind_word} path arity mismatch")); }

    let topo = snapshot::capture().unwrap_or_else(|e| die("tmux", &e.to_string()));

    if matches_obj(&topo, &target).is_none() { die("path_not_found", &format!("{target} not found")); }

    cascade_guard(&topo, &target, kind_word);

    let plan = plan_cull(&topo, &target);

    // Fail closed if the teardown set contains a duplicate owned label — corruption
    // that `td add`'s preflight prevents but a hand `tb mark`/drift could create.
    // Surface it rather than silently sweeping both objects (spec: fail closed on
    // ambiguity).
    {
        let mut seen = std::collections::HashSet::new();
        for p in &plan.unmarked {
            if !seen.insert(p.as_str()) {
                die("ambiguous_path", &format!("label {p} is on multiple objects in the teardown set"));
            }
        }
    }

    if !plan.foreign.is_empty() && !force {
        let list: Vec<String> = plan.foreign.iter().map(|f| format!("{} ({})", f.id, f.path)).collect();
        die("foreign_occupants", &format!("would destroy foreign-labelled objects: {}; pass --force", list.join(", ")));
    }

    // Propagate genuine kill failures; only already-gone is tolerated inside kill_*.
    for id in &plan.panes { tx::kill_pane(id).unwrap_or_else(|e| die("tmux", &format!("kill pane {id}: {e}"))); }
    for id in &plan.windows { tx::kill_window(id).unwrap_or_else(|e| die("tmux", &format!("kill window {id}: {e}"))); }
    for id in &plan.sessions { tx::kill_session(id).unwrap_or_else(|e| die("tmux", &format!("kill session {id}: {e}"))); }

    print_json(&RmResponse {
        status: "removed".into(), kind: kind_word.into(), path: target.to_string(),
        killed: KilledSet { panes: plan.panes, windows: plan.windows, sessions: plan.sessions },
        unmarked: plan.unmarked,
        forced_foreign: plan.foreign.into_iter().map(|f| ForeignRef { id: f.id, path: f.path }).collect(),
    });
}

fn cascade_guard(topo: &Topology, target: &Path, kind_word: &str) {
    match kind_word {
        "pane" => {
            if let Some(pid) = find_pane(topo, target) {
                let wid = &topo.panes[&pid].window_id;
                if let Some(w) = topo.windows.get(wid)
                    && w.pane_ids.len() == 1 { die("last_pane", "only pane in its window — use `td rm window`"); }
            }
        }
        "window" => {
            if let Some(wid) = find_window(topo, target) {
                let sid = &topo.windows[&wid].session_id;
                if let Some(s) = topo.sessions.get(sid)
                    && s.window_ids.len() == 1 { die("last_window", "only window in its session — use `td rm session`"); }
            }
        }
        _ => {}
    }
}

fn matches_obj(t: &Topology, p: &Path) -> Option<String> {
    match p.kind() { Kind::Session => find_session(t,p), Kind::Window => find_window(t,p), Kind::Pane => find_pane(t,p) }
}
fn find_session(t: &Topology, p: &Path) -> Option<String> {
    let mut it = t.sessions.values().filter(|s| s.label.as_ref() == Some(p));
    let first = it.next()?;
    if it.next().is_some() { die("ambiguous_path", &format!("{p} matches multiple sessions")); }
    Some(first.id.clone())
}
fn find_window(t: &Topology, p: &Path) -> Option<String> {
    let mut it = t.windows.values().filter(|w| w.label.as_ref() == Some(p));
    let first = it.next()?;
    if it.next().is_some() { die("ambiguous_path", &format!("{p} matches multiple windows")); }
    Some(first.id.clone())
}
fn find_pane(t: &Topology, p: &Path) -> Option<String> {
    let mut it = t.panes.values().filter(|x| x.label.as_ref() == Some(p));
    let first = it.next()?;
    if it.next().is_some() { die("ambiguous_path", &format!("{p} matches multiple panes")); }
    Some(first.id.clone())
}
