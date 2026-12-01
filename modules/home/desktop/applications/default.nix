{ lib, config, ... }:

with lib;
let
  cfg = config.dots.desktop;
in
{
  imports = [
    ./discord.nix
    ./moonlight.nix
    ./xournalpp.nix
    ./zmk-studio.nix
  ];
}
