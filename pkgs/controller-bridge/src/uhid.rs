use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::mem::{size_of, zeroed};
use std::os::fd::AsRawFd;

use anyhow::{ensure, Context, Result};

pub const UHID_DATA_MAX: usize = 4096;

// enum uhid_event_type (linux/uhid.h)
pub const UHID_DESTROY: u32 = 1;
pub const UHID_START: u32 = 2;
pub const UHID_STOP: u32 = 3;
pub const UHID_OPEN: u32 = 4;
pub const UHID_CLOSE: u32 = 5;
pub const UHID_OUTPUT: u32 = 6;
pub const UHID_GET_REPORT: u32 = 9;
pub const UHID_GET_REPORT_REPLY: u32 = 10;
pub const UHID_CREATE2: u32 = 11;
pub const UHID_INPUT2: u32 = 12;
pub const UHID_SET_REPORT: u32 = 13;
pub const UHID_SET_REPORT_REPLY: u32 = 14;

// enum uhid_report_type (linux/uhid.h)
pub const UHID_FEATURE_REPORT: u8 = 0;
pub const UHID_OUTPUT_REPORT: u8 = 1;
pub const UHID_INPUT_REPORT: u8 = 2;

#[repr(C, packed)]
#[derive(Copy, Clone)]
pub struct UhidCreate2Req {
    pub name: [u8; 128],
    pub phys: [u8; 64],
    pub uniq: [u8; 64],
    pub rd_size: u16,
    pub bus: u16,
    pub vendor: u32,
    pub product: u32,
    pub version: u32,
    pub country: u32,
    pub rd_data: [u8; UHID_DATA_MAX],
}

#[repr(C, packed)]
#[derive(Copy, Clone)]
pub struct UhidStartReq {
    pub dev_flags: u64,
}

#[repr(C, packed)]
#[derive(Copy, Clone)]
pub struct UhidInput2Req {
    pub size: u16,
    pub data: [u8; UHID_DATA_MAX],
}

#[repr(C, packed)]
#[derive(Copy, Clone)]
pub struct UhidOutputReq {
    pub data: [u8; UHID_DATA_MAX],
    pub size: u16,
    pub rtype: u8,
}

#[repr(C, packed)]
#[derive(Copy, Clone)]
pub struct UhidGetReportReq {
    pub id: u32,
    pub rnum: u8,
    pub rtype: u8,
}

#[repr(C, packed)]
#[derive(Copy, Clone)]
pub struct UhidGetReportReplyReq {
    pub id: u32,
    pub err: u16,
    pub size: u16,
    pub data: [u8; UHID_DATA_MAX],
}

#[repr(C, packed)]
#[derive(Copy, Clone)]
pub struct UhidSetReportReq {
    pub id: u32,
    pub rnum: u8,
    pub rtype: u8,
    pub size: u16,
    pub data: [u8; UHID_DATA_MAX],
}

#[repr(C, packed)]
#[derive(Copy, Clone)]
pub struct UhidSetReportReplyReq {
    pub id: u32,
    pub err: u16,
}

#[repr(C, packed)]
#[derive(Copy, Clone)]
pub union UhidEventUnion {
    pub create2: UhidCreate2Req,
    pub start: UhidStartReq,
    pub input2: UhidInput2Req,
    pub output: UhidOutputReq,
    pub get_report: UhidGetReportReq,
    pub get_report_reply: UhidGetReportReplyReq,
    pub set_report: UhidSetReportReq,
    pub set_report_reply: UhidSetReportReplyReq,
}

#[repr(C, packed)]
#[derive(Copy, Clone)]
pub struct UhidEvent {
    pub event_type: u32,
    pub u: UhidEventUnion,
}

impl UhidEvent {
    fn zeroed(event_type: u32) -> Self {
        let mut ev: Self = unsafe { zeroed() };
        ev.event_type = event_type;
        ev
    }

    fn as_bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts((self as *const Self).cast::<u8>(), size_of::<Self>()) }
    }

    fn as_bytes_mut(&mut self) -> &mut [u8] {
        unsafe {
            std::slice::from_raw_parts_mut((self as *mut Self).cast::<u8>(), size_of::<Self>())
        }
    }
}

/// Safe representation of events read from `/dev/uhid`.
#[derive(Debug)]
pub enum KernelEvent {
    Start,
    Stop,
    Open,
    Close,
    Output {
        data: Vec<u8>,
    },
    GetReport {
        id: u32,
        rnum: u8,
        rtype: u8,
    },
    SetReport {
        id: u32,
        rnum: u8,
        rtype: u8,
        data: Vec<u8>,
    },
    Unknown,
}

pub struct UhidDevice {
    file: File,
}

