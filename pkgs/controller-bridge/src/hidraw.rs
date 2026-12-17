use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::uhid::{UHID_FEATURE_REPORT, UHID_INPUT_REPORT, UHID_OUTPUT_REPORT};

pub const VALVE_VID: u32 = 0x28de;
pub const HID_MAX_DESCRIPTOR_SIZE: usize = 4096;
pub const HID_MAX_BUFFER_SIZE: usize = 4096;

// Linux asm-generic/ioctl.h encoding (identical on x86_64 and aarch64)
const IOC_NONE: u32 = 0;
const IOC_WRITE: u32 = 1;
const IOC_READ: u32 = 2;

const fn ioc(dir: u32, ty: u8, nr: u8, size: usize) -> libc::Ioctl {
    (((dir) << 30) | ((ty as u32) << 8) | (nr as u32) | ((size as u32) << 16)) as libc::Ioctl
}

const fn ior(ty: u8, nr: u8, size: usize) -> libc::Ioctl {
    ioc(IOC_READ, ty, nr, size)
}

const fn iow(ty: u8, nr: u8, size: usize) -> libc::Ioctl {
    ioc(IOC_WRITE, ty, nr, size)
}

const fn iowr(ty: u8, nr: u8, size: usize) -> libc::Ioctl {
    ioc(IOC_READ | IOC_WRITE, ty, nr, size)
}

#[repr(C)]
struct HidrawReportDescriptor {
    size: u32,
    value: [u8; HID_MAX_DESCRIPTOR_SIZE],
}

#[repr(C)]
struct HidrawDevInfo {
    bustype: u32,
    vendor: i16,
    product: i16,
}

const HIDIOCGRDESCSIZE: libc::Ioctl = ior(b'H', 0x01, std::mem::size_of::<libc::c_int>());
const HIDIOCGRDESC: libc::Ioctl = ior(b'H', 0x02, std::mem::size_of::<HidrawReportDescriptor>());
const HIDIOCGRAWINFO: libc::Ioctl = ior(b'H', 0x03, std::mem::size_of::<HidrawDevInfo>());
const EVIOCGRAB: libc::Ioctl = iow(b'E', 0x90, std::mem::size_of::<libc::c_int>());

const fn hidiocgrawname(len: usize) -> libc::Ioctl {
    ior(b'H', 0x04, len)
}

const fn hidiocsfeature(len: usize) -> libc::Ioctl {
    iowr(b'H', 0x06, len)
}

const fn hidiocgfeature(len: usize) -> libc::Ioctl {
    iowr(b'H', 0x07, len)
}

const fn hidiocsinput(len: usize) -> libc::Ioctl {
    iowr(b'H', 0x09, len)
}

const fn hidiocginput(len: usize) -> libc::Ioctl {
    iowr(b'H', 0x0a, len)
}

const fn hidiocsoutput(len: usize) -> libc::Ioctl {
    iowr(b'H', 0x0b, len)
}

const fn hidiocgoutput(len: usize) -> libc::Ioctl {
    iowr(b'H', 0x0c, len)
}

#[derive(Debug, Clone)]
pub struct HidrawInfo {
    pub bus: u16,
    pub vid: u32,
    pub pid: u32,
    pub name: String,
    pub descriptor: Vec<u8>,
}

/// Auto-discover `/dev/hidraw*` devices matching `target_vid` via sysfs `HID_ID`.
pub fn discover_valve_hidraw() -> Result<PathBuf> {
    let mut matches = discover_hidraw_by_vid(VALVE_VID)?;
    if matches.is_empty() {
        bail!("no /dev/hidraw* device found with Valve VID 0x{VALVE_VID:04x}");
    }
    matches.sort();
    if matches.len() > 1 {
        eprintln!(
            "[client] found multiple Valve hidraw devices: {:?}; selecting {} (use --device to override)",
            matches,
            matches[0].display()
        );
    }
    Ok(matches.remove(0))
}

pub fn discover_hidraw_by_vid(target_vid: u32) -> Result<Vec<PathBuf>> {
    let sys_hidraw = Path::new("/sys/class/hidraw");
    let entries = fs::read_dir(sys_hidraw)
        .with_context(|| format!("failed to read {}", sys_hidraw.display()))?;

    let mut found = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let uevent_path = entry.path().join("device/uevent");
        let Ok(contents) = fs::read_to_string(&uevent_path) else {
            continue;
        };
        if uevent_matches_vid(&contents, target_vid) {
            found.push(Path::new("/dev").join(name));
        }
    }
    Ok(found)
}

