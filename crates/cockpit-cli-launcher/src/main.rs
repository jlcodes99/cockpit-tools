#[cfg(windows)]
mod windows_launcher;

#[cfg(windows)]
fn main() {
    std::process::exit(windows_launcher::run().unwrap_or_else(|error| {
        eprintln!("cockpit-cli: {error}");
        1
    }));
}

#[cfg(not(windows))]
fn main() {}
