{
  pkgs,
  ...
}:

{
  imports = [
    ./disko.nix
    ./persistence.nix
    ./users.nix
    ./samba.nix
    ./plex.nix
    ./forgejo.nix
    ./headless-laptop.nix
    ./nut.nix
    ./nginx.nix
    ./hardware-configuration.nix
    ../../modules/system/initrd-ssh-unlock.nix
    ../../modules/system/systemd-boot.nix
    ../../modules/system/common.nix
    ../../modules/system/networkmanager.nix
    ../../modules/system/sshd.nix
    ../../modules/system/docker.nix
    ../../modules/system/tailscale.nix
  ];

  networking.hostName = "jungle";

  boot.kernelPackages = pkgs.linuxPackages_latest;

  # Ethernet driver for ssh durring boot
  boot.initrd.availableKernelModules = [ "e1000e" ];

  # Static IP to make sure we can connect to enter LUKS key
  boot.kernelParams = [ "ip=192.168.86.25::192.168.86.1:255.255.255.0:jungle:eno1:none" ];

  systemd.tmpfiles.rules = [
    "d /persist/etc/luks-keys 0700 root root - -"
  ];

  sops.age.sshKeyPaths = [ "/persist/etc/ssh/ssh_host_ed25519_key" ];

  # This option defines the first version of NixOS installed on this machine.
  system.stateVersion = "25.11";
}
