{
  config,
  lib,
  ...
}:

{
  config = lib.mkIf config.dots.desktop.enable {
    # Prefer KDE/Breeze for Qt applications instead of Catppuccin Kvantum.
    catppuccin.kvantum.enable = false;

    # General configures the Qt palette; UiSettings selects the palette used by
    # KDE applications' KColorScheme manager.
    qt.kde.settings.kdeglobals.General.ColorScheme = "BreezeDark";
    qt.kde.settings.kdeglobals.UiSettings.ColorScheme = "BreezeDark";
  };
}