fn uevent_matches_vid(uevent: &str, target_vid: u32) -> bool {
    for line in uevent.lines() {
        if let Some(hid_id) = line.strip_prefix("HID_ID=") {
            // Format: BBBB:VVVVVVVV:PPPPPPPP (hex)
            let mut parts = hid_id.split(':');
            let _bus = parts.next();
            if let Some(vid_hex) = parts.next() {
                if let Ok(vid) = u32::from_str_radix(vid_hex.trim(), 16) {
                    if vid == target_vid {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Open `/dev/hidrawX` read/write.
pub fn open_hidraw(path: &Path) -> Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .with_context(|| format!("failed to open {}", path.display()))
}

/// Query descriptor, bus, VID, PID, and name via hidraw ioctls.
pub fn query_info(file: &File) -> Result<HidrawInfo> {
    let fd = file.as_raw_fd();

    // 1. Report descriptor size & bytes
    let mut desc_size: libc::c_int = 0;
    let ret = unsafe { libc::ioctl(fd, HIDIOCGRDESCSIZE, &mut desc_size) };
    if ret < 0 {
        return Err(io::Error::last_os_error()).context("HIDIOCGRDESCSIZE failed");
    }
    if desc_size <= 0 || (desc_size as usize) > HID_MAX_DESCRIPTOR_SIZE {
        bail!("invalid report descriptor size: {desc_size}");
    }

    let mut raw_desc = HidrawReportDescriptor {
        size: desc_size as u32,
        value: [0u8; HID_MAX_DESCRIPTOR_SIZE],
    };
    let ret = unsafe { libc::ioctl(fd, HIDIOCGRDESC, &mut raw_desc) };
    if ret < 0 {
        return Err(io::Error::last_os_error()).context("HIDIOCGRDESC failed");
    }
    let descriptor = raw_desc.value[..raw_desc.size as usize].to_vec();

    // 2. Raw device info (bus, VID, PID)
    let mut info = HidrawDevInfo {
        bustype: 0,
        vendor: 0,
        product: 0,
    };
    let ret = unsafe { libc::ioctl(fd, HIDIOCGRAWINFO, &mut info) };
    if ret < 0 {
        return Err(io::Error::last_os_error()).context("HIDIOCGRAWINFO failed");
    }

    // 3. Device name
    let mut name_buf = [0u8; 128];
    let ret = unsafe { libc::ioctl(fd, hidiocgrawname(name_buf.len()), name_buf.as_mut_ptr()) };
    let name = if ret > 0 {
        let len = (ret as usize).min(name_buf.len());
        let nul_pos = name_buf[..len].iter().position(|&b| b == 0).unwrap_or(len);
        String::from_utf8_lossy(&name_buf[..nul_pos]).into_owned()
    } else {
        "Steam Controller".to_string()
    };

    Ok(HidrawInfo {
        bus: info.bustype as u16,
        vid: (info.vendor as u16) as u32,
        pid: (info.product as u16) as u32,
        name,
        descriptor,
    })
}

/// Grab all child `/dev/input/event*` devices associated with `hidraw_path` using `EVIOCGRAB`
/// to suppress Steam Controller lizard mode (mouse/keyboard emulation) on the client laptop.
///
/// The returned `File` handles MUST be kept alive for the duration of the session; dropping
/// them releases the grab automatically.
pub fn grab_child_evdev(hidraw_path: &Path) -> Vec<File> {
    let Some(hidraw_name) = hidraw_path.file_name().and_then(|s| s.to_str()) else {
        return Vec::new();
    };

    let input_dir = PathBuf::from(format!("/sys/class/hidraw/{hidraw_name}/device/input"));
    let event_paths = collect_event_nodes(&input_dir);
    let mut grabbed = Vec::new();

    for ev_path in event_paths {
        match OpenOptions::new().read(true).open(&ev_path) {
            Ok(file) => {
                let grab: libc::c_int = 1;
                let ret = unsafe { libc::ioctl(file.as_raw_fd(), EVIOCGRAB, grab) };
                if ret < 0 {
                    let err = io::Error::last_os_error();
                    eprintln!(
                        "[client] warning: EVIOCGRAB failed on {}: {err}",
                        ev_path.display()
                    );
                } else {
                    eprintln!(
                        "[client] grabbed {} (lizard mode suppressed)",
                        ev_path.display()
                    );
                    grabbed.push(file);
                }
            }
            Err(err) => {
                eprintln!(
                    "[client] warning: could not open {} for EVIOCGRAB: {err}",
                    ev_path.display()
                );
            }
        }
    }

    grabbed
}

/// Traverse `/sys/class/hidraw/hidrawX/device/input/input*/event*` (and direct `event*`
/// children as fallback) to find all `/dev/input/event*` paths.
fn collect_event_nodes(input_dir: &Path) -> Vec<PathBuf> {
    let mut nodes = Vec::new();
    let Ok(entries) = fs::read_dir(input_dir) else {
        return nodes;
    };

    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with("event") {
            nodes.push(Path::new("/dev/input").join(&name));
        } else if name_str.starts_with("input") {
            if let Ok(sub_entries) = fs::read_dir(entry.path()) {
                for sub in sub_entries.flatten() {
                    let sub_name = sub.file_name();
                    if sub_name.to_string_lossy().starts_with("event") {
                        nodes.push(Path::new("/dev/input").join(&sub_name));
                    }
                }
            }
        }
    }
    nodes.sort();
    nodes.dedup();
    nodes
}

/// Perform a `HIDIOCGFEATURE` / `HIDIOCGINPUT` / `HIDIOCGOUTPUT` ioctl.
/// Returns `Ok(data)` on success or `Err(errno)` on OS error.
pub fn get_report(file: &File, rnum: u8, rtype: u8) -> std::result::Result<Vec<u8>, u32> {
    let mut buf = vec![0u8; HID_MAX_BUFFER_SIZE];
    buf[0] = rnum;

    let req = match rtype {
        UHID_FEATURE_REPORT => hidiocgfeature(buf.len()),
        UHID_INPUT_REPORT => hidiocginput(buf.len()),
        UHID_OUTPUT_REPORT => hidiocgoutput(buf.len()),
        _ => return Err(libc::EINVAL as u32),
    };

    let ret = unsafe { libc::ioctl(file.as_raw_fd(), req, buf.as_mut_ptr()) };
    if ret < 0 {
        let errno = io::Error::last_os_error()
            .raw_os_error()
            .unwrap_or(libc::EIO);
        Err(errno as u32)
    } else {
        buf.truncate(ret as usize);
        Ok(buf)
    }
}

/// Perform a `HIDIOCSFEATURE` / `HIDIOCSINPUT` / `HIDIOCSOUTPUT` ioctl.
/// Returns `0` on success or positive Linux `errno` on failure.
pub fn set_report(file: &File, rnum: u8, rtype: u8, data: &[u8]) -> u32 {
    // hidraw ioctls expect byte 0 to be the report ID (rnum).
    let mut buf = Vec::with_capacity(data.len() + 1);
    if data.first() == Some(&rnum) {
        buf.extend_from_slice(data);
    } else {
        buf.push(rnum);
        buf.extend_from_slice(data);
    }

    if buf.len() > HID_MAX_BUFFER_SIZE {
        return libc::EINVAL as u32;
    }

    let req = match rtype {
        UHID_FEATURE_REPORT => hidiocsfeature(buf.len()),
        UHID_INPUT_REPORT => hidiocsinput(buf.len()),
        UHID_OUTPUT_REPORT => hidiocsoutput(buf.len()),
        _ => return libc::EINVAL as u32,
    };

    let ret = unsafe { libc::ioctl(file.as_raw_fd(), req, buf.as_ptr()) };
    if ret < 0 {
        io::Error::last_os_error()
            .raw_os_error()
            .unwrap_or(libc::EIO) as u32
    } else {
        0
    }
}

/// Poll `/dev/hidrawX` for up to `timeout_ms` milliseconds and read one raw HID input report.
/// Returns `Ok(None)` on timeout, `Ok(Some(0))` on EOF, or `Err` on device disconnect/error.
pub fn read_input_report_timeout(
    file: &mut File,
    buf: &mut [u8],
    timeout_ms: i32,
) -> io::Result<Option<usize>> {
    let mut pfd = libc::pollfd {
        fd: file.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let ret = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
    if ret < 0 {
        let err = io::Error::last_os_error();
        if err.kind() == io::ErrorKind::Interrupted {
            return Ok(None);
        }
        return Err(err);
    }
    if ret == 0 {
        return Ok(None);
    }
    if (pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0
        && (pfd.revents & libc::POLLIN) == 0
    {
        return Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "hidraw device disconnected",
        ));
    }
    file.read(buf).map(Some)
}

/// Write one raw HID output report to `/dev/hidrawX`.
pub fn write_output_report(file: &mut File, data: &[u8]) -> io::Result<()> {
    file.write_all(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_uevent_hid_id() {
        let sample = "\
DRIVER=hid-generic
HID_ID=0005:000028DE:00001106
HID_NAME=Steam Controller
HID_PHYS=aa:bb:cc:dd:ee:ff
";
        assert!(uevent_matches_vid(sample, VALVE_VID));
        assert!(!uevent_matches_vid(sample, 0x045e));
    }

    #[test]
    fn ioctl_numbers_match_linux_headers() {
        // Known Linux asm-generic/ioctl.h values:
        // HIDIOCGRDESCSIZE = _IOR('H', 0x01, int) = 0x80044801
        assert_eq!(HIDIOCGRDESCSIZE as u32, 0x8004_4801);
        // HIDIOCGRAWINFO = _IOR('H', 0x03, struct hidraw_devinfo [8B]) = 0x80084803
        assert_eq!(HIDIOCGRAWINFO as u32, 0x8008_4803);
        // EVIOCGRAB = _IOW('E', 0x90, int) = 0x40044590
        assert_eq!(EVIOCGRAB as u32, 0x4004_4590);
        // Silence unused constant warning on IOC_NONE while keeping full ioctl helpers
        assert_eq!(IOC_NONE, 0);
    }
}
