//! `serial`: a serial port (a UART): the bytes a GPS module, a radio
//! receiver, a microcontroller or a USB-serial adapter sends and takes.
//!
//! - `serial.open(path, baud, options) -> Int?`: open a port
//!   (`/dev/ttyUSB0`, `/dev/serial0` on a Raspberry Pi,
//!   `/dev/cu.usbserial-...` on a Mac, `COM3` on Windows) at a speed, any
//!   speed the adapter takes (CRSF's 420000 too). The options are
//!   `{"parity": "none" | "even" | "odd", "stopBits": 1 | 2, "dataBits": 8}`.
//!   nil, with the reason on stderr, when it can't be opened.
//! - `serial.read(port) -> [Int]`: the bytes that came since the last read
//!   (none yet: an empty list); it doesn't wait.
//! - `serial.write(port, bytes) -> Bool`
//! - `serial.close(port)`
//! - `serial.ports() -> [String]`: the ports there are now.
//!
//! Unix (Linux, macOS, a Pi) sets the port up with termios, through libc;
//! a speed that isn't one of the standard ones goes through termios2 on
//! Linux and IOSSIOSPEED on macOS. Windows sets it up with the system's
//! `mode` command and reads it on a thread of its own.

use crate::value::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

thread_local! {
    static PORTS: RefCell<HashMap<i64, port::Port>> = RefCell::new(HashMap::new());
    static NEXT: Cell<i64> = const { Cell::new(1) };
}

fn int(v: Option<&V>) -> Option<i64> {
    match v {
        Some(V::Int(n)) => Some(*n),
        Some(V::Float(f)) => Some(*f as i64),
        _ => None,
    }
}

/// How a port's bytes are framed.
pub struct Framing {
    pub parity: char,
    pub stop_bits: u8,
    pub data_bits: u8,
}

fn framing(options: Option<&V>) -> Result<Framing, String> {
    let mut f = Framing { parity: 'n', stop_bits: 1, data_bits: 8 };
    let Some(o @ V::Rec(_)) = options else { return Ok(f) };
    match get_field_r(o, "parity") {
        Ok(V::Nil) => {}
        Ok(V::Str(p)) => {
            f.parity = match p.to_lowercase().as_str() {
                "none" => 'n',
                "even" => 'e',
                "odd" => 'o',
                other => return Err(format!("parity is \"none\", \"even\" or \"odd\", not \"{}\"", other)),
            }
        }
        _ => return Err("parity is \"none\", \"even\" or \"odd\"".into()),
    }
    if let Ok(v) = get_field_r(o, "stopBits") {
        if let Some(n) = int(Some(&v)) {
            if n != 1 && n != 2 {
                return Err(format!("stopBits is 1 or 2, not {}", n));
            }
            f.stop_bits = n as u8;
        }
    }
    if let Ok(v) = get_field_r(o, "dataBits") {
        if let Some(n) = int(Some(&v)) {
            if !(5..=8).contains(&n) {
                return Err(format!("dataBits is 5 to 8, not {}", n));
            }
            f.data_bits = n as u8;
        }
    }
    Ok(f)
}

pub fn call(name: &str, a: &[V]) -> Option<R> {
    Some(Ok(match name {
        "open" => {
            let path = a.first().map(show).unwrap_or_default();
            let baud = int(a.get(1)).unwrap_or(9600);
            let opened = if baud <= 0 { Err(format!("the speed is a number of bauds above 0, not {}", baud)) } else { framing(a.get(2)).and_then(|f| port::open(&path, baud as u32, &f)) };
            match opened {
                Ok(p) => {
                    let id = NEXT.with(|n| {
                        let id = n.get();
                        n.set(id + 1);
                        id
                    });
                    PORTS.with(|ports| ports.borrow_mut().insert(id, p));
                    V::Int(id)
                }
                Err(e) => {
                    write_err(&format!("serial.open {}: {}\n", path, e));
                    V::Nil
                }
            }
        }
        "read" => {
            let id = int(a.first()).unwrap_or(0);
            let bytes = PORTS.with(|ports| ports.borrow_mut().get_mut(&id).map(|p| p.read()).unwrap_or_default());
            list(bytes.into_iter().map(|b| V::Int(b as i64)).collect())
        }
        "write" => {
            let id = int(a.first()).unwrap_or(0);
            let bytes: Vec<u8> = match a.get(1) {
                Some(V::List(l)) => l.borrow().iter().map(|v| int(Some(v)).unwrap_or(0) as u8).collect(),
                _ => Vec::new(),
            };
            V::Bool(PORTS.with(|ports| ports.borrow_mut().get_mut(&id).map(|p| p.write(&bytes)).unwrap_or(false)))
        }
        "close" => {
            let id = int(a.first()).unwrap_or(0);
            PORTS.with(|ports| ports.borrow_mut().remove(&id));
            V::Nil
        }
        "ports" => list(port::list().into_iter().map(string).collect()),
        _ => return None,
    }))
}

