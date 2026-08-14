use crate::AddWhat;
use crate::output::{AddResponse, die, print_json};
use crate::path::{Kind, Path};
use crate::snapshot;
use crate::spawn::{next_pane_index, split_anchor};
use crate::tmux_topo as tx;

fn err<E: std::fmt::Display>(code: &str, e: E) -> ! {
    die(code, &e.to_string())
}

pub fn run(what: AddWhat, _plain: bool) {
    let topo = snapshot::capture().unwrap_or_else(|e| err("tmux", e));
    let cwd = tx::cwd();
    match what {
        AddWhat::Session { name, cmd } => {
            let path = Path::parse(&name).unwrap_or_else(|e| err("bad_path", e));
            if path.kind() != Kind::Session {
                die("bad_path", "session path must be one segment");
            }
            // Fix 1: preflight every label this command will create (session + adopted
            // initial window + pane), not just the session path.
            preflight_absent(
                &topo,
                &[
                    path.to_string(),
                    format!("{path}/main"),
                    format!("{path}/main/main"),
                ],
            );
            let mut live = name.clone();
            let mut n = 2;
            while tx::session_name_exists(&live) {
                live = format!("{name}-{n}");
                n += 1;
            }
            let sid =
                tx::new_session(&live, &cwd, cmd.as_deref()).unwrap_or_else(|e| err("tmux", e));
            tx::set_session_label(&sid, &path.to_string()).ok();
            let wid = first_window(&sid).unwrap_or_else(|| err("tmux", "no window in new session"));
            // Fix 4: set live name of the initial window to "main"
            tx::rename_window(&wid, "main").ok();
            tx::set_window_label(&wid, &format!("{path}/main")).ok();
            let pid = tx::first_pane_of(&wid).unwrap_or_else(|e| err("tmux", e));
            tx::set_pane_label(&pid, &format!("{path}/main/main"), path.session()).ok();
            print_json(&AddResponse {
                status: "added".into(),
                kind: "session".into(),
                path: path.to_string(),
                stable_id: sid,
                cmd,
            });
        }
        AddWhat::Window { path, cmd } => {
            let path = Path::parse(&path).unwrap_or_else(|e| err("bad_path", e));
            if path.kind() != Kind::Window {
                die("bad_path", "window path must be two segments");
            }
            // Fix 1: preflight the window label AND its adopted initial pane label.
            preflight_absent(&topo, &[path.to_string(), format!("{path}/main")]);
            let session = Path::parse(path.session()).unwrap();
            let sid = find_session(&topo, &session)
                .unwrap_or_else(|| die("parent_missing", &format!("session {session} not found")));
            // Live window name = last path segment, suffixed on collision within the
            // session (tmux allows dup window names; identity stays @td_w = path).
            let base = path.segments().last().unwrap().clone();
            let existing = tx::window_names(&sid);
            let mut window_name = base.clone();
            let mut wn = 2;
            while existing.contains(&window_name) {
                window_name = format!("{base}-{wn}");
                wn += 1;
            }
            let wid = tx::new_window(&sid, &window_name, &cwd, cmd.as_deref())
                .unwrap_or_else(|e| err("tmux", e));
            tx::set_window_label(&wid, &path.to_string()).ok();
            let pid = tx::first_pane_of(&wid).unwrap_or_else(|e| err("tmux", e));
            tx::set_pane_label(&pid, &format!("{path}/main"), path.session()).ok();
            print_json(&AddResponse {
                status: "added".into(),
                kind: "window".into(),
                path: path.to_string(),
                stable_id: wid,
                cmd,
            });
        }
        AddWhat::Pane {
            path,
            horiz,
            vert,
            from,
            cmd,
            help: _,
        } => {
            let path = parse_or_autoname(&topo, &path);
            if exists(&topo, &path) {
                die("path_exists", &format!("{path} already exists"));
            }
            let window = Path::parse(&path.segments()[..2].join("/")).unwrap();
            // Fix 2: resolve the window id up-front (applies to both --from and default paths)
            let wid = find_window(&topo, &window)
                .unwrap_or_else(|| die("parent_missing", &format!("window {window} not found")));
            let anchor = match &from {
                Some(f) => {
                    let fp = Path::parse(f).unwrap_or_else(|e| err("bad_path", e));
                    if fp.kind() != Kind::Pane {
                        die(
                            "bad_path",
                            &format!("--from {fp} must be a pane path (3 segments)"),
                        );
                    }
                    let pane = find_pane(&topo, &fp).unwrap_or_else(|| {
                        die("path_not_found", &format!("--from {fp} not found"))
                    });
                    if topo.panes[&pane].window_id != wid {
                        die(
                            "foreign_split_anchor",
                            &format!("--from {fp} is not in window {window}"),
                        );
                    }
                    pane
                }
                // Fix 2: pass wid so only physically-in-window panes are considered
                None => split_anchor(&topo, &wid, &window).unwrap_or_else(|| {
                    die(
                        "no_split_anchor",
                        &format!("no labelled pane in {window}; pass --from"),
                    )
                }),
            };
            let pid = tx::split_pane(&anchor, horiz && !vert, &cwd, cmd.as_deref())
                .unwrap_or_else(|e| err("tmux", e));
            tx::set_pane_label(&pid, &path.to_string(), path.session()).ok();
            print_json(&AddResponse {
                status: "added".into(),
                kind: "pane".into(),
                path: path.to_string(),
                stable_id: pid,
                cmd,
            });
        }
    }
}

