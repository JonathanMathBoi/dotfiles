{ lib, config, ... }:

with lib // (import ../../lib.nix { inherit lib; });
let
  cfg = config.dots.desktop;
  dotsCfg = config.dots;
in
{
  imports = [
    ./hyprland.nix
    ./appearance.nix
    ./cursor.nix
    ./gtk.nix
    ./hyprpaper.nix
    ./qt.nix

    ./idle
    ./lock

    ./mpris.nix

    # TODO: Switch from waybar to AGS
    ./waybar.nix
    ./dunst.nix

    ./terminals
    ./browsers
    ./music
    ./applications
    ./creative
    ./gaming
    ./launchers
  ];

  options.dots.desktop = {
    enable = mkGatedEnable dotsCfg "desktop environment";

    formFactor = mkOption {
      type = types.enum [
        "desktop"
        "mobile"
      ];
      default = "desktop";
      description = "The device form factor. Use 'mobile' for shorter idle timeouts to conserve battery.";
    };
  };

  config = mkIf cfg.enable {
    # Help with some apps to run in wayland rather then XWayland
    systemd.user.sessionVariables = {
      NIXOS_OZONE_WL = "1";
    };

  };
}
