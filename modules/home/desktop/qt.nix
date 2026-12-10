{
  config,
  pkgs,
  lib,
  ...
}:

{
  config = lib.mkIf config.dots.desktop.enable {
    # Prefer KDE/Breeze for Qt applications instead of Catppuccin Kvantum.
    catppuccin.kvantum.enable = false;

    qt = {
      enable = true;
      platformTheme.name = "kde";
      style.name = "breeze";
      kde.settings.kdeglobals.General.ColorScheme = "BreezeDark";
    };

    # The KDE platform integration selects this QQC2 desktop style for QML
    # applications when running outside Plasma.
    home.packages = [
      pkgs.kdePackages.qqc2-desktop-style
    ];
  };
}
