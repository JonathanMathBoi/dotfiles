{ config, lib, ... }:

{
  config = lib.mkIf config.dots.enable {
    # Follow the Home Manager default: leave GTK4's theme unset unless a
    # specific GTK4 theme is intentionally configured.
    gtk.gtk4.theme = null;
  };
}
