use serde::Serialize;

#[derive(Serialize)]
pub struct AddResponse {
    pub status: String,
    pub kind: String,
    pub path: String,
    pub stable_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cmd: Option<String>,
}

#[derive(Serialize)]
pub struct ForeignRef {
    pub id: String,
    pub path: String,
}

/// Casualty set typed by level — a flat id list would be ambiguous since the
/// set spans panes/windows/sessions.
#[derive(Serialize)]
pub struct KilledSet {
    pub panes: Vec<String>,
    pub windows: Vec<String>,
    pub sessions: Vec<String>,
}

#[derive(Serialize)]
pub struct RmResponse {
    pub status: String,
    pub kind: String,
    pub path: String,
    pub killed: KilledSet,
    pub unmarked: Vec<String>,
    pub forced_foreign: Vec<ForeignRef>,
}

#[derive(Serialize)]
pub struct PaneOut {
    pub path: String,
    pub stable_id: String,
    pub kind: String,
    pub drifted: bool,
}
#[derive(Serialize)]
pub struct WindowOut {
    pub path: String,
    pub stable_id: String,
    pub drifted: bool,
    pub unmanaged_panes: Vec<String>,
    pub foreign_panes: Vec<ForeignRef>,
    pub panes: Vec<PaneOut>,
}
#[derive(Serialize)]
pub struct SessionOut {
    pub path: String,
    pub stable_id: String,
    pub live_name: String,
    pub unmanaged_windows: Vec<String>,
    pub foreign_windows: Vec<ForeignRef>,
    pub windows: Vec<WindowOut>,
}
#[derive(Serialize)]
pub struct ListResponse {
    pub sessions: Vec<SessionOut>,
}

#[derive(Serialize)]
pub struct ErrorResponse {
    pub error: String,
    pub message: String,
}

pub fn print_json<T: Serialize>(v: &T) {
    println!("{}", serde_json::to_string_pretty(v).unwrap());
}

/// Print an error (machine code + human message) to stderr and exit 1.
pub fn die(code: &str, message: &str) -> ! {
    eprintln!(
        "{}",
        serde_json::to_string_pretty(&ErrorResponse {
            error: code.into(),
            message: message.into(),
        })
        .unwrap()
    );
    std::process::exit(1);
}
