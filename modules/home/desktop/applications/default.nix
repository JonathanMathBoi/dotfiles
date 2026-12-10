{ lib, config, ... }:

with lib;
let
  cfg = config.dots.desktop;
in
{
  imports = [
    ./discord.nix
    ./dolphin.nix
    ./xournalpp.nix
    ./zmk-studio.nix
  ];
}
