{ lib, pkgs, ... }:

{
  services.ollama = {
    enable = true;
    package = pkgs.ollama-vulkan;
    user = "ollama";
    group = "ollama";
  };

  # The ollama NixOS module defaults DynamicUser to true, which conflicts with
  # /var/lib/ollama being a separate subvolume mount point.
  # mkForce is used here to override the default and allow the service to manage
  # its data on the pre-existing subvolume.
  systemd.services.ollama.serviceConfig.DynamicUser = lib.mkForce false;

  systemd.tmpfiles.rules = [
    "d /var/lib/ollama 0750 ollama ollama - -"
    "d /var/lib/ollama/models 0750 ollama ollama - -"
  ];
}
