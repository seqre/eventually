# The NixOS module: eventually as a hardened systemd service, with its database and backups in
# /var/lib/eventually (docs/DEPLOYMENT.md).
self:
{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.services.eventually;
  inherit (lib)
    mkEnableOption
    mkIf
    mkOption
    mkPackageOption
    optional
    optionalAttrs
    types
    ;
in
{
  options.services.eventually = {
    enable = mkEnableOption "eventually, a self-hosted, effort-aware task manager";

    package = mkPackageOption self.packages.${pkgs.stdenv.hostPlatform.system} "eventually" {
      pkgsText = "eventually.packages.\${pkgs.stdenv.hostPlatform.system}";
    };

    listenAddress = mkOption {
      type = types.str;
      default = "127.0.0.1";
      description = "The address to listen on. Keep it local when a reverse proxy serves eventually.";
    };

    port = mkOption {
      type = types.port;
      default = 8000;
      description = "The port to listen on.";
    };

    openFirewall = mkOption {
      type = types.bool;
      default = false;
      description = "Whether to open {option}`port` in the firewall.";
    };

    publicUrl = mkOption {
      type = types.nullOr types.str;
      default = null;
      example = "https://tasks.example.com";
      description = ''
        The address people open. An `http://` address lets browsers keep the login when the server
        is reached without HTTPS, such as `http://192.168.1.10:8000` on a home network.
      '';
    };

    secretKeyFile = mkOption {
      type = types.nullOr types.path;
      default = null;
      example = "/run/secrets/eventually-secret-key";
      description = ''
        A file holding the key that signs the login cookies, a long random value such as the
        output of `openssl rand -hex 32`. It is passed to the service as a systemd credential, so
        it stays out of the Nix store. Either this or `EVENTUALLY_SECRET_KEY` in
        {option}`environmentFile` is required.
      '';
    };

    admin = {
      username = mkOption {
        type = types.nullOr types.str;
        default = null;
        example = "admin";
        description = "The admin account created on the first start; the admin creates the other accounts.";
      };

      passwordFile = mkOption {
        type = types.nullOr types.path;
        default = null;
        description = "A file holding the first admin's password, read on the first start only.";
      };
    };

    autoLoginUser = mkOption {
      type = types.nullOr types.str;
      default = null;
      example = "admin";
      description = ''
        The username of an account browsers are logged in as without the login screen, keeping
        its permissions. Only for a server no one else can reach, or one behind a login of its
        own: anyone who opens it gets that user's session. The account must exist.
      '';
    };

    environmentFile = mkOption {
      type = types.nullOr types.path;
      default = null;
      description = ''
        A file of `EVENTUALLY_*=value` lines for the service, for secrets kept elsewhere, such as
        `EVENTUALLY_SECRET_KEY`.
      '';
    };

    environment = mkOption {
      type = types.attrsOf types.str;
      default = { };
      example = {
        RUST_LOG = "info,eventually=debug";
      };
      description = "More environment variables for the service.";
    };
  };

  config = mkIf cfg.enable {
    assertions = [
      {
        assertion = cfg.secretKeyFile != null || cfg.environmentFile != null;
        message = "services.eventually needs secretKeyFile, or EVENTUALLY_SECRET_KEY in environmentFile.";
      }
      {
        assertion = (cfg.admin.username == null) == (cfg.admin.passwordFile == null);
        message = "services.eventually.admin needs both username and passwordFile.";
      }
    ];

    networking.firewall.allowedTCPPorts = optional cfg.openFirewall cfg.port;

    systemd.services.eventually = {
      description = "eventually task manager";
      wantedBy = [ "multi-user.target" ];
      wants = [ "network-online.target" ];
      after = [ "network-online.target" ];

      environment = {
        EVENTUALLY_DATA_DIR = "/var/lib/eventually";
      }
      // optionalAttrs (cfg.publicUrl != null) { EVENTUALLY_PUBLIC_URL = cfg.publicUrl; }
      // optionalAttrs (cfg.secretKeyFile != null) {
        EVENTUALLY_SECRET_KEY_FILE = "%d/secret_key";
      }
      // optionalAttrs (cfg.admin.username != null) {
        EVENTUALLY_ADMIN_USERNAME = cfg.admin.username;
        EVENTUALLY_ADMIN_PASSWORD_FILE = "%d/admin_password";
      }
      // optionalAttrs (cfg.autoLoginUser != null) { EVENTUALLY_AUTO_LOGIN_USER = cfg.autoLoginUser; }
      // cfg.environment;

      serviceConfig = {
        ExecStart = "${lib.getExe cfg.package} --config production --listen ${cfg.listenAddress}:${toString cfg.port}";
        Restart = "on-failure";
        DynamicUser = true;
        StateDirectory = "eventually";
        StateDirectoryMode = "0700";
        WorkingDirectory = "/var/lib/eventually";
        UMask = "0077";
        LoadCredential =
          optional (cfg.secretKeyFile != null) "secret_key:${cfg.secretKeyFile}"
          ++ optional (cfg.admin.passwordFile != null) "admin_password:${cfg.admin.passwordFile}";
        EnvironmentFile = optional (cfg.environmentFile != null) cfg.environmentFile;

        # hardening
        CapabilityBoundingSet = "";
        AmbientCapabilities = "";
        NoNewPrivileges = true;
        LockPersonality = true;
        MemoryDenyWriteExecute = true;
        PrivateDevices = true;
        PrivateTmp = true;
        PrivateUsers = true;
        ProcSubset = "pid";
        ProtectClock = true;
        ProtectControlGroups = true;
        ProtectHome = true;
        ProtectHostname = true;
        ProtectKernelLogs = true;
        ProtectKernelModules = true;
        ProtectKernelTunables = true;
        ProtectProc = "invisible";
        ProtectSystem = "strict";
        RemoveIPC = true;
        RestrictAddressFamilies = [
          "AF_INET"
          "AF_INET6"
          "AF_UNIX"
        ];
        RestrictNamespaces = true;
        RestrictRealtime = true;
        RestrictSUIDSGID = true;
        SystemCallArchitectures = "native";
        SystemCallFilter = [
          "@system-service"
          "~@privileged"
          "~@resources"
        ];
      };
    };
  };
}
