{
  lib,
  config,
  pkgs,
  ...
}:

with lib // (import ../../../lib.nix { inherit lib; });
let
  cfg = config.dots.desktop.gaming;
in
{
  options.dots.desktop.gaming.moonlight = {
    enable = mkGatedEnable cfg "moonlight";
  };

  config = mkIf cfg.moonlight.enable {
    home.packages = with pkgs; [ moonlight-qt ];
  };
}