/// Fail `path_exists` if any of the given labels already labels a live object.
/// Used to preflight EVERY codeword a command will create (incl. adopted
/// initial window/pane labels), so no `td add` can silently duplicate a mark.
fn preflight_absent(t: &snapshot::Topology, labels: &[String]) {
    for l in labels {
        if let Ok(p) = Path::parse(l)
            && exists(t, &p)
        {
            die("path_exists", &format!("{l} already exists"));
        }
    }
}

fn parse_or_autoname(topo: &snapshot::Topology, raw: &str) -> Path {
    let p = Path::parse(raw).unwrap_or_else(|e| die("bad_path", &e.to_string()));
    match p.kind() {
        Kind::Pane => p,
        Kind::Window => {
            let idx = next_pane_index(topo, &p);
            Path::parse(&format!("{p}/{idx}")).unwrap()
        }
        Kind::Session => die("bad_path", "pane path needs a window (2 or 3 segments)"),
    }
}

// Fix 3: exists checks across ALL object kinds by exact label equality.
fn exists(t: &snapshot::Topology, p: &Path) -> bool {
    t.sessions.values().any(|s| s.label.as_ref() == Some(p))
        || t.windows.values().any(|w| w.label.as_ref() == Some(p))
        || t.panes.values().any(|x| x.label.as_ref() == Some(p))
}

fn find_session(t: &snapshot::Topology, p: &Path) -> Option<String> {
    let mut it = t.sessions.values().filter(|s| s.label.as_ref() == Some(p));
    let first = it.next()?;
    if it.next().is_some() {
        die("ambiguous_path", &format!("{p} matches multiple sessions"));
    }
    Some(first.id.clone())
}
fn find_window(t: &snapshot::Topology, p: &Path) -> Option<String> {
    let mut it = t.windows.values().filter(|w| w.label.as_ref() == Some(p));
    let first = it.next()?;
    if it.next().is_some() {
        die("ambiguous_path", &format!("{p} matches multiple windows"));
    }
    Some(first.id.clone())
}
fn find_pane(t: &snapshot::Topology, p: &Path) -> Option<String> {
    let mut it = t.panes.values().filter(|x| x.label.as_ref() == Some(p));
    let first = it.next()?;
    if it.next().is_some() {
        die("ambiguous_path", &format!("{p} matches multiple panes"));
    }
    Some(first.id.clone())
}
fn first_window(sid: &str) -> Option<String> {
    tx::tmux(&["list-windows", "-t", sid, "-F", "#{window_id}"])
        .ok()
        .and_then(|s| s.lines().next().map(|x| x.to_string()))
}
