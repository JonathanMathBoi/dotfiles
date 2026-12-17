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
  hardware.display = {
    edid.modelines.headless60 = "154.00 1920 1960 1976 2080 1200 1203 1209 1235 +hsync -vsync";
    outputs."HDMI-A-5" = {
      edid = "headless60.bin";
      mode = "1920x1200@60e";
    };
  };

  services.sunshine = {
    enable = true;
    autoStart = false;
    capSysAdmin = true;
    openFirewall = false;
    settings = {
      capture = "kms";
      encoder = "vaapi";
      adapter_name = "/dev/dri/renderD129";
      controller = "disabled";
    };
    applications.apps = [
      {
        name = "Steam Big Picture";
        "auto-detach" = "true";
        prep-cmd = [
          {
            do = "sudo /run/current-system/sw/bin/systemctl start gamescope-stream";
            undo = "sudo /run/current-system/sw/bin/systemctl stop gamescope-stream";
          }
        ];
      }
    ];
  };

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

  # HACK: Needed for Sunshine to start and stop the gamescope stream itself
  security.sudo.extraRules = [
    {
      users = [ "jonathan" ];
      commands = [
        {
          command = "/run/current-system/sw/bin/systemctl start gamescope-stream";
          options = [ "NOPASSWD" ];
        }
        {
          command = "/run/current-system/sw/bin/systemctl stop gamescope-stream";
          options = [ "NOPASSWD" ];
        }
      ];
    }
  ];

  systemd.services.gamescope-stream = {
    wantedBy = [ ];
    environment = {
      DRI_PRIME = "pci-0000_03_00_0";
      MESA_VK_DEVICE_SELECT = "8086:56a1!";
    };
    serviceConfig = {
      User = "jonathan";
      PAMName = "login";
      TTYPath = "/dev/tty7";
      ExecStart = "${pkgs.gamescope}/bin/gamescope --backend drm -O HDMI-A-5 -w 1920 -h 1200 -W 1920 -H 1200 -r 60 --prefer-vk-device 8086:56a1 --force-composition -e -- ${pkgs.steam}/bin/steam -gamepadui";
      ExecStartPre = "+${pkgs.kbd}/bin/chvt 7";
      ExecStopPost = [
        "+${pkgs.kbd}/bin/chvt 1"
        "-${pkgs.procps}/bin/pkill -u jonathan -f \"steam -gamepadui\""
      ];
    };
  };
}
