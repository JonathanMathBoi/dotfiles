# Task: Build `controller-bridge` for Steam Controller (hidraw -> uhid over TCP)

We need a low-latency Rust daemon to forward a 2026 Steam Controller connected via Bluetooth Low
Energy (BLE) on a client laptop over Tailscale/TCP to a headless host PC running Gamescope and
Steam.

The client reads raw HID reports from `/dev/hidraw*` and forwards them to the host, which injects
them into `/dev/uhid` so host Steam sees a native Valve controller with 100% feature parity
(dual-stage triggers, haptics, trackpads, gyro).

Create this here in `./pkgs/controller-bridge/`.

## Architecture & Requirements

### 1. Structure
- Single Cargo workspace / binary: `controller-bridge`.
- Subcommands:
  - `controller-bridge host --bind <IP:PORT>` (runs on headless PC)
  - `controller-bridge client --connect <IP:PORT> [--device /dev/hidrawX]` (runs on laptop;
    auto-discovers Valve VID `0x28de` if `--device` is not specified)

### 2. Networking
- Plain TCP with `set_nodelay(true)` (latency is top priority).
- Framing protocol: Simple length-prefixed frames or `bincode`.
  Packet types:
  - `Handshake { descriptor: Vec<u8>, bus: u16, vid: u32, pid: u32, name: String }`
  - `InputReport(Vec<u8>)` (Client -> Host)
  - `OutputReport(Vec<u8>)` (Host -> Client, for rumble/haptic pulses)
  - `GetReportReq { id: u32, rnum: u8, rtype: u8 }` (Host -> Client)
  - `GetReportReply { id: u32, err: u32, data: Vec<u8> }` (Client -> Host)
  - `SetReportReq { id: u32, rnum: u8, rtype: u8, data: Vec<u8> }` (Host -> Client)
  - `SetReportReply { id: u32, err: u32 }` (Client -> Host)

### 3. Client Implementation (`client`)
1. **Device Discovery & Descriptor:**
   - Scan `/dev/hidraw*` via sysfs to match Vendor ID `0x28de`.
   - Query device info via `ioctl`:
     - `HIDIOCGRDESCSIZE` and `HIDIOCGRDESC` for the raw report descriptor.
     - `HIDIOCGRAWINFO` for bustype, VID, and PID.
     - `HIDIOCGRAWNAME` for the device name.
2. **Suppress Lizard Mode (`EVIOCGRAB`):**
   - Inspect `/sys/class/hidraw/hidrawX/device/input/` to locate all child `event*` nodes (e.g.
     `event12`, `event13`).
   - Open these `/dev/input/event*` nodes and issue `ioctl(fd, EVIOCGRAB, 1)`. Keep them open so the
     controller's firmware mouse/keyboard emulation does not drive the laptop's cursor while
     playing.
3. **I/O Loop:**
   - Read input reports from `/dev/hidrawX` and stream `InputReport` packets to host.
   - Read incoming `OutputReport` packets from host and write them to `/dev/hidrawX` via `write()`.
   - Handle `GetReportReq` / `SetReportReq` via `HIDIOCGFEATURE` / `HIDIOCSFEATURE` ioctls and send
     replies back.

### 4. Host Implementation (`host`)
1. **Virtual Device Creation (`/dev/uhid`):**
   - Open `/dev/uhid`.
   - Receive `Handshake` from client.
   - Send `UHID_CREATE2` event to `/dev/uhid` using `uhid_create2_req` populated with client's
     descriptor, name, VID, PID, and bus type.
2. **I/O Loop:**
   - Incoming `InputReport` from client -> write `UHID_INPUT2` event to `/dev/uhid`.
   - Read events from `/dev/uhid`:
     - `UHID_OUTPUT`: Send `OutputReport` to client.
     - `UHID_GET_REPORT`: Send `GetReportReq` to client. (Include a fallback timeout: if client
       doesn't reply within 250ms, send `UHID_GET_REPORT_REPLY` with `err = EIO` to prevent kernel
       stall).
     - `UHID_SET_REPORT`: Send `SetReportReq` to client.
   - On connection drop, closing `/dev/uhid` should cleanly destroy the device.

### 5. Packaging & NixOS
- Create `Cargo.toml` with minimal dependencies (`libc`, `nix`, `clap`, `anyhow`, and optionally
  `bincode`).
- Provide a `default.nix` that uses `pkgs.rustPlatform.buildRustPackage` so it can be called from
  our system flake.
- Include the necessary Linux udev rules in comments or docstrings:
  - Host: `KERNEL=="uhid", SUBSYSTEM=="misc", MODE="0660", GROUP="input", TAG+="uaccess"`
  - Client: `KERNEL=="hidraw*", KERNELS=="*28DE:*", MODE="0660", GROUP="input", TAG+="uaccess"`