#[cfg(unix)]
mod port {
    use super::Framing;
    use std::fs::{File, OpenOptions};
    use std::io::{ErrorKind, Read, Write};
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::AsRawFd;

    pub struct Port {
        file: File,
    }

    fn os_error() -> String {
        std::io::Error::last_os_error().to_string()
    }

    /// The termios code of a standard speed.
    fn standard(baud: u32) -> Option<libc::speed_t> {
        Some(match baud {
            1200 => libc::B1200,
            2400 => libc::B2400,
            4800 => libc::B4800,
            9600 => libc::B9600,
            19200 => libc::B19200,
            38400 => libc::B38400,
            57600 => libc::B57600,
            115200 => libc::B115200,
            230400 => libc::B230400,
            _ => return None,
        })
    }

    pub fn open(path: &str, baud: u32, f: &Framing) -> Result<Port, String> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
            .open(path)
            .map_err(|e| e.to_string())?;
        let fd = file.as_raw_fd();
        // SAFETY: fd is an open file of ours, and t is a termios the system fills.
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(fd, &mut t) != 0 {
                return Err(format!("it isn't a serial port ({})", os_error()));
            }
            libc::cfmakeraw(&mut t);
            t.c_cflag |= libc::CLOCAL | libc::CREAD;
            t.c_cflag &= !(libc::CSIZE | libc::PARENB | libc::PARODD | libc::CSTOPB | libc::CRTSCTS);
            t.c_cflag |= match f.data_bits {
                5 => libc::CS5,
                6 => libc::CS6,
                7 => libc::CS7,
                _ => libc::CS8,
            };
            match f.parity {
                'e' => t.c_cflag |= libc::PARENB,
                'o' => t.c_cflag |= libc::PARENB | libc::PARODD,
                _ => {}
            }
            if f.stop_bits == 2 {
                t.c_cflag |= libc::CSTOPB;
            }
            t.c_cc[libc::VMIN] = 0;
            t.c_cc[libc::VTIME] = 0;
            let code = standard(baud);
            let speed = code.unwrap_or(libc::B9600);
            libc::cfsetispeed(&mut t, speed);
            libc::cfsetospeed(&mut t, speed);
            if libc::tcsetattr(fd, libc::TCSANOW, &t) != 0 {
                return Err(format!("its settings can't be set ({})", os_error()));
            }
            if code.is_none() {
                custom_speed(fd, baud)?;
            }
            libc::tcflush(fd, libc::TCIOFLUSH);
        }
        Ok(Port { file })
    }

    /// A speed that isn't a standard one (CRSF's 420000, SBUS's 100000).
    #[cfg(any(target_os = "linux", target_os = "android"))]
    unsafe fn custom_speed(fd: i32, baud: u32) -> Result<(), String> {
        let mut t: libc::termios2 = std::mem::zeroed();
        if libc::ioctl(fd, libc::TCGETS2, &mut t) != 0 {
            return Err(format!("its speed can't be read ({})", os_error()));
        }
        t.c_cflag &= !libc::CBAUD;
        t.c_cflag |= libc::BOTHER;
        t.c_ispeed = baud;
        t.c_ospeed = baud;
        if libc::ioctl(fd, libc::TCSETS2, &t) != 0 {
            return Err(format!("it doesn't take {} baud ({})", baud, os_error()));
        }
        Ok(())
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    unsafe fn custom_speed(fd: i32, baud: u32) -> Result<(), String> {
        // IOSSIOSPEED: _IOW('T', 2, speed_t).
        const IOSSIOSPEED: libc::c_ulong = 0x8008_5402;
        let speed: libc::speed_t = baud as libc::speed_t;
        if libc::ioctl(fd, IOSSIOSPEED, &speed) != 0 {
            return Err(format!("it doesn't take {} baud ({})", baud, os_error()));
        }
        Ok(())
    }

    #[cfg(not(any(target_os = "linux", target_os = "android", target_os = "macos", target_os = "ios")))]
    unsafe fn custom_speed(_fd: i32, baud: u32) -> Result<(), String> {
        Err(format!("{} baud isn't a standard speed, and this system has no way to set others yet", baud))
    }

    impl Port {
        pub fn read(&mut self) -> Vec<u8> {
            let mut out = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                match self.file.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => out.extend_from_slice(&buf[..n]),
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            out
        }

        pub fn write(&mut self, bytes: &[u8]) -> bool {
            let mut rest = bytes;
            let mut tries = 0;
            while !rest.is_empty() {
                match self.file.write(rest) {
                    Ok(n) => rest = &rest[n..],
                    Err(e) if e.kind() == ErrorKind::WouldBlock && tries < 1000 => {
                        tries += 1;
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(_) => return false,
                }
            }
            true
        }
    }

    pub fn list() -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir("/dev")
            .map(|d| {
                d.filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| {
                        ["ttyUSB", "ttyACM", "ttyAMA", "ttyS0", "serial", "cu.", "ttyTHS"].iter().any(|p| n.starts_with(p))
                            && !n.starts_with("cu.Bluetooth")
                            && !n.contains("debug-console")
                    })
                    .map(|n| format!("/dev/{}", n))
                    .collect()
            })
            .unwrap_or_default();
        out.sort();
        out
    }
}

