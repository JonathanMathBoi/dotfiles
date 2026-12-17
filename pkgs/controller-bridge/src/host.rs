use std::collections::HashMap;
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use crate::protocol::Packet;
use crate::uhid::{KernelEvent, UhidDevice};

/// Maximum time to wait for a client `GetReportReply` / `SetReportReply` before
/// returning `EIO` to the kernel so `/dev/uhid` never stalls.
const REPORT_TIMEOUT: Duration = Duration::from_millis(250);
const UHID_POLL_MS: i32 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReportKind {
    Get,
    Set,
}

#[derive(Debug, Clone, Copy)]
struct PendingReq {
    kind: ReportKind,
    deadline: Instant,
}

struct PendingState {
    closed: bool,
    reqs: HashMap<u32, PendingReq>,
}

pub fn run(bind: SocketAddr) -> Result<()> {
    let listener = TcpListener::bind(bind)
        .with_context(|| format!("failed to bind TCP listener on {bind}"))?;
    eprintln!("[host] listening on {bind}");

    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                let peer = stream
                    .peer_addr()
                    .unwrap_or_else(|_| SocketAddr::from(([0, 0, 0, 0], 0)));
                thread::spawn(move || {
                    eprintln!("[host] client connected from {peer}");
                    if let Err(err) = handle_client(stream, peer) {
                        eprintln!("[host] session {peer} ended: {err:#}");
                    } else {
                        eprintln!("[host] session {peer} closed cleanly");
                    }
                });
            }
            Err(err) => {
                eprintln!("[host] accept error: {err}");
            }
        }
    }
    Ok(())
}

fn handle_client(mut tcp_reader: TcpStream, peer: SocketAddr) -> Result<()> {
    tcp_reader
        .set_nodelay(true)
        .context("failed to set TCP_NODELAY")?;

    let first = Packet::read_from(&mut tcp_reader).context("failed to read Handshake")?;
    let (descriptor, bus, vid, pid, name) = match first {
        Packet::Handshake {
            descriptor,
            bus,
            vid,
            pid,
            name,
        } => (descriptor, bus, vid, pid, name),
        other => bail!("expected Handshake packet, got {other:?}"),
    };

    eprintln!(
        "[host] {peer}: creating virtual device \"{name}\" (bus=0x{bus:04x}, vid=0x{vid:04x}, pid=0x{pid:04x}, desc={} bytes)",
        descriptor.len()
    );

    let mut uhid = UhidDevice::open()?;
    uhid.create(&name, bus, vid, pid, &descriptor)?;

    let mut uhid_reader = uhid.try_clone()?;
    let uhid_writer = Arc::new(Mutex::new(uhid));
    let mut tcp_writer = tcp_reader
        .try_clone()
        .context("failed to clone TCP stream")?;
    let _ = tcp_writer.set_nodelay(true);

    let shutdown = Arc::new(AtomicBool::new(false));
    let pending = Arc::new((
        Mutex::new(PendingState {
            closed: false,
            reqs: HashMap::new(),
        }),
        Condvar::new(),
    ));

    // Thread 1: Report timeout watchdog (250ms EIO fallback)
    let watchdog_pending = Arc::clone(&pending);
    let watchdog_uhid = Arc::clone(&uhid_writer);
    let watchdog_handle = thread::spawn(move || {
        run_timeout_watchdog(watchdog_pending, watchdog_uhid, peer);
    });

    // Thread 2: /dev/uhid -> TCP (output reports & get/set feature requests)
    let uhid_shutdown = Arc::clone(&shutdown);
    let uhid_pending = Arc::clone(&pending);
    let uhid_thread = thread::spawn(move || {
        while !uhid_shutdown.load(Ordering::Relaxed) {
            match uhid_reader.read_event_timeout(UHID_POLL_MS) {
                Ok(None) => continue,
                Ok(Some(KernelEvent::Output { data, .. })) => {
                    if let Err(err) = Packet::OutputReport(data).write_to(&mut tcp_writer) {
                        eprintln!("[host] {peer}: failed to forward OutputReport: {err:#}");
                        break;
                    }
                }
                Ok(Some(KernelEvent::GetReport { id, rnum, rtype })) => {
                    register_pending(&uhid_pending, id, ReportKind::Get);
                    if let Err(err) =
                        (Packet::GetReportReq { id, rnum, rtype }).write_to(&mut tcp_writer)
                    {
                        eprintln!("[host] {peer}: failed to forward GetReportReq: {err:#}");
                        break;
                    }
                }
                Ok(Some(KernelEvent::SetReport {
                    id,
                    rnum,
                    rtype,
                    data,
                })) => {
                    register_pending(&uhid_pending, id, ReportKind::Set);
                    if let Err(err) = (Packet::SetReportReq {
                        id,
                        rnum,
                        rtype,
                        data,
                    })
                    .write_to(&mut tcp_writer)
                    {
                        eprintln!("[host] {peer}: failed to forward SetReportReq: {err:#}");
                        break;
                    }
                }
                Ok(Some(
                    KernelEvent::Start
                    | KernelEvent::Stop
                    | KernelEvent::Open
                    | KernelEvent::Close
                    | KernelEvent::Unknown,
                )) => {}
                Err(err) => {
                    if !uhid_shutdown.load(Ordering::Relaxed) {
                        eprintln!("[host] {peer}: /dev/uhid read error: {err}");
                    }
                    break;
                }
            }
        }
    });

    // Main session loop: TCP -> /dev/uhid
    let loop_result = loop {
        match Packet::read_from(&mut tcp_reader) {
            Ok(Packet::InputReport(data)) => {
                if let Err(err) = uhid_writer.lock().unwrap().send_input(&data) {
                    break Err(err);
                }
            }
            Ok(Packet::GetReportReply { id, err, data }) => {
                if take_pending(&pending, id, ReportKind::Get) {
                    let err_u16 = err.min(u16::MAX as u32) as u16;
                    if let Err(e) = uhid_writer
                        .lock()
                        .unwrap()
                        .send_get_report_reply(id, err_u16, &data)
                    {
                        break Err(e);
                    }
                }
            }
            Ok(Packet::SetReportReply { id, err }) => {
                if take_pending(&pending, id, ReportKind::Set) {
                    let err_u16 = err.min(u16::MAX as u32) as u16;
                    if let Err(e) = uhid_writer
                        .lock()
                        .unwrap()
                        .send_set_report_reply(id, err_u16)
                    {
                        break Err(e);
                    }
                }
            }
            Ok(other) => {
                eprintln!("[host] {peer}: ignoring unexpected packet {other:?}");
            }
            Err(err) => break Err(err),
        }
    };

    // Clean teardown: unblock watchdog & uhid reader, destroy virtual device
    shutdown.store(true, Ordering::Relaxed);
    let _ = tcp_reader.shutdown(Shutdown::Both);

    {
        let (lock, cvar) = &*pending;
        let mut state = lock.lock().unwrap();
        state.closed = true;
        cvar.notify_all();
    }

    let _ = watchdog_handle.join();
    let _ = uhid_writer.lock().unwrap().destroy();
    let _ = uhid_thread.join();

    loop_result
}

