{ config, lib, ... }:

{
  config = lib.mkIf config.dots.desktop.enable {
    dconf.settings = {
      "org/gnome/desktop/interface".color-scheme = "prefer-dark";
    };
  };
}
