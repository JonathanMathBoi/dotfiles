{
  lib,
  config,
  pkgs,
  ...
}:

with lib // (import ../../../lib.nix { inherit lib; });
let
  cfg = config.dots.desktop;
in
{
  options.dots.desktop.moonlight.enable = mkGatedEnable cfg "Moonlight game streaming client";

  config = mkIf cfg.moonlight.enable {
    home.packages = [ pkgs.moonlight-qt ];
  };
}
