{ ... }:

{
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
