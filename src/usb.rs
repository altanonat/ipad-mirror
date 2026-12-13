use crate::protocol::PORT;
use plist::{Dictionary, Value};
use std::{
    io::{self, Read, Write},
    time::Duration,
};

#[cfg(unix)]
type Service = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Service = std::net::TcpStream;

fn service() -> io::Result<Service> {
    #[cfg(unix)]
    let socket = Service::connect("/var/run/usbmuxd")?;
    #[cfg(windows)]
    let socket = crate::windows_usb::open()?;
    let timeout = Some(Duration::from_secs(5));
    socket.set_read_timeout(timeout)?;
    socket.set_write_timeout(timeout)?;
    Ok(socket)
}

#[cfg(all(test, target_os = "macos"))]
#[test]
#[ignore = "requires the Apple USB device service"]
fn list_local_devices() {
    let reply = request(&mut service().unwrap(), "ListDevices", None).unwrap();
    let devices = reply
        .as_dictionary()
        .unwrap()
        .get("DeviceList")
        .unwrap()
        .as_array()
        .unwrap();
    println!(
        "Connected USB mobile devices: {}",
        devices.iter().filter_map(usb_id).count()
    );
}

fn request(
    socket: &mut (impl Read + Write),
    action: &str,
    device: Option<u64>,
) -> io::Result<Value> {
    let mut body = Dictionary::new();
    body.insert("MessageType".into(), action.into());
    body.insert("ProgName".into(), "Mirror".into());
    body.insert("ClientVersionString".into(), "Mirror 1.0".into());
    body.insert("kLibUSBMuxVersion".into(), 3u64.into());
    if let Some(id) = device {
        body.insert("DeviceID".into(), id.into());
        body.insert("PortNumber".into(), u64::from(PORT.to_be()).into());
    }
    let mut xml = Vec::new();
    Value::Dictionary(body)
        .to_writer_xml(&mut xml)
        .map_err(io::Error::other)?;
    // usbmuxd plist packet: length including header, version, type, transaction ID.
    for field in [16 + xml.len() as u32, 1, 8, 1] {
        socket.write_all(&field.to_le_bytes())?;
    }
    socket.write_all(&xml)?;
    let mut header = [0; 16];
    socket.read_exact(&mut header)?;
    let size = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
    if !(17..=1024 * 1024).contains(&size) || header[4..] != [1, 0, 0, 0, 8, 0, 0, 0, 1, 0, 0, 0] {
        return Err(io::Error::other("Invalid Apple device service response"));
    }
    let mut response = vec![0; size - 16];
    socket.read_exact(&mut response)?;
    Value::from_reader(io::Cursor::new(response)).map_err(io::Error::other)
}

fn usb_id(item: &Value) -> Option<u64> {
    let entry = item.as_dictionary()?;
    let props = entry.get("Properties")?.as_dictionary()?;
    if props.get("ConnectionType")?.as_string()? != "USB" {
        return None;
    }
    entry.get("DeviceID")?.as_unsigned_integer()
}

fn discover() -> io::Result<Option<u64>> {
    let mut listing = service()?;
    let reply = request(&mut listing, "ListDevices", None).map_err(|e| {
        io::Error::other(format!(
            "Apple USB service did not return a device list ({e})."
        ))
    })?;
    let list = reply
        .as_dictionary()
        .and_then(|v| v.get("DeviceList"))
        .and_then(Value::as_array)
        .ok_or_else(|| io::Error::other("The Apple device service could not list devices"))?;
    let mut devices = list.iter().filter_map(usb_id);
    let id = devices.next();
    if devices.next().is_some() {
        return Err(io::Error::other(
            "Connect just the iPad and unplug other Apple mobile devices.",
        ));
    }
    Ok(id)
}

#[cfg(windows)]
pub fn prepare() -> io::Result<()> {
    if discover()?.is_some() {
        println!("Apple USB service ready. Found a connected Apple device.");
    } else {
        println!("Apple USB service ready. Connect the iPad with a data cable, unlock it and tap Trust before entering the code.");
    }
    Ok(())
}

pub fn connect() -> io::Result<Service> {
    // Trust prompts and cable reconnects can change the device ID during code entry.
    let id = discover()?.ok_or_else(|| io::Error::other(
        "Apple USB service is running but cannot see a USB device. Check the data cable, unlock the iPad and tap Trust."
    ))?;
    let mut socket = service()?;
    let result = request(&mut socket, "Connect", Some(id))?;
    let status = result
        .as_dictionary()
        .and_then(|v| v.get("Number"))
        .and_then(Value::as_unsigned_integer);
    match status {
        Some(0) => Ok(socket),
        Some(2) => Err(io::Error::other("The USB device disconnected. Reconnect the cable and try again.")),
        Some(3) => Err(io::Error::other("The device refused the USB tunnel. Open Mirror on the iPad, select USB cable and keep it in the foreground.")),
        Some(code) => Err(io::Error::other(format!("Apple USB service returned connection error {code}."))),
        None => Err(io::Error::other("Missing result from the Apple USB service.")),
    }
}