fn register_pending(pending: &(Mutex<PendingState>, Condvar), id: u32, kind: ReportKind) {
    let (lock, cvar) = pending;
    let mut state = lock.lock().unwrap();
    if !state.closed {
        state.reqs.insert(
            id,
            PendingReq {
                kind,
                deadline: Instant::now() + REPORT_TIMEOUT,
            },
        );
        cvar.notify_one();
    }
}

fn take_pending(pending: &(Mutex<PendingState>, Condvar), id: u32, expected: ReportKind) -> bool {
    let (lock, _) = pending;
    let mut state = lock.lock().unwrap();
    match state.reqs.get(&id) {
        Some(req) if req.kind == expected => {
            state.reqs.remove(&id);
            true
        }
        _ => false,
    }
}

fn run_timeout_watchdog(
    pending: Arc<(Mutex<PendingState>, Condvar)>,
    uhid_writer: Arc<Mutex<UhidDevice>>,
    peer: SocketAddr,
) {
    let (lock, cvar) = &*pending;
    let eio = libc::EIO as u16;

    loop {
        let expired: Vec<(u32, ReportKind)>;
        let closing: bool;

        {
            let mut state = lock.lock().unwrap();
            loop {
                if state.closed {
                    closing = true;
                    expired = state.reqs.drain().map(|(id, r)| (id, r.kind)).collect();
                    break;
                }

                let now = Instant::now();
                let next_deadline = state.reqs.values().map(|r| r.deadline).min();

                match next_deadline {
                    None => {
                        state = cvar.wait(state).unwrap();
                    }
                    Some(deadline) if deadline <= now => {
                        closing = false;
                        let mut timed_out = Vec::new();
                        state.reqs.retain(|&id, req| {
                            if req.deadline <= now {
                                timed_out.push((id, req.kind));
                                false
                            } else {
                                true
                            }
                        });
                        expired = timed_out;
                        break;
                    }
                    Some(deadline) => {
                        let wait_for = deadline.saturating_duration_since(now);
                        let (new_state, _) = cvar.wait_timeout(state, wait_for).unwrap();
                        state = new_state;
                    }
                }
            }
        }

        if !expired.is_empty() {
            let mut uhid = uhid_writer.lock().unwrap();
            for (id, kind) in expired {
                if !closing {
                    eprintln!(
                        "[host] {peer}: {kind:?} report id={id} timed out after {}ms; replying EIO",
                        REPORT_TIMEOUT.as_millis()
                    );
                }
                match kind {
                    ReportKind::Get => {
                        let _ = uhid.send_get_report_reply(id, eio, &[]);
                    }
                    ReportKind::Set => {
                        let _ = uhid.send_set_report_reply(id, eio);
                    }
                }
            }
        }

        if closing {
            break;
        }
    }
}
