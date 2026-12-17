# Low-latency Steam Controller hidraw -> uhid bridge over TCP.
#
# Required Linux udev rules (add to `services.udev.extraRules` on NixOS):
#   Host (headless PC running Gamescope/Steam):
#     KERNEL=="uhid", SUBSYSTEM=="misc", MODE="0660", GROUP="input", TAG+="uaccess"
#   Client (laptop with Steam Controller over BLE/USB):
#     KERNEL=="hidraw*", KERNELS=="*28DE:*", MODE="0660", GROUP="input", TAG+="uaccess"
{
  lib,
  rustPlatform,
}:

rustPlatform.buildRustPackage {
  pname = "controller-bridge";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./Cargo.toml
      ./Cargo.lock
      ./src
    ];
  };

  cargoLock.lockFile = ./Cargo.lock;

  meta = {
    description = "Low-latency Steam Controller hidraw -> uhid bridge over TCP";
    mainProgram = "controller-bridge";
    platforms = lib.platforms.linux;
  };
}
