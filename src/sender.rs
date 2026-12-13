use crate::{
    pencil::{read_input, Sample},
    protocol::{Channel, PORT},
    usb,
};
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, TcpStream},
    thread,
    time::Duration,
};

trait Duplex: Read + Write + Send {
    fn duplicate(&self) -> io::Result<Box<dyn Duplex>>;
    fn close(&self);
}

impl Duplex for TcpStream {
    fn duplicate(&self) -> io::Result<Box<dyn Duplex>> {
        Ok(Box::new(self.try_clone()?))
    }
    fn close(&self) {
        let _ = self.shutdown(Shutdown::Both);
    }
}

#[cfg(unix)]
impl Duplex for std::os::unix::net::UnixStream {
    fn duplicate(&self) -> io::Result<Box<dyn Duplex>> {
        Ok(Box::new(self.try_clone()?))
    }
    fn close(&self) {
        let _ = self.shutdown(Shutdown::Both);
    }
}

pub struct Sender {
    video: Channel<Box<dyn Duplex>>,
    input: Option<thread::JoinHandle<()>>,
}

impl Drop for Sender {
    fn drop(&mut self) {
        self.video.stream.close();
        if let Some(worker) = self.input.take() {
            let _ = worker.join();
        }
    }
}

fn prompt(label: &str) -> io::Result<String> {
    print!("{label} ");
    io::stdout().flush()?;
    let mut value = String::new();
    io::stdin().read_line(&mut value)?;
    Ok(value.trim().to_owned())
}

impl Sender {
    pub fn connect<F: FnMut(Sample) + 'static>(
        make_handler: impl FnOnce() -> F + Send + 'static,
    ) -> io::Result<Self> {
        println!("Mirror • Share your primary display with your iPad");
        let address = prompt("Enter the iPad Wi-Fi address or type usb:")?;
        let usb_mode = address.eq_ignore_ascii_case("usb");
        #[cfg(windows)]
        if usb_mode {
            usb::prepare()?;
        }
        let code =
            prompt("Enter the iPad code to share this screen and allow Apple Pencil control:")?;
        if code.len() != 6 || !code.bytes().all(|c| c.is_ascii_digit()) {
            return Err(io::Error::other("Enter all six digits."));
        }
        let socket: Box<dyn Duplex> = if usb_mode {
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
        let reverse = socket.duplicate()?;
        let channel = Channel::pair(socket, code.parse().unwrap(), true).map_err(|e| {
            io::Error::other(format!("Check the current iPad code and reconnect ({e})."))
        })?;
        let (video, mut input) = channel.split(reverse);
        let worker = thread::spawn(move || {
            let _ = read_input(&mut input, make_handler());
            input.stream.close();
        });
        println!("Paired. Two-finger tap on iPad for Pen, Mouse or View. Press Ctrl+C to stop.");
        Ok(Self {
            video,
            input: Some(worker),
        })
    }

    pub fn send(&mut self, jpeg: Vec<u8>) -> io::Result<()> {
        self.video.send(jpeg)
    }
}

#[cfg(target_os = "macos")]
#[no_mangle]
pub extern "C" fn mirror_connect(post: extern "C" fn(Sample)) -> *mut Sender {
    match Sender::connect(move || move |sample| post(sample)) {
        Ok(sender) => Box::into_raw(Box::new(sender)),
        Err(error) => {
            eprintln!("{error}");
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// Consume one live sender on the same serial queue as mirror_send.
#[cfg(target_os = "macos")]
#[no_mangle]
pub unsafe extern "C" fn mirror_close(sender: *mut Sender) {
    drop(Box::from_raw(sender));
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
