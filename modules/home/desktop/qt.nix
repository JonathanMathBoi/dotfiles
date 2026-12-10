{
  config,
  lib,
  ...
}:

{
  config = lib.mkIf config.dots.desktop.enable {
    # Prefer KDE/Breeze for Qt applications instead of Catppuccin Kvantum.
    catppuccin.kvantum.enable = false;

    qt.kde.settings.kdeglobals.General.ColorScheme = "BreezeDark";
  };
}
