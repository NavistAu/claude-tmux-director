//! In-memory snapshot of the tmux object graph, taken once before any mutation.
//! All cull planning is a pure function over this — no live re-queries.

use crate::path::Path;
use crate::tmux_topo::{Result, TmuxError, get_scoped_option, tmux};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct PaneNode {
    pub id: String,                // %N
    pub window_id: String,         // @N (physical parent)
    pub raw_label: Option<String>, // @tb_name raw value if present/non-empty
    pub label: Option<Path>,       // @tb_name parsed (Some only if raw_label parses)
    pub kind: String,              // pane_current_command-derived (best effort)
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowNode {
    pub id: String,                // @N
    pub session_id: String,        // $N (physical parent)
    pub raw_label: Option<String>, // @td_w raw value if present/non-empty
    pub label: Option<Path>,       // @td_w parsed (Some only if raw_label parses)
    pub pane_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionNode {
    pub id: String, // $N
    pub live_name: String,
    pub raw_label: Option<String>, // @td raw value if present/non-empty
    pub label: Option<Path>,       // @td parsed (Some only if raw_label parses)
    pub window_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Topology {
    pub sessions: HashMap<String, SessionNode>,
    pub windows: HashMap<String, WindowNode>,
    pub panes: HashMap<String, PaneNode>,
}

/// Build a full topology snapshot from the live tmux server.
/// Labels are read non-inheriting via get_scoped_option so a child with no own
/// value cannot show an ancestor's value.
pub fn capture() -> Result<Topology> {
    let mut topo = Topology::default();

    // Sessions: read id + live_name from list-sessions; label via session-scoped option.
    // A cold tmux (no server yet) is an EMPTY topology, not an error — otherwise the
    // very first `td add session` on a fresh machine would fail with `tmux`.
    let sessions_raw = match tmux(&["list-sessions", "-F", "#{session_id}|#{session_name}"]) {
        Ok(s) => s,
        Err(TmuxError::NotRunning) => return Ok(topo),
        Err(e) => return Err(e),
    };
    for line in sessions_raw.lines() {
        let p: Vec<&str> = line.splitn(2, '|').collect();
        if p.len() < 2 {
            continue;
        }
        let sid = p[0].to_string();
        let raw = get_scoped_option("", &sid, "@td");
        let label = raw.as_deref().and_then(|s| Path::parse(s).ok());
        topo.sessions.insert(
            sid.clone(),
            SessionNode {
                id: sid,
                live_name: p[1].to_string(),
                raw_label: raw,
                label,
                window_ids: vec![],
            },
        );
    }

    // Windows: read id + session_id from list-windows; label via window-scoped option.
    for line in tmux(&["list-windows", "-a", "-F", "#{window_id}|#{session_id}"])?.lines() {
        let p: Vec<&str> = line.splitn(2, '|').collect();
        if p.len() < 2 {
            continue;
        }
        let wid = p[0].to_string();
        let sid = p[1].to_string();
        let raw = get_scoped_option("-w", &wid, "@td_w");
        let label = raw.as_deref().and_then(|s| Path::parse(s).ok());
        let w = WindowNode {
            id: wid.clone(),
            session_id: sid.clone(),
            raw_label: raw,
            label,
            pane_ids: vec![],
        };
        if let Some(s) = topo.sessions.get_mut(&sid) {
            s.window_ids.push(wid.clone());
        }
        topo.windows.insert(wid, w);
    }

    // Panes: read id + window_id + kind from list-panes; label via pane-scoped option.
    for line in tmux(&[
        "list-panes",
        "-a",
        "-F",
        "#{pane_id}|#{window_id}|#{pane_current_command}",
    ])?
    .lines()
    {
        let p: Vec<&str> = line.splitn(3, '|').collect();
        if p.len() < 3 {
            continue;
        }
        let pid = p[0].to_string();
        let wid = p[1].to_string();
        let kind = p[2].to_string();
        let raw = get_scoped_option("-p", &pid, "@tb_name");
        let label = raw.as_deref().and_then(|s| Path::parse(s).ok());
        let pane = PaneNode {
            id: pid.clone(),
            window_id: wid.clone(),
            raw_label: raw,
            label,
            kind,
        };
        if let Some(w) = topo.windows.get_mut(&wid) {
            w.pane_ids.push(pid.clone());
        }
        topo.panes.insert(pid, pane);
    }

    Ok(topo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::Kind;

    #[test]
    fn node_with_valid_label_has_both_fields_set() {
        let node = SessionNode {
            id: "$3".into(),
            live_name: "proj".into(),
            raw_label: Some("proj".into()),
            label: Path::parse("proj").ok(),
            window_ids: vec![],
        };
        assert!(node.label.is_some());
        assert!(node.raw_label.is_some());
        assert_eq!(node.label.as_ref().unwrap().kind(), Kind::Session);
    }

    #[test]
    fn node_with_unparseable_label_has_raw_but_no_parsed() {
        // An unparseable raw label should set raw_label but leave label None.
        let raw = Some("my.server".to_string());
        let label = raw.as_deref().and_then(|s| Path::parse(s).ok());
        assert!(raw.is_some());
        assert!(label.is_none(), "my.server is not a valid td path");
    }

    #[test]
    fn unlabelled_node_has_both_none() {
        let raw: Option<String> = None;
        let label = raw.as_deref().and_then(|s| Path::parse(s).ok());
        assert!(raw.is_none());
        assert!(label.is_none());
    }
}
