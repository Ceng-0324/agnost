use clap::Parser;

#[derive(Parser)]
#[command(
    version,
    about = "agnost segmented prompt engine",
    arg_required_else_help = true
)]
struct Cli {}

fn main() {
    Cli::parse();
}
