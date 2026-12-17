# Edit this configuration file to define what should be installed on
# your system. Help is available in the configuration.nix(5) man page, on
# https://search.nixos.org/options and in the NixOS manual (`nixos-help`).

{
  config,
  pkgs,
  ...
}:

{
  imports = [
    ./disko.nix
    ./persistence.nix
    ./hardware-configuration.nix
    ../../modules/system/initrd-ssh-unlock.nix
    ./intel-a750.nix
    ./streaming.nix
    ./ollama.nix
    ../../modules/system/systemd-boot.nix
    ../../modules/system/common.nix
    ../../modules/system/networkmanager.nix
    ../../modules/system/sshd.nix
    ../../modules/system/udisks.nix
    ../../modules/system/docker.nix
    ../../modules/system/libvirtd.nix
    ../../modules/system/pipewire.nix
    ../../modules/system/bluetooth.nix
    ../../modules/system/steam.nix
    ../../modules/system/wivrn.nix
    ../../modules/system/tailscale.nix

    ../../modules/system/nas-mount.nix

    ../../keyboards/v1_ultra/udev-rules.nix
  ];

  specialisation.graphical.configuration = {
    imports = [ ./graphical.nix ];
    home-manager.users.jonathan.imports = [ ./graphical-home.nix ];
  };

  # Use latest kernel.
  boot.kernelPackages = pkgs.linuxPackages_latest;

  environment.systemPackages = [
    (pkgs.callPackage ../../pkgs/controller-bridge { })
  ];

  services.udev.extraRules = ''
    # Allow controller-bridge to create the virtual Steam Controller.
    KERNEL=="uhid", SUBSYSTEM=="misc", MODE="0660", GROUP="input", TAG+="uaccess"
  '';

  # Wired Ethernet for initrd SSH unlock.
  boot.initrd.availableKernelModules = [ "r8169" ];
  boot.initrd.systemd.network.networks."10-enp8s0" = {
    enable = true;
    matchConfig.Name = "enp8s0";
    DHCP = "ipv4";
  };
  networking.interfaces.enp8s0.wakeOnLan = {
    enable = true;
    policy = [ "magic" ];
  };

  networking.hostName = "forest";

  # For VR hotspot
  networking.firewall = {
    trustedInterfaces = [ "wlo1" ];
  };

  hardware.enableRedistributableFirmware = true;

  systemd.tmpfiles.rules = [
    "d /home/jonathan/.local/share/Steam 0755 jonathan users - -"
  ];

  boot.loader.systemd-boot = {
    windows = {
      "11" = {
        title = "Windows 11";
        efiDeviceHandle = "FS1";
      };
    };
  };

  sops.age.sshKeyPaths = [ "/persist/etc/ssh/ssh_host_ed25519_key" ];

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
