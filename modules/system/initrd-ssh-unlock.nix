{
  config,
  lib,
  ...
}:

{
  # Allows the LUKS password to be entered over SSH during initrd.
  boot.initrd.network = {
    enable = true;
    ssh = {
      enable = true;
      port = 2222;
      authorizedKeys = config.users.users.jonathan.openssh.authorizedKeys.keys;
      hostKeys = [ "/etc/ssh/ssh_host_ed25519_key" ];
    };
  };

  boot.initrd.secrets = {
    "/etc/ssh/ssh_host_ed25519_key" = lib.mkForce "/persist/etc/ssh/ssh_host_ed25519_key";
  };
}
