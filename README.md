# eventually

A self-hosted, multi-user task manager that knows how big a task is, when it is due and how it compares to the tasks around it, and uses that to tell each person what to work on next.

- [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md): what it does
- [docs/MILESTONES.md](docs/MILESTONES.md): the order it is built in
- [docs/STACK.md](docs/STACK.md): what it is built with
- [PRODUCT.md](PRODUCT.md) and [DESIGN.md](DESIGN.md): who it is for and how it looks

## Running it

eventually is one container with one volume. It is configured only through environment variables:

| Variable | Default | |
|---|---|---|
| `EVENTUALLY_SECRET_KEY` | (required) | key for signing cookies; a long random value |
| `EVENTUALLY_DATA_DIR` | `/data` | where the database and its backups live |
| `EVENTUALLY_ADMIN_USERNAME`, `EVENTUALLY_ADMIN_PASSWORD` | | the admin account, created on the first start; the admin creates the other accounts |
| `EVENTUALLY_PUBLIC_URL` | | the address people open, such as `https://tasks.example.com`; set it to an `http://` address, such as `http://192.168.1.10:8000`, when the server is reached without HTTPS, or browsers other than on `localhost` won't keep you logged in |

```sh
EVENTUALLY_SECRET_KEY=$(openssl rand -hex 32) \
EVENTUALLY_ADMIN_USERNAME=admin EVENTUALLY_ADMIN_PASSWORD=... docker compose up -d
```

Then open http://localhost:8000. The API is under `/api/v1`, its OpenAPI spec at `/api/openapi.json` and Swagger UI at `/api/docs/`. Clients other than the browser authenticate with a personal API token (`POST /api/v1/tokens`), sent as `Authorization: Bearer <token>`.

The database is backed up every night at 03:00 (UTC in the container) and before an upgrade applies migrations, into `backups/` in the data directory. The newest seven of each are kept. To roll back an upgrade, stop the container, replace `eventually.sqlite3` with the `pre-migration-*` backup and start the previous version.

## Development

Everything needed is in the Nix dev shell: `nix develop` (or direnv with `use flake`). Common commands are recipes in the [justfile](justfile); `just` lists them.

Run the backend and the frontend side by side, in two terminals:

```sh
just dev-server   # Cot dev server on :8000, rebuilt and restarted on every change
just dev-web      # the app on :8080 with live reload, proxying /api to :8000
```

The server embeds the frontend at compile time; the recipes that compile it build the frontend first when there's no build yet (`just web` rebuilds it).

After changing the models in `crates/server/src/models.rs`, `just migrations` generates the migration.

Before pushing, `just ci` runs what CI's check job runs: formatting, the frontend build, clippy, tests and cargo-deny. The browser tests run against a running server: `just run-prod` in one terminal, `just e2e` in another. They create their own users through the admin account, `admin` / `admin` unless `E2E_ADMIN_USERNAME` and `E2E_ADMIN_PASSWORD` say otherwise.

UI strings are in `crates/web/locales/en.json`, not in the code; a key used in the code but missing there is a compile error.

The workspace uses a fork of Cot (docs/STACK.md 6). To work on the fork and eventually together, put a git-ignored `.cargo/config.toml` here that points `cot` at a local checkout:

```toml
[patch.crates-io]
cot = { path = "../cot-eventually/cot" }
```

The fork itself has a dev shell here: run `nix develop ../eventually#cot` in the fork's checkout for stable Rust with Cot's pinned nightly rustfmt, and `#cot-nightly` for its macro UI tests.
