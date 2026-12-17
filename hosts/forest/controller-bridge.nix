{ pkgs, ... }:

let
  controllerBridge = pkgs.callPackage ../../pkgs/controller-bridge { };
  controllerBridgeHost = pkgs.writeShellApplication {
    name = "controller-bridge-host";
    runtimeInputs = [
      pkgs.gawk
      pkgs.iproute2
    ];
    text = ''
      bind_ip="$(ip -o -4 addr show dev tailscale0 | awk '{ split($4, address, "/"); print address[1]; exit }')"
      if [[ -z "$bind_ip" ]]; then
        echo "No IPv4 address found on tailscale0" >&2
        exit 1
      fi

      exec ${controllerBridge}/bin/controller-bridge host --bind "$bind_ip:45123"
    '';
  };
in
{
  # TODO: Consider removing `controller-bridge` from system packages if it's not used
  environment.systemPackages = [ controllerBridge ];

  services.udev.extraRules = ''
    # Allow controller-bridge to create the virtual Steam Controller.
    KERNEL=="uhid", SUBSYSTEM=="misc", MODE="0660", GROUP="input", TAG+="uaccess"
  '';

  boot.kernelModules = [ "uhid" ];

  systemd.services.controller-bridge = {
    description = "Steam Controller bridge listener";
    wantedBy = [ "multi-user.target" ];
    wants = [
      "network-online.target"
      "tailscaled.service"
    ];
    after = [
      "network-online.target"
      "tailscaled.service"
    ];
    serviceConfig = {
      User = "jonathan";
      SupplementaryGroups = [ "input" ];
      ExecStart = "${controllerBridgeHost}/bin/controller-bridge-host";
      Restart = "on-failure";
      RestartSec = "5s";
    };
  };
}
