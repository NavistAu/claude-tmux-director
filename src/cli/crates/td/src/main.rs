use clap::Parser;

mod commands;
#[allow(dead_code)]
mod cull;
#[allow(dead_code)]
mod output;
#[allow(dead_code)]
mod path;
#[allow(dead_code)]
mod snapshot;
#[allow(dead_code)]
mod spawn;
#[allow(dead_code)]
mod tmux_topo;

#[derive(Parser)]
#[command(name = "td", about = "tmux-director: fleet topology lifecycle")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
    /// Output plain text instead of JSON
    #[arg(long, global = true)]
    plain: bool,
}

#[derive(clap::Subcommand)]
enum Commands {
    /// Create a session, window, or pane
    Add {
        #[command(subcommand)]
        what: AddWhat,
    },
    /// Show the managed topology (optionally scoped to a path)
    List { path: Option<String> },
    /// Cull a session, window, or pane
    Rm {
        #[command(subcommand)]
        what: RmWhat,
    },
}

#[derive(clap::Subcommand)]
pub enum AddWhat {
    Session {
        name: String,
        #[arg(long)]
        cmd: Option<String>,
    },
    Window {
        path: String,
        #[arg(long)]
        cmd: Option<String>,
    },
    #[command(disable_help_flag = true)]
    Pane {
        path: String,
        #[arg(long, short = 'h')]
        horiz: bool,
        #[arg(long, short = 'v')]
        vert: bool,
        #[arg(long)]
        from: Option<String>,
        #[arg(long)]
        cmd: Option<String>,
        #[arg(long, action = clap::ArgAction::Help)]
        help: Option<bool>,
    },
}

#[derive(clap::Subcommand)]
pub enum RmWhat {
    Session {
        name: String,
        #[arg(long)]
        force: bool,
    },
    Window {
        path: String,
        #[arg(long)]
        force: bool,
    },
    Pane {
        path: String,
    },
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Add { what } => commands::add::run(what, cli.plain),
        Commands::List { path } => commands::list::run(path.as_deref(), cli.plain),
        Commands::Rm { what } => commands::rm::run(what, cli.plain),
    }
}
