{ pkgs, ... }:

{
  xdg.portal = {
    enable = true;

    extraPortals = [
      pkgs.kdePackages.xdg-desktop-portal-kde
    ];

    config.common = {
      # Prefer Hyprland for its supported interfaces, with KDE as a fallback.
      default = [
        "hyprland"
        "kde"
      ];

      "org.freedesktop.impl.portal.FileChooser" = "kde";
    };
  };

  environment.systemPackages = [
    pkgs.kdePackages.breeze-icons
  ];
}
