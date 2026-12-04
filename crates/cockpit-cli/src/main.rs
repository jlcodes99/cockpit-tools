fn main() -> anyhow::Result<()> {
    cockpit_cli::run(std::env::args_os())
}
