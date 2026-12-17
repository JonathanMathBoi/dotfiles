{ pkgs, ... }:

let
  controllerBridge = pkgs.callPackage ../../pkgs/controller-bridge { };
in
{
  # TODO: Consider removing `controller-bridge` from system packages if it's not used
  environment.systemPackages = [ controllerBridge ];

  services.udev.extraRules = ''
    # Allow controller-bridge to access Valve hidraw devices.
    KERNEL=="hidraw*", KERNELS=="*28DE:*", MODE="0660", GROUP="input", TAG+="uaccess"

    # Trigger controller-bridge service when Steam Controller is active
    ACTION=="add", SUBSYSTEM=="hidraw", KERNELS=="*28DE:*", TAG+="systemd", ENV{SYSTEMD_USER_WANTS}+="controller-bridge.service"
  '';

  systemd.user.services.controller-bridge = {
    description = "Steam Controller Bridge Client";
    serviceConfig = {
      ExecStart = "${controllerBridge}/bin/controller-bridge client --connect forest:45123";
      # If the network blips on connect, retry a couple of times then give up
      Restart = "on-failure";
      RestartSec = 2;
      StartLimitBurst = 3;
      StartLimitIntervalSec = 30;
    };
  };

  users.users.jonathan.extraGroups = [ "input" ];
}
