//! Pure helpers for spawn placement: split-anchor selection and monotonic
//! auto-indexing, both computed over a snapshot and independent of focus.

use crate::path::Path;
use crate::snapshot::Topology;

/// Panes whose label's first two segments equal `window` (regardless of where
/// they physically live now). Used by `next_pane_index` which is intentionally
/// drift-aware (counts all nominally-owned panes).
fn window_label_panes<'a>(topo: &'a Topology, window: &Path) -> Vec<&'a crate::snapshot::PaneNode> {
    topo.panes
        .values()
        .filter(|p| match &p.label {
            Some(l) => {
                l.kind() == crate::path::Kind::Pane
                    && l.segments()[..2] == window.segments()[..2.min(window.segments().len())]
            }
            None => false,
        })
        .collect()
}

/// Next monotonic numeric pane index for `window` = max numeric tail + 1.
/// Counts ALL nominally-owned panes (including drifted) so indices never collide.
pub fn next_pane_index(topo: &Topology, window: &Path) -> u64 {
    window_label_panes(topo, window)
        .iter()
        .filter_map(|p| p.label.as_ref().and_then(|l| l.numeric_tail()))
        .max()
        .map_or(1, |m| m + 1)
}

/// Deterministic split target: the `main` pane, else smallest numeric, else
/// lexicographically-smallest explicit name.
///
/// Only considers panes that are BOTH:
/// - physically in `window_id` (not drifted out)
/// - owned by the window label (`label.is_under_or_eq(window)`)
///
/// Returns `None` if no qualifying pane exists.
pub fn split_anchor(topo: &Topology, window_id: &str, window: &Path) -> Option<String> {
    let panes: Vec<_> = topo
        .panes
        .values()
        .filter(|p| {
            p.window_id == window_id
                && match &p.label {
                    Some(l) => l.kind() == crate::path::Kind::Pane && l.is_under_or_eq(window),
                    None => false,
                }
        })
        .collect();

    if let Some(m) = panes.iter().find(|p| {
        p.label
            .as_ref()
            .is_some_and(|l| l.segments().last().map(String::as_str) == Some("main"))
    }) {
        return Some(m.id.clone());
    }
    let mut numeric: Vec<_> = panes
        .iter()
        .filter_map(|p| {
            p.label
                .as_ref()
                .and_then(|l| l.numeric_tail())
                .map(|n| (n, p.id.clone()))
        })
        .collect();
    numeric.sort();
    if let Some((_, id)) = numeric.first() {
        return Some(id.clone());
    }
    let mut named: Vec<_> = panes
        .iter()
        .filter(|p| p.label.as_ref().and_then(|l| l.numeric_tail()).is_none())
        .map(|p| (p.label.as_ref().unwrap().to_string(), p.id.clone()))
        .collect();
    named.sort();
    named.first().map(|(_, id)| id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::*;

    /// Build a topology with panes in window `@1`. All panes have `window_id = "@1"` by default.
    fn topo_with(labels: &[(&str, &str)]) -> Topology {
        // (pane_id, label)
        let mut t = Topology::default();
        t.sessions.insert(
            "$1".into(),
            SessionNode {
                id: "$1".into(),
                live_name: "proj".into(),
                raw_label: Some("proj".into()),
                label: Path::parse("proj").ok(),
                window_ids: vec!["@1".into()],
            },
        );
        t.windows.insert(
            "@1".into(),
            WindowNode {
                id: "@1".into(),
                session_id: "$1".into(),
                raw_label: Some("proj/win".into()),
                label: Path::parse("proj/win").ok(),
                pane_ids: labels.iter().map(|(i, _)| i.to_string()).collect(),
            },
        );
        for (id, lbl) in labels {
            t.panes.insert(
                id.to_string(),
                PaneNode {
                    id: id.to_string(),
                    window_id: "@1".into(),
                    kind: "bash".into(),
                    raw_label: Some(lbl.to_string()),
                    label: Path::parse(lbl).ok(),
                },
            );
        }
        t
    }

    #[test]
    fn next_index_is_monotonic_max_plus_one() {
        let t = topo_with(&[
            ("%1", "proj/win/main"),
            ("%2", "proj/win/1"),
            ("%3", "proj/win/3"),
        ]);
        let win = Path::parse("proj/win").unwrap();
        assert_eq!(next_pane_index(&t, &win), 4); // gap at /2 not reused
    }

    #[test]
    fn next_index_counts_drifted_pane() {
        let mut t = topo_with(&[("%1", "proj/win/main"), ("%2", "proj/win/2")]);
        t.panes.get_mut("%2").unwrap().window_id = "@elsewhere".into(); // drifted out
        assert_eq!(next_pane_index(&t, &Path::parse("proj/win").unwrap()), 3);
    }

    #[test]
    fn anchor_prefers_main_then_smallest_numeric() {
        let t = topo_with(&[
            ("%1", "proj/win/main"),
            ("%2", "proj/win/2"),
            ("%3", "proj/win/10"),
        ]);
        let win = Path::parse("proj/win").unwrap();
        assert_eq!(split_anchor(&t, "@1", &win).unwrap(), "%1");
        let t2 = topo_with(&[("%2", "proj/win/2"), ("%3", "proj/win/10")]); // no main
        assert_eq!(split_anchor(&t2, "@1", &win).unwrap(), "%2"); // 2 before 10 (numeric)
    }

    #[test]
    fn anchor_none_when_no_labelled_pane() {
        let t = topo_with(&[]);
        assert!(split_anchor(&t, "@1", &Path::parse("proj/win").unwrap()).is_none());
    }

    // FIX 2 new test: a pane that drifted out of window @1 must NOT be chosen
    // as the anchor for @1 even if its label is under proj/win.
    #[test]
    fn anchor_excludes_drifted_pane() {
        let mut t = topo_with(&[("%1", "proj/win/main"), ("%2", "proj/win/2")]);
        // %1 drifted out to @other — should NOT be selected for @1
        t.panes.get_mut("%1").unwrap().window_id = "@other".into();
        let win = Path::parse("proj/win").unwrap();
        // %2 is still physically in @1, so it should be chosen
        let anchor = split_anchor(&t, "@1", &win);
        assert_eq!(
            anchor.as_deref(),
            Some("%2"),
            "drifted %1 must be excluded; %2 should win"
        );
        // If the only candidate drifted out, expect None
        t.panes.get_mut("%2").unwrap().window_id = "@other".into();
        assert!(
            split_anchor(&t, "@1", &win).is_none(),
            "no in-window pane → None"
        );
    }
}
