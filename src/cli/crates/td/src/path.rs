//! Hierarchical fleet path: 1–3 `/`-separated segments
//! (`session` / `session/window` / `session/window/pane`). The path is the
//! object's *label* (nominal identity), never a live tmux coordinate.

use std::fmt;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum PathError {
    #[error("empty path")]
    Empty,
    #[error("path '{0}' has {1} segments (expected 1–3)")]
    Arity(String, usize),
    #[error("segment '{0}' must match [A-Za-z0-9_-]+")]
    BadSegment(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Kind {
    Session,
    Window,
    Pane,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Path(Vec<String>);

impl Path {
    pub fn parse(s: &str) -> Result<Path, PathError> {
        if s.is_empty() {
            return Err(PathError::Empty);
        }
        let segs: Vec<String> = s.split('/').map(|x| x.to_string()).collect();
        if segs.is_empty() || segs.len() > 3 {
            return Err(PathError::Arity(s.to_string(), segs.len()));
        }
        for seg in &segs {
            if seg.is_empty()
                || !seg
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return Err(PathError::BadSegment(seg.clone()));
            }
        }
        Ok(Path(segs))
    }

    pub fn segments(&self) -> &[String] {
        &self.0
    }
    pub fn session(&self) -> &str {
        &self.0[0]
    }

    pub fn kind(&self) -> Kind {
        match self.0.len() {
            1 => Kind::Session,
            2 => Kind::Window,
            _ => Kind::Pane,
        }
    }

    /// True when `self` equals `prefix` or is a descendant — compared
    /// segment-by-segment (never raw string prefix).
    pub fn is_under_or_eq(&self, prefix: &Path) -> bool {
        self.0.len() >= prefix.0.len() && self.0[..prefix.0.len()] == prefix.0[..]
    }

    /// Trailing numeric segment as an integer, if the last segment is all digits.
    pub fn numeric_tail(&self) -> Option<u64> {
        self.0.last().and_then(|s| s.parse::<u64>().ok())
    }
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.join("/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_and_reports_kind() {
        assert_eq!(Path::parse("proj").unwrap().kind(), Kind::Session);
        assert_eq!(Path::parse("proj/marketing").unwrap().kind(), Kind::Window);
        assert_eq!(
            Path::parse("proj/marketing/seo").unwrap().kind(),
            Kind::Pane
        );
    }

    #[test]
    fn rejects_bad_arity_and_chars() {
        assert!(matches!(Path::parse(""), Err(PathError::Empty)));
        assert!(matches!(
            Path::parse("a/b/c/d"),
            Err(PathError::Arity(_, 4))
        ));
        assert!(matches!(Path::parse("a b"), Err(PathError::BadSegment(_))));
        assert!(matches!(Path::parse("a/b!"), Err(PathError::BadSegment(_))));
    }

    #[test]
    fn is_under_or_eq_is_segment_bounded() {
        let proj = Path::parse("proj").unwrap();
        assert!(Path::parse("proj").unwrap().is_under_or_eq(&proj));
        assert!(
            Path::parse("proj/marketing/seo")
                .unwrap()
                .is_under_or_eq(&proj)
        );
        assert!(!Path::parse("proj2").unwrap().is_under_or_eq(&proj));
        assert!(!Path::parse("project/x").unwrap().is_under_or_eq(&proj));
        let win = Path::parse("proj/marketing").unwrap();
        assert!(!Path::parse("proj/marketing2").unwrap().is_under_or_eq(&win));
    }

    #[test]
    fn roundtrips_display_and_segments() {
        let p = Path::parse("proj/marketing/seo").unwrap();
        assert_eq!(p.to_string(), "proj/marketing/seo");
        assert_eq!(p.segments(), &["proj", "marketing", "seo"]);
        assert_eq!(p.session(), "proj");
    }
}
