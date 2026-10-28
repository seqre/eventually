# A NixOS VM with the module: the service starts, serves the API and the app, takes the secret key
# and the admin's password from files, and keeps its database in /var/lib/eventually.
# `nix build .#checks.x86_64-linux.nixos -L` runs it.
self:
{ pkgs, ... }:

pkgs.testers.runNixOSTest {
  name = "eventually";

  nodes.machine = {
    imports = [ self.nixosModules.default ];
    services.eventually = {
      enable = true;
      publicUrl = "http://machine:8000";
      secretKeyFile = pkgs.writeText "secret-key" "nixos-test-secret\n";
      admin = {
        username = "admin";
        passwordFile = pkgs.writeText "admin-password" "s3cret\n";
      };
    };
  };

  testScript = ''
    machine.wait_for_unit("eventually.service")
    machine.wait_for_open_port(8000)
    machine.succeed("curl --fail http://127.0.0.1:8000/api/v1/health")
    machine.succeed("curl --fail http://127.0.0.1:8000/ | grep /static/web/")
    log_in = (
        "curl --fail -H 'content-type: application/json' "
        + "-d '{\"username\":\"admin\",\"password\":\"s3cret\"}' "
        + "http://127.0.0.1:8000/api/v1/session"
    )
    machine.succeed(log_in)
    machine.succeed("test -f /var/lib/eventually/eventually.sqlite3")

    # the account outlives a restart
    machine.systemctl("restart eventually.service")
    machine.wait_for_open_port(8000)
    machine.succeed(log_in)
  '';
}
