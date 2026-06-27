use clap::Parser;

#[allow(dead_code)]
mod path;
#[allow(dead_code)]
mod tmux_topo;
#[allow(dead_code)]
mod snapshot;
#[allow(dead_code)]
mod cull;
#[allow(dead_code)]
mod output;
#[allow(dead_code)]
mod spawn;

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
    /// Print version and exit (placeholder until verbs land)
    Version,
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Version => println!("td {}", env!("CARGO_PKG_VERSION")),
    }
    let _ = cli.plain;
}
