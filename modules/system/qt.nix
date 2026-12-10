{ pkgs, ... }:

{
  qt = {
    enable = true;
    platformTheme = "kde";
    style = "breeze";
  };

  environment.systemPackages = [
    pkgs.kdePackages.qqc2-desktop-style
  ];
}
