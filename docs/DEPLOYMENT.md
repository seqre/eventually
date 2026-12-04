# Deploying eventually

eventually is one program that serves the API and the web app and keeps everything in one SQLite file. Running it means running that program somewhere with a directory to write to, a secret key, and usually HTTPS in front of it. It needs little: a small VPS, a home server or a Raspberry Pi is enough.

There are four ways to run it:

- [Docker Compose](#docker-compose): the simplest, on any machine with Docker.
- [Docker Compose with HTTPS](#docker-compose-with-https): the same, with Caddy in front getting certificates on its own, for a server on the internet.
- [NixOS](#nixos): a module that runs it as a hardened systemd service.
- [The binary with systemd](#the-binary-with-systemd): the static binary from a release, on any Linux.

## Configuration

eventually is configured only through environment variables:

| Variable | Default | |
|---|---|---|
| `EVENTUALLY_SECRET_KEY` | (required) | the key that signs the login cookies: a long random value, such as the output of `openssl rand -hex 32`. Changing it logs everyone out. |
| `EVENTUALLY_SECRET_KEY_FILE` | | a file holding the secret key, in place of `EVENTUALLY_SECRET_KEY`, for Docker secrets and systemd credentials |
| `EVENTUALLY_DATA_DIR` | `/data` | the directory of the database (`eventually.sqlite3`) and its backups (`backups/`) |
| `EVENTUALLY_PUBLIC_URL` | | the address people open, such as `https://tasks.example.com`. Set it to an `http://` address, such as `http://192.168.1.10:8000`, when the server is reached without HTTPS, or browsers other than on `localhost` won't keep you logged in. |
| `EVENTUALLY_ADMIN_USERNAME`, `EVENTUALLY_ADMIN_PASSWORD` | | the admin account, created on the first start when there is no admin yet; the admin creates the other accounts. They can be removed once the account exists. |
| `EVENTUALLY_ADMIN_PASSWORD_FILE` | | a file holding the admin's password, in place of `EVENTUALLY_ADMIN_PASSWORD` |
| `EVENTUALLY_AUTO_LOGIN_USER` | | the username of an account browsers are logged in as without the login screen; see [Logging in automatically](#logging-in-automatically) |
| `TZ` | the system's | the time zone of the nightly backup at 03:00, such as `Europe/Warsaw`; UTC in the container unless set |
| `RUST_LOG` | `info` | how much is logged, such as `info,eventually=debug` |

A trailing line break in a `_FILE` file is ignored. When both a variable and its `_FILE` variant are set, the variable wins.

The command line sets where it listens: `eventually --config production --listen 0.0.0.0:8000`. The container and the service files below already pass it. `--config production` is what makes eventually read the variables above; without it, it reads `config/dev.toml` for development.

## Docker Compose

From a checkout, `compose.yml` builds the image and runs it with a named volume for the data:

```sh
EVENTUALLY_SECRET_KEY=$(openssl rand -hex 32) \
EVENTUALLY_ADMIN_USERNAME=admin EVENTUALLY_ADMIN_PASSWORD=... docker compose up -d
```

Keep the secret key: put the variables in a `.env` file next to `compose.yml` (Compose reads it on its own) so the next `docker compose up` uses the same key.

Then open http://localhost:8000 and log in as the admin. To reach it from other machines without HTTPS, such as on a home network, also set `EVENTUALLY_PUBLIC_URL=http://<the server's address>:8000`.

Without Compose:

```sh
docker build -t eventually .
docker run -d --name eventually -p 8000:8000 -v eventually-data:/data \
  -e EVENTUALLY_SECRET_KEY=... -e EVENTUALLY_ADMIN_USERNAME=admin -e EVENTUALLY_ADMIN_PASSWORD=... \
  --restart unless-stopped eventually
```

The image runs as an unprivileged user (uid 65532) on distroless, has one volume, `/data`, and listens on port 8000. A published release image (see [Releases](#releases)) can be used in place of building it: `ghcr.io/<owner>/eventually:<version>`.

## Docker Compose with HTTPS

[deploy/compose.https.yml](../deploy/compose.https.yml) runs eventually behind [Caddy](https://caddyserver.com), which gets and renews a Let's Encrypt certificate on its own. You need a domain name pointing at the server, and ports 80 and 443 open.

1. In `deploy/Caddyfile`, replace `tasks.example.com` with your address.
2. In `deploy/`, write the secret key to a file: `openssl rand -hex 32 > secret_key`. The container reads it as a Docker secret, so the file has to be readable by its user; keep it private by making the directory private instead (`chmod 700 deploy`).
3. Start both:

   ```sh
   cd deploy
   EVENTUALLY_PUBLIC_URL=https://tasks.example.com \
   EVENTUALLY_ADMIN_USERNAME=admin EVENTUALLY_ADMIN_PASSWORD=... \
   docker compose -f compose.https.yml up -d
   ```

eventually itself isn't published on a port here; only Caddy is. `EVENTUALLY_IMAGE=ghcr.io/<owner>/eventually:<version>` uses a release image instead of building one.

## NixOS

The flake provides a NixOS module. Add the flake to your system's inputs and import the module:

```nix
{
  inputs.eventually.url = "github:<owner>/eventually";

  outputs = { nixpkgs, eventually, ... }: {
    nixosConfigurations.server = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        eventually.nixosModules.default
        ./configuration.nix
      ];
    };
  };
}
```

Then, in the configuration:

```nix
{
  services.eventually = {
    enable = true;
    publicUrl = "https://tasks.example.com";
    # a file outside the Nix store, e.g. from agenix or sops-nix
    secretKeyFile = "/run/secrets/eventually-secret-key";
    admin = {
      username = "admin";
      passwordFile = "/run/secrets/eventually-admin-password";
    };
  };

  services.caddy = {
    enable = true;
    virtualHosts."tasks.example.com".extraConfig = ''
      reverse_proxy 127.0.0.1:8000
    '';
  };
  networking.firewall.allowedTCPPorts = [ 80 443 ];
}
```

The module's options:

| Option | Default | |
|---|---|---|
| `enable` | `false` | run eventually |
| `package` | the flake's `eventually` | the package to run |
| `listenAddress`, `port` | `127.0.0.1`, `8000` | where it listens; keep it local behind a reverse proxy |
| `openFirewall` | `false` | open `port` in the firewall, for reaching it without a proxy |
| `publicUrl` | `null` | `EVENTUALLY_PUBLIC_URL` |
| `secretKeyFile` | `null` | the secret key's file, passed as a systemd credential |
| `admin.username`, `admin.passwordFile` | `null` | the first admin account |
| `environmentFile` | `null` | a file of `KEY=value` lines, such as `EVENTUALLY_SECRET_KEY=...`, in place of `secretKeyFile` |
| `environment` | `{ }` | more variables, such as `RUST_LOG` |

The service runs as a dynamic user under systemd's sandboxing, with the database and its backups in `/var/lib/eventually` (`/var/lib/private/eventually` on disk). The flake also has `overlays.default`, which adds `pkgs.eventually`, and `nix build` builds the binary on its own.

## The binary with systemd

Each release has static Linux binaries for x86_64 and aarch64 (see [Releases](#releases)); they run on any distribution. [deploy/eventually.service](../deploy/eventually.service) runs one as a sandboxed systemd service:

```sh
install -m 755 eventually-x86_64-linux-musl /usr/local/bin/eventually
install -d -m 700 /etc/eventually
openssl rand -hex 32 > /etc/eventually/secret_key
cp deploy/eventually.service /etc/systemd/system/
systemctl daemon-reload
```

For the first start, uncomment the admin lines in the unit and write the password to `/etc/eventually/admin_password`. Put `EVENTUALLY_PUBLIC_URL=...` and other variables in `/etc/eventually/env`. Then `systemctl enable --now eventually`.

It listens on `127.0.0.1:8000`, for a reverse proxy on the same machine. The database and its backups are in `/var/lib/eventually`.

## HTTPS and reverse proxies

Serve eventually over HTTPS whenever it is reachable from the internet: the login cookie and the API tokens travel with every request. eventually doesn't do TLS itself; a reverse proxy in front does. Set `EVENTUALLY_PUBLIC_URL` to the `https://` address.

Caddy needs one line, as in [deploy/Caddyfile](../deploy/Caddyfile). With nginx, after getting a certificate (for example with certbot):

```nginx
server {
    listen 443 ssl;
    listen [::]:443 ssl;
    http2 on;
    server_name tasks.example.com;

    ssl_certificate     /etc/letsencrypt/live/tasks.example.com/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/tasks.example.com/privkey.pem;

    location / {
        proxy_pass http://127.0.0.1:8000;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }
}
```

eventually has to be served at the root of its address (`https://tasks.example.com/`), not under a path.

## Logging in automatically

When you're the only one using the server, or it sits behind something with a login of its own, such as Tailscale, a VPN or a reverse proxy with Authelia or Authentik, the login screen is one step too many. Set `EVENTUALLY_AUTO_LOGIN_USER` to a username, and a browser that isn't logged in is logged in as that user when it opens eventually.

- The user keeps their own permissions: an admin can do everything, anyone else only what they could after logging in. On a fresh install it can name the admin from `EVENTUALLY_ADMIN_USERNAME`, who is created first.
- The other accounts still work. Logging out shows the login screen in that browser, and it stays there until someone logs in with a password or picks "Continue as …" to go back to the user.
- The API still needs a login or an API token, so scripts work as before. That doesn't protect anything: anyone who can open the server's address gets a session as that user, and with it everything the user can do. Don't turn it on for a server reachable from the internet without a login in front of it. Requests that other websites' pages make can't use it.
- The server doesn't start if there is no account with that username. While the account is deactivated, browsers get the login screen.

## Backups

eventually backs the database up on its own, into `backups/` in the data directory:

- every night at 03:00 in the server's time zone (`TZ`), as `nightly-*.sqlite3`;
- before an upgrade applies database migrations, as `pre-migration-*.sqlite3`.

The newest seven of each are kept. Each is a complete, consistent copy of the database, written while eventually runs.

These copies are on the same disk as the database, so copy the `backups` directory somewhere else as well, such as with restic, borg or rsync on a timer. With Docker, the volume's directory is in `docker volume inspect eventually-data` (`Mountpoint`); with NixOS and systemd it is `/var/lib/eventually/backups`.

To restore one:

1. Stop eventually (`docker compose down`, or `systemctl stop eventually`).
2. In the data directory, remove `eventually.sqlite3`, `eventually.sqlite3-wal` and `eventually.sqlite3-shm`, and copy the backup in its place as `eventually.sqlite3`.
3. Start eventually again.

## Upgrades

An upgrade is a new version of the program on the same data directory. On its first start, the new version applies its database migrations, after writing a `pre-migration-*` backup.

- **Compose from a checkout:** `git pull`, then `docker compose up --build -d`.
- **Release image:** change the version in `EVENTUALLY_IMAGE` or your `docker run`, pull and start it again.
- **NixOS:** `nix flake update eventually`, then `nixos-rebuild switch`.
- **Binary:** replace `/usr/local/bin/eventually` and `systemctl restart eventually`.

To roll back an upgrade, stop eventually, restore the `pre-migration-*` backup it wrote (see [Backups](#backups)), and start the previous version. Changes made after the upgrade are lost.

## Monitoring

- `GET /api/v1/health` answers `{"status":"ok"}` while the server runs, for an uptime monitor.
- Logs go to standard output: `docker compose logs eventually`, or `journalctl -u eventually`. `RUST_LOG` sets how much is logged.
- `eventually --config production check` checks the configuration and that the database opens, with the same variables as the server.

## Releases

Pushing a version tag such as `v0.2.0` to GitHub runs [.github/workflows/release.yml](../.github/workflows/release.yml), which:

- builds the image for amd64 and arm64 and publishes it to the GitHub container registry as `ghcr.io/<owner>/eventually`, tagged `0.2.0`, `0.2` and `latest`;
- creates a GitHub release with the static binaries, `eventually-x86_64-linux-musl` and `eventually-aarch64-linux-musl`, and their `SHA256SUMS`.

## Building it yourself

The server embeds the web app, so the web app is built first. Any of these builds everything:

- `docker build -t eventually .` builds the image; `docker build --target binary --output dist .` writes just the static binary to `dist/`.
- `nix build` builds the binary into `result/bin/eventually`.
- `just build`, in the dev shell (`nix develop`), builds it into `target/release/eventually`.
