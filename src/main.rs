#[cfg(windows)]
mod windows;
#[cfg(windows)]
mod windows_input;

#[cfg(windows)]
fn main() {
    if let Err(error) = windows::share() {
        eprintln!("{error}");
    }
    println!("Sharing ended. Press Enter to exit.");
    let _ = std::io::stdin().read_line(&mut String::new());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Build the macOS sender with scripts/mac.sh.");
}
