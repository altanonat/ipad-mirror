use crate::{
    protocol::{Channel, PORT},
    usb,
};
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpStream},
    time::Duration,
};

trait Duplex: Read + Write {}
impl<T: Read + Write> Duplex for T {}

pub struct Sender(Channel<Box<dyn Duplex>>);

fn prompt(label: &str) -> io::Result<String> {
    print!("{label} ");
    io::stdout().flush()?;
    let mut value = String::new();
    io::stdin().read_line(&mut value)?;
    Ok(value.trim().to_owned())
}

impl Sender {
    pub fn connect() -> io::Result<Self> {
        println!("Mirror • Share your primary display with your iPad");
        let address = prompt("Enter the iPad Wi-Fi address or type usb:")?;
        let code = prompt("Six-digit pairing code on iPad:")?;
        if code.len() != 6 || !code.bytes().all(|c| c.is_ascii_digit()) {
            return Err(io::Error::other("Enter all six digits."));
        }
        let socket: Box<dyn Duplex> = if address.eq_ignore_ascii_case("usb") {
            Box::new(usb::connect()?)
        } else {
            let ip = address
                .parse::<Ipv4Addr>()
                .map_err(|_| io::Error::other("Enter an IPv4 address or usb."))?;
            let timeout = Duration::from_secs(5);
            let stream = TcpStream::connect_timeout(&(ip, PORT).into(), timeout)?;
            stream.set_nodelay(true)?;
            stream.set_read_timeout(Some(timeout))?;
            stream.set_write_timeout(Some(timeout))?;
            Box::new(stream)
        };
        let channel = Channel::pair(socket, code.parse().unwrap(), true).map_err(|e| {
            io::Error::other(format!("Check the current iPad code and reconnect ({e})."))
        })?;
        println!("Paired. Sharing your screen. Press Ctrl+C to stop.");
        Ok(Self(channel))
    }

    pub fn send(&mut self, jpeg: Vec<u8>) -> io::Result<()> {
        self.0.send(jpeg)
    }
}

#[cfg(target_os = "macos")]
#[no_mangle]
pub extern "C" fn mirror_connect() -> *mut Sender {
    match Sender::connect() {
        Ok(sender) => Box::into_raw(Box::new(sender)),
        Err(error) => {
            eprintln!("{error}");
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// Call on a single serial queue with a live sender and a readable JPEG buffer.
#[cfg(target_os = "macos")]
#[no_mangle]
pub unsafe extern "C" fn mirror_send(sender: *mut Sender, bytes: *const u8, size: usize) -> bool {
    (*sender)
        .send(std::slice::from_raw_parts(bytes, size).to_vec())
        .is_ok()
}
