use crate::{
    pencil::Sample,
    protocol::{Channel, PORT},
};
use std::sync::mpsc::{sync_channel, RecvTimeoutError, SyncSender};
use std::{
    io::ErrorKind,
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    thread,
    time::Duration,
};

pub struct Receiver {
    stopped: AtomicBool,
    client: Mutex<Option<TcpStream>>,
    input: Mutex<Option<SyncSender<Sample>>>,
}

#[no_mangle]
pub extern "C" fn mirror_create() -> *mut Receiver {
    Box::into_raw(Box::new(Receiver {
        stopped: AtomicBool::new(false),
        client: Mutex::new(None),
        input: Mutex::new(None),
    }))
}

type Display = extern "C" fn(*const Receiver, *const u8, usize);

// Swift holds the handle until the serial worker returns. Frame bytes are borrowed
// only during display(), which also provides backpressure when decoding is slow.
#[no_mangle]
pub unsafe extern "C" fn mirror_run(
    handle: *const Receiver,
    code: u32,
    usb: bool,
    display: Display,
) -> i32 {
    let receiver = &*handle;
    let ip = if usb {
        Ipv4Addr::LOCALHOST
    } else {
        Ipv4Addr::UNSPECIFIED
    };
    let Ok(listener) = TcpListener::bind((ip, PORT)) else {
        return -1;
    };
    if listener.set_nonblocking(true).is_err() {
        return -1;
    }
    while !receiver.stopped.load(Ordering::Acquire) {
        let stream = match listener.accept() {
            Ok((socket, _)) => socket,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(80));
                continue;
            }
            Err(_) => return -1,
        };
        drop(listener);
        let timeout = Some(Duration::from_secs(6));
        if stream.set_nonblocking(false).is_err()
            || stream.set_read_timeout(timeout).is_err()
            || stream.set_write_timeout(timeout).is_err()
        {
            return -1;
        }
        let Ok(control) = stream.try_clone() else {
            return -1;
        };
        *receiver.client.lock().unwrap() = Some(control);
        if receiver.stopped.load(Ordering::Acquire) {
            return 0;
        }
        let _ = stream.set_nodelay(true);
        let Ok(reverse) = stream.try_clone() else {
            return -1;
        };
        let Ok(session) = Channel::pair(stream, code, false) else {
            return -2;
        };
        let (mut video, mut input) = session.split(reverse);
        let (tx, rx) = sync_channel::<Sample>(256);
        *receiver.input.lock().unwrap() = Some(tx);
        let writer = thread::spawn(move || {
            loop {
                let packet = match rx.recv_timeout(Duration::from_millis(500)) {
                    Ok(sample) => sample.encode(),
                    Err(RecvTimeoutError::Timeout) => vec![0],
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                if input.send(packet).is_err() {
                    break;
                }
            }
            let _ = input.stream.shutdown(Shutdown::Both);
        });
        while !receiver.stopped.load(Ordering::Acquire) {
            let Ok(bytes) = video.frame() else { break };
            display(handle, bytes.as_ptr(), bytes.len());
        }
        receiver.input.lock().unwrap().take();
        let _ = video.stream.shutdown(Shutdown::Both);
        let _ = writer.join();
        return 1;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn mirror_pencil(handle: *const Receiver, sample: Sample) {
    let receiver = &*handle;
    if let Some(queue) = receiver.input.lock().unwrap().as_ref() {
        // Never block the UI or silently lose a pen-up on a stalled network.
        if queue.try_send(sample).is_err() {
            mirror_stop(handle);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn mirror_stop(handle: *const Receiver) {
    let receiver = &*handle;
    receiver.stopped.store(true, Ordering::Release);
    if let Some(stream) = receiver.client.lock().unwrap().as_ref() {
        let _ = stream.shutdown(Shutdown::Both);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mirror_destroy(handle: *mut Receiver) {
    drop(Box::from_raw(handle));
}
