{ lib, ... }:

{
  imports = [
    ../../modules/system/hyprland.nix
    ../../modules/system/qt.nix
    ../../modules/system/xdg-portal.nix
    ../../modules/system/greetd.nix
  ];

  hardware.display.outputs."HDMI-A-5".mode = lib.mkForce "d";
}