impl UhidDevice {
    pub fn open() -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/uhid")
            .context("failed to open /dev/uhid")?;
        Ok(Self { file })
    }

    pub fn try_clone(&self) -> Result<Self> {
        Ok(Self {
            file: self
                .file
                .try_clone()
                .context("failed to clone /dev/uhid handle")?,
        })
    }

    pub fn create(
        &mut self,
        name: &str,
        bus: u16,
        vid: u32,
        pid: u32,
        descriptor: &[u8],
    ) -> Result<()> {
        ensure!(
            descriptor.len() <= UHID_DATA_MAX,
            "HID descriptor size {} exceeds UHID_DATA_MAX ({UHID_DATA_MAX})",
            descriptor.len()
        );

        let mut ev = UhidEvent::zeroed(UHID_CREATE2);
        let mut req: UhidCreate2Req = unsafe { zeroed() };

        let name_bytes = name.as_bytes();
        let copy_len = name_bytes.len().min(req.name.len() - 1);
        req.name[..copy_len].copy_from_slice(&name_bytes[..copy_len]);

        let phys = b"controller-bridge";
        req.phys[..phys.len()].copy_from_slice(phys);

        req.rd_size = descriptor.len() as u16;
        req.bus = bus;
        req.vendor = vid;
        req.product = pid;
        req.rd_data[..descriptor.len()].copy_from_slice(descriptor);

        ev.u.create2 = req;
        self.write_event(&ev).context("UHID_CREATE2 failed")
    }

    pub fn destroy(&mut self) -> Result<()> {
        let ev = UhidEvent::zeroed(UHID_DESTROY);
        self.write_event(&ev).context("UHID_DESTROY failed")
    }

    pub fn send_input(&mut self, data: &[u8]) -> Result<()> {
        ensure!(
            data.len() <= UHID_DATA_MAX,
            "input report size {} exceeds UHID_DATA_MAX",
            data.len()
        );
        let mut ev = UhidEvent::zeroed(UHID_INPUT2);
        let mut req: UhidInput2Req = unsafe { zeroed() };
        req.size = data.len() as u16;
        req.data[..data.len()].copy_from_slice(data);
        ev.u.input2 = req;
        self.write_event(&ev).context("UHID_INPUT2 failed")
    }

    pub fn send_get_report_reply(&mut self, id: u32, err: u16, data: &[u8]) -> Result<()> {
        let copy_len = data.len().min(UHID_DATA_MAX);
        let mut ev = UhidEvent::zeroed(UHID_GET_REPORT_REPLY);
        let mut req: UhidGetReportReplyReq = unsafe { zeroed() };
        req.id = id;
        req.err = err;
        req.size = copy_len as u16;
        req.data[..copy_len].copy_from_slice(&data[..copy_len]);
        ev.u.get_report_reply = req;
        self.write_event(&ev)
            .context("UHID_GET_REPORT_REPLY failed")
    }

    pub fn send_set_report_reply(&mut self, id: u32, err: u16) -> Result<()> {
        let mut ev = UhidEvent::zeroed(UHID_SET_REPORT_REPLY);
        ev.u.set_report_reply = UhidSetReportReplyReq { id, err };
        self.write_event(&ev)
            .context("UHID_SET_REPORT_REPLY failed")
    }

    /// Poll `/dev/uhid` for up to `timeout_ms` milliseconds and read one event if ready.
    /// Returns `Ok(None)` on timeout.
    pub fn read_event_timeout(&mut self, timeout_ms: i32) -> io::Result<Option<KernelEvent>> {
        let mut pfd = libc::pollfd {
            fd: self.file.as_raw_fd(),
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
        self.read_event().map(Some)
    }

    pub fn read_event(&mut self) -> io::Result<KernelEvent> {
        let mut ev = UhidEvent::zeroed(0);
        let n = self.file.read(ev.as_bytes_mut())?;
        if n < size_of::<u32>() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "short read from /dev/uhid",
            ));
        }

        let event_type = ev.event_type;
        let parsed = unsafe {
            match event_type {
                UHID_START => KernelEvent::Start,
                UHID_STOP => KernelEvent::Stop,
                UHID_OPEN => KernelEvent::Open,
                UHID_CLOSE => KernelEvent::Close,
                UHID_OUTPUT => {
                    let size = (ev.u.output.size as usize).min(UHID_DATA_MAX);
                    let data = ev.u.output.data[..size].to_vec();
                    KernelEvent::Output { data }
                }
                UHID_GET_REPORT => KernelEvent::GetReport {
                    id: ev.u.get_report.id,
                    rnum: ev.u.get_report.rnum,
                    rtype: ev.u.get_report.rtype,
                },
                UHID_SET_REPORT => {
                    let size = (ev.u.set_report.size as usize).min(UHID_DATA_MAX);
                    let id = ev.u.set_report.id;
                    let rnum = ev.u.set_report.rnum;
                    let rtype = ev.u.set_report.rtype;
                    let data = ev.u.set_report.data[..size].to_vec();
                    KernelEvent::SetReport {
                        id,
                        rnum,
                        rtype,
                        data,
                    }
                }
                _ => KernelEvent::Unknown,
            }
        };
        Ok(parsed)
    }

    fn write_event(&mut self, ev: &UhidEvent) -> io::Result<()> {
        let bytes = ev.as_bytes();
        let written = self.file.write(bytes)?;
        if written != bytes.len() {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                format!("short write to /dev/uhid ({written}/{} bytes)", bytes.len()),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uhid_abi_struct_sizes() {
        assert_eq!(size_of::<UhidCreate2Req>(), 4372);
        assert_eq!(size_of::<UhidInput2Req>(), 4098);
        assert_eq!(size_of::<UhidOutputReq>(), 4099);
        assert_eq!(size_of::<UhidGetReportReq>(), 6);
        assert_eq!(size_of::<UhidGetReportReplyReq>(), 4104);
        assert_eq!(size_of::<UhidSetReportReq>(), 4104);
        assert_eq!(size_of::<UhidSetReportReplyReq>(), 6);
        assert_eq!(size_of::<UhidEvent>(), 4376);
    }
}
