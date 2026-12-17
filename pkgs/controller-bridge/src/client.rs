use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Context, Result};

use crate::hidraw::{self, HID_MAX_BUFFER_SIZE};
use crate::protocol::Packet;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const HIDRAW_POLL_MS: i32 = 200;
const MAX_RECONNECT_MS: u64 = 10_000;
const HEALTHY_SESSION_THRESHOLD: Duration = Duration::from_secs(5);

pub fn run(connect: String, device: Option<PathBuf>, reconnect_ms: u64) -> Result<()> {
    if reconnect_ms == 0 {
        return run_session(&connect, device.as_deref());
    }

    let base_delay = reconnect_ms.max(100);
    let mut delay_ms = base_delay;

    loop {
        let started = Instant::now();
        match run_session(&connect, device.as_deref()) {
            Ok(()) => {
                eprintln!("[client] session ended cleanly");
                delay_ms = base_delay;
            }
            Err(err) => {
                eprintln!("[client] session error: {err:#}");
                if started.elapsed() >= HEALTHY_SESSION_THRESHOLD {
                    delay_ms = base_delay;
                }
            }
        }

        eprintln!("[client] reconnecting in {delay_ms}ms...");
        thread::sleep(Duration::from_millis(delay_ms));
        delay_ms = (delay_ms.saturating_mul(2)).min(MAX_RECONNECT_MS);
    }
}

fn run_session(connect: &str, device: Option<&Path>) -> Result<()> {
    let dev_path = match device {
        Some(p) => p.to_path_buf(),
        None => hidraw::discover_valve_hidraw()?,
    };

    let mut hid_reader = hidraw::open_hidraw(&dev_path)?;
    let info = hidraw::query_info(&hid_reader)?;

    eprintln!(
        "[client] opened {} (\"{}\", bus=0x{:04x}, vid=0x{:04x}, pid=0x{:04x}, desc={} bytes)",
        dev_path.display(),
        info.name,
        info.bus,
        info.vid,
        info.pid,
        info.descriptor.len()
    );

    let mut tcp_reader = connect_tcp(connect)?;
    tcp_reader
        .set_nodelay(true)
        .context("failed to set TCP_NODELAY")?;

    let mut tcp_writer_raw = tcp_reader
        .try_clone()
        .context("failed to clone TCP stream")?;
    let _ = tcp_writer_raw.set_nodelay(true);

    // Send handshake before grabbing evdev so lizard mode is only suppressed once connected.
    let handshake = Packet::Handshake {
        descriptor: info.descriptor,
        bus: info.bus,
        vid: info.vid,
        pid: info.pid,
        name: info.name,
    };
    handshake
        .write_to(&mut tcp_writer_raw)
        .context("failed to send Handshake")?;

    eprintln!("[client] connected to {connect}; forwarding reports");

    // Hold EVIOCGRAB FDs for the lifetime of this session.
    let _grabbed_evdev = hidraw::grab_child_evdev(&dev_path);

    let mut hid_writer = hid_reader
        .try_clone()
        .context("failed to clone hidraw handle")?;
    let tcp_writer = Arc::new(Mutex::new(tcp_writer_raw));
    let shutdown = Arc::new(AtomicBool::new(false));

    // Thread 1: /dev/hidrawX -> TCP (InputReport)
    let reader_shutdown = Arc::clone(&shutdown);
    let reader_tcp_writer = Arc::clone(&tcp_writer);
    let reader_tcp_handle = tcp_reader
        .try_clone()
        .context("failed to clone TCP stream for shutdown")?;

    let hid_thread = thread::spawn(move || {
        let mut buf = vec![0u8; HID_MAX_BUFFER_SIZE];
        while !reader_shutdown.load(Ordering::Relaxed) {
            match hidraw::read_input_report_timeout(&mut hid_reader, &mut buf, HIDRAW_POLL_MS) {
                Ok(None) => continue,
                Ok(Some(0)) => {
                    eprintln!("[client] hidraw EOF (device disconnected)");
                    break;
                }
                Ok(Some(n)) => {
                    let pkt = Packet::InputReport(buf[..n].to_vec());
                    if let Err(err) = pkt.write_to(&mut *reader_tcp_writer.lock().unwrap()) {
                        if !reader_shutdown.load(Ordering::Relaxed) {
                            eprintln!("[client] failed to send InputReport: {err:#}");
                        }
                        break;
                    }
                }
                Err(err) => {
                    if !reader_shutdown.load(Ordering::Relaxed) {
                        eprintln!("[client] hidraw read error: {err}");
                    }
                    break;
                }
            }
        }
        reader_shutdown.store(true, Ordering::Relaxed);
        let _ = reader_tcp_handle.shutdown(Shutdown::Both);
    });

    // Main session loop: TCP -> /dev/hidrawX
    let loop_result = loop {
        match Packet::read_from(&mut tcp_reader) {
            Ok(Packet::OutputReport(data)) => {
                if let Err(err) = hidraw::write_output_report(&mut hid_writer, &data) {
                    break Err(err).context("failed to write OutputReport to hidraw");
                }
            }
            Ok(Packet::GetReportReq { id, rnum, rtype }) => {
                let reply = match hidraw::get_report(&hid_writer, rnum, rtype) {
                    Ok(data) => Packet::GetReportReply { id, err: 0, data },
                    Err(errno) => Packet::GetReportReply {
                        id,
                        err: errno,
                        data: Vec::new(),
                    },
                };
                if let Err(err) = reply.write_to(&mut *tcp_writer.lock().unwrap()) {
                    break Err(err).context("failed to send GetReportReply");
                }
            }
            Ok(Packet::SetReportReq {
                id,
                rnum,
                rtype,
                data,
            }) => {
                let errno = hidraw::set_report(&hid_writer, rnum, rtype, &data);
                let reply = Packet::SetReportReply { id, err: errno };
                if let Err(err) = reply.write_to(&mut *tcp_writer.lock().unwrap()) {
                    break Err(err).context("failed to send SetReportReply");
                }
            }
            Ok(other) => {
                eprintln!("[client] ignoring unexpected packet {other:?}");
            }
            Err(err) => break Err(err),
        }
    };

    shutdown.store(true, Ordering::Relaxed);
    let _ = tcp_reader.shutdown(Shutdown::Both);
    let _ = hid_thread.join();

    loop_result
}

fn resolve_endpoint(endpoint: &str) -> Result<Vec<SocketAddr>> {
    let addresses: Vec<_> = endpoint
        .to_socket_addrs()
        .with_context(|| format!("failed to resolve client endpoint {endpoint:?}"))?
        .collect();
    ensure!(
        !addresses.is_empty(),
        "client endpoint {endpoint:?} resolved to no addresses"
    );
    Ok(addresses)
}

fn connect_tcp(endpoint: &str) -> Result<TcpStream> {
    let addresses = resolve_endpoint(endpoint)?;
    let mut last_error = None;

    for address in addresses {
        match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
            Ok(stream) => return Ok(stream),
            Err(err) => last_error = Some(err),
        }
    }

    match last_error {
        Some(err) => Err(err).with_context(|| format!("failed to connect to {endpoint}")),
        None => bail!("client endpoint {endpoint:?} resolved to no addresses"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_hostname_and_port() {
        let addresses = resolve_endpoint("localhost:45123").unwrap();
        assert!(!addresses.is_empty());
        assert!(addresses.iter().all(|address| address.port() == 45123));
    }

    #[test]
    fn rejects_endpoint_without_port() {
        assert!(resolve_endpoint("forest").is_err());
    }
}
