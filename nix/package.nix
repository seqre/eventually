# The eventually binary with the frontend embedded (docs/STACK.md 4): Trunk builds the frontend into
# crates/server/static/web first, then Cargo builds the server, which embeds it.
{
  lib,
  makeRustPlatform,
  toolchain,
  trunk,
  wasm-bindgen-cli,
  binaryen,
}:

let
  rustPlatform = makeRustPlatform {
    cargo = toolchain;
    rustc = toolchain;
  };
  manifest = lib.importTOML ../Cargo.toml;
in
rustPlatform.buildRustPackage {
  pname = "eventually";
  inherit (manifest.workspace.package) version;

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../rust-toolchain.toml
      (lib.fileset.difference ../crates (lib.fileset.maybeMissing ../crates/server/static/web))
    ];
  };

  cargoLock = {
    lockFile = ../Cargo.lock;
    # The Cot fork is a git dependency pinned by Cargo.lock; fetching it by that commit keeps the
    # package building after every fork update without a hash to bump.
    allowBuiltinFetchGit = true;
  };

  nativeBuildInputs = [
    trunk
    wasm-bindgen-cli
    binaryen
  ];

  preBuild = ''
    # Trunk keeps its cache under $HOME
    export HOME="$TMPDIR"
    (cd crates/web && trunk build --release --offline)
  '';

  cargoBuildFlags = [
    "-p"
    "eventually"
  ];

  # The tests run in CI through the dev shell (`just ci`).
  doCheck = false;

  meta = {
    description = "A self-hosted, effort-aware task manager";
    mainProgram = "eventually";
    license = lib.licenses.mit;
    platforms = lib.platforms.unix;
  };
}
