{ ... }:

{
  # TEMPORARY: Bootstrap the persistent state directories before the
  # Impermanence mount overlays /var/lib/forgejo. Remove after Forgejo has
  # successfully started once and these directories exist on /persist.
  systemd.tmpfiles.rules = [
    "d /persist/var/lib/forgejo 0750 forgejo forgejo - -"
    "z /persist/var/lib/forgejo 0750 forgejo forgejo - -"
    "d /persist/var/lib/forgejo/custom 0750 forgejo forgejo - -"
    "z /persist/var/lib/forgejo/custom 0750 forgejo forgejo - -"
    "d /persist/var/lib/forgejo/custom/conf 0750 forgejo forgejo - -"
    "z /persist/var/lib/forgejo/custom/conf 0750 forgejo forgejo - -"
  ];

  services.forgejo = {
    enable = true;
    stateDir = "/var/lib/forgejo";
    database.type = "sqlite3";

    settings = {
      server = {
        DOMAIN = "git.hyrulelabs.com";
        ROOT_URL = "https://git.hyrulelabs.com/";
        HTTP_ADDR = "127.0.0.1";
        SSH_DOMAIN = "git.hyrulelabs.com";
        SSH_PORT = 2223;
        SSH_LISTEN_PORT = 2223;
        START_SSH_SERVER = true;
      };

      service.DISABLE_REGISTRATION = true;
    };
  };
}
