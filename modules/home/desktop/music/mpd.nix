{ config, lib, ... }:

with lib;
let
  cfg = config.dots.desktop.mpd;
in
{
  config = mkIf cfg.enable {
    services.mpd = {
      enable = true;
      musicDirectory = config.xdg.userDirs.music;
      extraConfig = ''
        audio_output {
          type "pipewire"
          name "PipeWire Sound Server"
        }

        ${optionalString cfg.cava.enable ''
          audio_output {
            type "fifo"
            name "Visualizer feed"
            path "/tmp/mpd.fifo"
            format "44100:16:2"
          }
        ''}
      '';
    };

    services.mpdris2 = {
      enable = true;
      settings.Bling = {
        notify = true;

        # Keep mpDris2 from capturing multimedia keys so other applications can receive them.
        mmkeys = false;
      };
    };
  };
}
