{ pkgs, ... }:

let
  controllerBridge = pkgs.callPackage ../../pkgs/controller-bridge { };
in
{
  imports = [
    ./persistence.nix
    ./framework-12
    ../../modules/system/systemd-boot.nix
    ../../modules/system/common.nix
    ../../modules/system/networkmanager.nix
    ../../modules/system/sshd.nix
    ../../modules/system/udisks.nix
    ../../modules/system/pipewire.nix
    ../../modules/system/bluetooth.nix
    ../../modules/system/hyprland.nix
    ../../modules/system/qt.nix
    ../../modules/system/xdg-portal.nix
    ../../modules/system/greetd.nix
    ../../modules/system/tailscale.nix

    ../../modules/system/nas-mount.nix

    ../../keyboards/v1_ultra/udev-rules.nix
  ];

  networking.hostName = "meadow";

  environment.systemPackages = [
    (pkgs.callPackage ../../pkgs/controller-bridge { })
  ];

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

  hardware.sensor.iio.enable = true;

  # TODO: Add HRM and custom keyboard layout to mirror Lily58
  # Use Kanata

  hardware.ledger.enable = true;

  # Power management
  services.power-profiles-daemon.enable = true;
  # Disabled since power-profiles-daemon is the new standard way to deal with that
  services.tlp.enable = false;

  # Prevent an acidental power button press from shutting the whole system down
  services.logind.settings.Login = {
    HandlePowerKey = "ignore";
    HandlePowerKeyLongPress = "reboot";
  };
  # TODO: Consider adding Hyprland handling of power key

  sops.age.sshKeyPaths = [ "/persist/etc/ssh/ssh_host_ed25519_key" ];

  # TODO: Configure remote building with forest

  # This option defines the first version of NixOS you have installed on this particular machine,
  # and is used to maintain compatibility with application data (e.g. databases) created on older NixOS versions.
  #
  # Most users should NEVER change this value after the initial install, for any reason,
  # even if you've upgraded your system to a new NixOS release.
  #
  # This value does NOT affect the Nixpkgs version your packages and OS are pulled from,
  # so changing it will NOT upgrade your system - see https://nixos.org/manual/nixos/stable/#sec-upgrading for how
  # to actually do that.
  #
  # This value being lower than the current NixOS release does NOT mean your system is
  # out of date, out of support, or vulnerable.
  #
  # Do NOT change this value unless you have manually inspected all the changes it would make to your configuration,
  # and migrated your data accordingly.
  #
  # For more information, see `man configuration.nix` or https://nixos.org/manual/nixos/stable/options#opt-system.stateVersion .
  system.stateVersion = "25.11"; # Did you read the comment?
}
