{
  config,
  lib,
  pkgs,
  ...
}:

with lib // (import ../../../lib.nix { inherit lib; });
let
  cfg = config.dots.desktop;
in
{
  options.dots.desktop = {
    dolphin.enable = mkGatedEnable cfg "Dolphin file manager" // {
      default = true;
    };
  };

  config = mkIf cfg.dolphin.enable {
    home.packages = [
      pkgs.kdePackages.dolphin
    ];

    xdg.mimeApps = {
      enable = true;
      defaultApplications."inode/directory" = "org.kde.dolphin.desktop";
    };
  };
}
