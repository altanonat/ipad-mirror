use std::{io, thread, time::Duration};
#[cfg(windows)]
use std::{
    net::{Ipv4Addr, TcpStream},
    process::Command,
};

const APPLE_PORT: u16 = 27015;

#[cfg(windows)]
pub fn open() -> io::Result<TcpStream> {
    let address = (Ipv4Addr::LOCALHOST, APPLE_PORT).into();
    let socket = connect_with_recovery(
        || TcpStream::connect_timeout(&address, Duration::from_secs(2)),
        start_apple_usb,
        Duration::from_millis(600),
    )?;
    socket.set_nodelay(true)?;
    Ok(socket)
}

fn connect_with_recovery<T>(
    mut connect: impl FnMut() -> io::Result<T>,
    recover: impl FnOnce(),
    delay: Duration,
) -> io::Result<T> {
    let mut error = match connect() {
        Ok(socket) => return Ok(socket),
        Err(e) => e,
    };
    if matches!(
        error.kind(),
        io::ErrorKind::ConnectionRefused | io::ErrorKind::TimedOut
    ) {
        eprintln!("Waiting for the Apple USB service on this PC...");
        recover();
        for _ in 0..5 {
            thread::sleep(delay);
            match connect() {
                Ok(socket) => return Ok(socket),
                Err(e) => error = e,
            }
        }
    }
    Err(io::Error::new(error.kind(), format!(
        "Windows could not reach Apple's USB service at 127.0.0.1:{APPLE_PORT} ({error}).\n\
         Install or update Apple Devices: https://apps.microsoft.com/detail/9np83lwlpz9k\n\
         Open Apple Devices and check that it shows the unlocked iPad. If Apple Mobile Device Service is listed in services.msc, restart it. Then run Mirror again."
    )))
}

#[cfg(windows)]
const START_SCRIPT: &str = include_str!("start-apple-usb.ps1");

#[cfg(windows)]
fn powershell(script: &str) -> io::Result<Command> {
    let root =
        std::env::var_os("SystemRoot").ok_or_else(|| io::Error::other("Missing SystemRoot"))?;
    let powershell =
        std::path::PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut cmd = Command::new(powershell);
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    Ok(cmd)
}

#[cfg(windows)]
fn start_apple_usb() {
    // A Store app can supply the USB broker even without a standalone service.
    let result = powershell(START_SCRIPT).and_then(|mut cmd| cmd.status());
    if !matches!(result, Ok(status) if status.success()) {
        eprintln!("Open Apple Devices on Windows and leave it running.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn windows_uses_installed_service_or_store_app() {
        // Exercise the command as packaged without launching real services or apps in CI.
        let mocks = r"
            function Get-Service { if ($installed) { @{ Status = 'Stopped' } } }
            function Start-Service { Write-Output 'service-started' }
            function Get-StartApps { @{ AppID = 'AppleInc.AppleDevices_nzyj5cx40ttqa!App' } }
            function Start-Process { param($FilePath, $ArgumentList) Write-Output $ArgumentList }
        ";
        for (installed, expected) in [
            ("$true", "service-started"),
            (
                "$false",
                r"shell:AppsFolder\AppleInc.AppleDevices_nzyj5cx40ttqa!App",
            ),
        ] {
            let script = format!("$installed = {installed}\n{mocks}\n{START_SCRIPT}");
            let result = powershell(&script).unwrap().output().unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            assert!(String::from_utf8_lossy(&result.stdout).contains(expected));
        }
    }

    #[test]
    fn service_startup_retries_refused_connections_once_per_launch() {
        let mut attempts = 0;
        let mut launches = 0;
        let result = connect_with_recovery(
            || {
                attempts += 1;
                if attempts < 3 {
                    Err(io::ErrorKind::ConnectionRefused.into())
                } else {
                    Ok(42)
                }
            },
            || launches += 1,
            Duration::ZERO,
        );
        assert_eq!(result.unwrap(), 42);
        assert_eq!(launches, 1);
    }

    #[test]
    fn running_service_needs_no_startup() {
        connect_with_recovery(
            || Ok(()),
            || panic!("unexpected service startup"),
            Duration::ZERO,
        )
        .unwrap();
    }

    #[test]
    fn persistent_refusal_identifies_the_pc_endpoint() {
        let error = connect_with_recovery::<()>(
            || Err(io::ErrorKind::ConnectionRefused.into()),
            || {},
            Duration::ZERO,
        )
        .unwrap_err();
        assert!(error.to_string().contains("127.0.0.1:27015"));
        assert_eq!(error.kind(), io::ErrorKind::ConnectionRefused);
    }
}
