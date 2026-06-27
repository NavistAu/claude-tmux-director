//! In-memory snapshot of the tmux object graph, taken once before any mutation.
//! All cull planning is a pure function over this — no live re-queries.

use crate::path::Path;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct PaneNode {
    pub id: String,            // %N
    pub window_id: String,     // @N (physical parent)
    pub label: Option<Path>,   // @tb_name parsed
    pub kind: String,          // pane_current_command-derived (best effort)
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowNode {
    pub id: String,            // @N
    pub session_id: String,    // $N (physical parent)
    pub label: Option<Path>,   // @td parsed
    pub pane_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionNode {
    pub id: String,            // $N
    pub live_name: String,
    pub label: Option<Path>,   // @td parsed
    pub window_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Topology {
    pub sessions: HashMap<String, SessionNode>,
    pub windows: HashMap<String, WindowNode>,
    pub panes: HashMap<String, PaneNode>,
}

impl Topology {
    /// Parse a session into the topology from a `$id|live_name|@td` line.
    pub fn parse_session_line(line: &str) -> Option<SessionNode> {
        let p: Vec<&str> = line.splitn(3, '|').collect();
        if p.len() < 2 { return None; }
        Some(SessionNode {
            id: p[0].to_string(),
            live_name: p[1].to_string(),
            label: p.get(2).filter(|s| !s.is_empty()).and_then(|s| Path::parse(s).ok()),
            window_ids: vec![],
        })
    }
}

use crate::tmux_topo::{tmux, Result};

/// Build a full topology snapshot from the live tmux server.
pub fn capture() -> Result<Topology> {
    let mut topo = Topology::default();

    for line in tmux(&["list-sessions", "-F", "#{session_id}|#{session_name}|#{@td}"])?.lines() {
        if let Some(s) = Topology::parse_session_line(line) { topo.sessions.insert(s.id.clone(), s); }
    }
    for line in tmux(&["list-windows", "-a", "-F", "#{window_id}|#{session_id}|#{@td_w}"])?.lines() {
        let p: Vec<&str> = line.splitn(3, '|').collect();
        if p.len() < 2 { continue; }
        let w = WindowNode {
            id: p[0].to_string(),
            session_id: p[1].to_string(),
            label: p.get(2).filter(|s| !s.is_empty()).and_then(|s| Path::parse(s).ok()),
            pane_ids: vec![],
        };
        if let Some(s) = topo.sessions.get_mut(&w.session_id) { s.window_ids.push(w.id.clone()); }
        topo.windows.insert(w.id.clone(), w);
    }
    for line in tmux(&["list-panes", "-a", "-F", "#{pane_id}|#{window_id}|#{pane_current_command}|#{@tb_name}"])?.lines() {
        let p: Vec<&str> = line.splitn(4, '|').collect();
        if p.len() < 3 { continue; }
        let pane = PaneNode {
            id: p[0].to_string(),
            window_id: p[1].to_string(),
            kind: p[2].to_string(),
            label: p.get(3).filter(|s| !s.is_empty()).and_then(|s| Path::parse(s).ok()),
        };
        if let Some(w) = topo.windows.get_mut(&pane.window_id) { w.pane_ids.push(pane.id.clone()); }
        topo.panes.insert(pane.id.clone(), pane);
    }
    Ok(topo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::Kind;

    #[test]
    fn parse_session_line_reads_label() {
        let s = Topology::parse_session_line("$3|proj|proj").unwrap();
        assert_eq!(s.id, "$3");
        assert_eq!(s.live_name, "proj");
        assert_eq!(s.label.as_ref().unwrap().kind(), Kind::Session);

        let unlabelled = Topology::parse_session_line("$4|scratch|").unwrap();
        assert!(unlabelled.label.is_none());
    }
}