#[cfg(windows)]
mod port {
    use super::Framing;
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};

    pub struct Port {
        file: std::fs::File,
        came: Arc<Mutex<Vec<u8>>>,
    }

    pub fn open(path: &str, baud: u32, f: &Framing) -> Result<Port, String> {
        let name = path.trim_start_matches(r"\\.\").trim_end_matches(':').to_uppercase();
        if !name.starts_with("COM") {
            return Err("a port on Windows is named COM1, COM2, ...".into());
        }
        let parity = f.parity;
        let set = std::process::Command::new("mode")
            .arg(format!("{}:", name))
            .arg(format!("BAUD={}", baud))
            .arg(format!("PARITY={}", parity))
            .arg(format!("DATA={}", f.data_bits))
            .arg(format!("STOP={}", f.stop_bits))
            .arg("TO=OFF")
            .output()
            .map_err(|e| e.to_string())?;
        if !set.status.success() {
            return Err(format!("its settings can't be set: {}", String::from_utf8_lossy(&set.stdout).trim()));
        }
        let file = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\{}", name)).map_err(|e| e.to_string())?;
        let came = Arc::new(Mutex::new(Vec::new()));
        let mut reader = file.try_clone().map_err(|e| e.to_string())?;
        let into = came.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = reader.read(&mut buf) {
                if n > 0 {
                    into.lock().unwrap().extend_from_slice(&buf[..n]);
                }
            }
        });
        Ok(Port { file, came })
    }

    impl Port {
        pub fn read(&mut self) -> Vec<u8> {
            std::mem::take(&mut *self.came.lock().unwrap())
        }

        pub fn write(&mut self, bytes: &[u8]) -> bool {
            self.file.write_all(bytes).and_then(|_| self.file.flush()).is_ok()
        }
    }

    pub fn list() -> Vec<String> {
        (1..=32).map(|n| format!("COM{}", n)).filter(|n| std::fs::OpenOptions::new().read(true).open(format!(r"\\.\{}", n)).is_ok()).collect()
    }
}

#[cfg(not(any(unix, windows)))]
mod port {
    use super::Framing;

    pub struct Port;

    pub fn open(_path: &str, _baud: u32, _f: &Framing) -> Result<Port, String> {
        Err("there are no serial ports here".into())
    }

    impl Port {
        pub fn read(&mut self) -> Vec<u8> {
            Vec::new()
        }

        pub fn write(&mut self, _bytes: &[u8]) -> bool {
            false
        }
    }

    pub fn list() -> Vec<String> {
        Vec::new()
    }
}
