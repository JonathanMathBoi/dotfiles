# `controller-bridge`

Low-latency Rust daemon that forwards a Steam Controller connected via Bluetooth Low Energy (BLE)
or USB on a client laptop over Tailscale/TCP to a headless host PC running Gamescope and Steam.

The client reads raw HID reports from `/dev/hidraw*` and streams them to the host, which injects
them into `/dev/uhid` so Steam on the host sees a native Valve controller with full feature parity
(dual-stage triggers, haptics, trackpads, gyro).

## Usage

### Host (headless PC)

```bash
controller-bridge host --bind <IP:PORT>
```

Listens for incoming TCP connections and creates an isolated virtual `/dev/uhid` device per
connection.

### Client (laptop)

```bash
controller-bridge client --connect <HOST:PORT> [--device /dev/hidrawX] [--reconnect-ms 1000]
```

- `--connect <HOST:PORT>`: Hostname or IP and port (e.g. `forest:45123`), resolved on each
  connection attempt.
- `--device /dev/hidrawX`: Explicit hidraw node; if omitted, auto-discovers Valve VID `0x28de`
  via `/sys/class/hidraw/*/device/uevent`.
- `--reconnect-ms <MS>`: Initial reconnect delay in milliseconds with exponential backoff up to
  10s (default `1000`; set `0` to exit on disconnect).

## Architecture

### Source Layout

- `src/main.rs`: CLI (`clap`) and subcommand dispatch.
- `src/protocol.rs`: Length-prefixed binary wire protocol (`[u32 BE len][u8 tag][payload]`,
  capped at 64 KiB).
- `src/hidraw.rs`: Linux `hidraw` ioctl bindings (`HIDIOCGRDESCSIZE`, `HIDIOCGRDESC`,
  `HIDIOCGRAWINFO`, `HIDIOCGRAWNAME`, `HIDIOC{G,S}{FEATURE,INPUT,OUTPUT}`), sysfs VID `0x28de`
  discovery, and `EVIOCGRAB` suppression.
- `src/uhid.rs`: `#[repr(C, packed)]` `linux/uhid.h` ABI structs (`x86_64` and `aarch64` safe)
  and `/dev/uhid` device wrapper.
- `src/client.rs`: Client session lifecycle, bidirectional `hidraw` ↔ TCP forwarding, and
  reconnect loop.
- `src/host.rs`: Host TCP accept loop, per-connection `/dev/uhid` lifecycle, and 250ms report
  timeout watchdog.

### Wire Protocol

Plain TCP with `TCP_NODELAY` enabled on both ends. Each packet is written in a single `write_all`
call as `[u32 BE payload_len][u8 tag][payload]`:

| Tag | Packet | Direction | Fields |
| --- | --- | --- | --- |
| `1` | `Handshake` | Client → Host | `bus: u16`, `vid: u32`, `pid: u32`, `name: String`, `descriptor: Vec<u8>` |
| `2` | `InputReport` | Client → Host | raw HID input report bytes |
| `3` | `OutputReport` | Host → Client | raw HID output report bytes (rumble/haptics) |
| `4` | `GetReportReq` | Host → Client | `id: u32`, `rnum: u8`, `rtype: u8` |
| `5` | `GetReportReply` | Client → Host | `id: u32`, `err: u32`, `data: Vec<u8>` |
| `6` | `SetReportReq` | Host → Client | `id: u32`, `rnum: u8`, `rtype: u8`, `data: Vec<u8>` |
| `7` | `SetReportReply` | Client → Host | `id: u32`, `err: u32` |

### Client Behavior

1. Discovers the Valve `/dev/hidrawX` node (or uses `--device`) and queries descriptor, bus type,
   VID, PID, and name via ioctls.
2. Connects to the host over TCP and sends `Handshake`.
3. Suppresses Steam Controller lizard mode by traversing
   `/sys/class/hidraw/hidrawX/device/input/input*/event*` and issuing `EVIOCGRAB` on each child
   evdev node. The file descriptors are held only while connected so lizard mode is restored on
   disconnect.
4. Forwards raw HID input reports to the host while applying incoming `OutputReport` writes and
   `GetReportReq` / `SetReportReq` ioctls (`FEATURE`, `INPUT`, and `OUTPUT` report types).

### Host Behavior

1. Accepts TCP connections and reads `Handshake`.
2. Opens `/dev/uhid` and sends `UHID_CREATE2` with the client's descriptor, name, bus, VID, and
   PID.
3. Injects incoming `InputReport` packets via `UHID_INPUT2` and forwards `UHID_OUTPUT`,
   `UHID_GET_REPORT`, and `UHID_SET_REPORT` events back to the client.
4. Runs a 250ms timeout watchdog for in-flight `UHID_GET_REPORT` and `UHID_SET_REPORT` requests,
   replying with `EIO` on timeout or disconnect so the kernel never stalls.
5. Sends `UHID_DESTROY` and closes `/dev/uhid` cleanly when the client disconnects.

## NixOS Integration

- **Package:** `pkgs/controller-bridge/default.nix` (`rustPlatform.buildRustPackage` using
  `Cargo.lock`), exposed as `packages.<system>.controller-bridge` in `flake.nix`.
- **Host (`hosts/forest/controller-bridge.nix`):**
  - Installs `controller-bridge`, loads the `uhid` kernel module, and adds the `/dev/uhid` udev
    rule (`MODE="0660", GROUP="input", TAG+="uaccess"`).
  - Runs the `controller-bridge` system service bound to `tailscale0` on port `45123`.
  - `hosts/forest/streaming.nix` sets Sunshine `controller = "disabled"` so virtual controllers
    come solely from `controller-bridge`.
- **Client (`hosts/meadow/controller-bridge.nix`):**
  - Installs `controller-bridge`, adds `jonathan` to the `input` group, and adds the Valve
    `hidraw` udev rule (`KERNELS=="*28DE:*"`) with `TAG+="systemd"` and
    `ENV{SYSTEMD_USER_WANTS}+="controller-bridge.service"`.
  - Defines the `controller-bridge` user service connecting to `forest:45123` whenever the
    controller connects.

## Building & Testing

```bash
# Build package via Nix
nix build .#controller-bridge

# Run Rust unit tests
nix shell nixpkgs#cargo nixpkgs#rustc nixpkgs#gcc -c \
  cargo test --manifest-path pkgs/controller-bridge/Cargo.toml

# Format and validate flake
nix fmt && nix flake check .
```
