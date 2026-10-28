{
  description = "eventually: a self-hosted, effort-aware task manager";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
    }:
    let
      inherit (nixpkgs) lib;
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forAllSystems =
        f:
        lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
            }
          )
        );

      toolchainFor = pkgs: pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;

      # The `cot` dependency is patched to the Cot fork (docs/STACK.md 6.2). cot-cli is built from the
      # exact commit Cargo.lock pins, so `cot migration make` matches the ORM the server is built with.
      cotSource =
        let
          lockFile = ./Cargo.lock;
          lock = builtins.fromTOML (builtins.readFile lockFile);
          isForkedCot = p: p.name == "cot" && lib.hasPrefix "git+" (p.source or "");
          cot = lib.findFirst isForkedCot null (lock.package or [ ]);
          parts = builtins.match "git\\+([^?#]+)(\\?[^#]*)?#([0-9a-f]+)" cot.source;
        in
        if builtins.pathExists lockFile && cot != null then
          {
            inherit (cot) version;
            src = builtins.fetchGit {
              url = builtins.elemAt parts 0;
              rev = builtins.elemAt parts 2;
              allRefs = true;
            };
          }
        else
          null;

      # nixpkgs still ships Trunk 0.21; docs/STACK.md 3.1 uses 0.22.
      trunkFor =
        pkgs:
        pkgs.rustPlatform.buildRustPackage (finalAttrs: {
          pname = "trunk";
          version = "0.22.0";
          src = pkgs.fetchFromGitHub {
            owner = "trunk-rs";
            repo = "trunk";
            rev = "v${finalAttrs.version}";
            hash = "sha256-T4RleP+wHReYjzK+/I0hFIbLd+YucTiVuoikEUk9eGc=";
          };
          cargoHash = "sha256-fwkEdoB7Dubhu19x44xn+8BMdp0RBHqSsrzZh+PSuss=";
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = [ pkgs.openssl ];
          doCheck = false;
          meta.mainProgram = "trunk";
        });

      # The nightly Cot's CI pins (`_RUST_NIGHTLY` in its .github/workflows/rust.yml), for rustfmt
      # and the macro UI tests.
      cotNightlyFor = pkgs: pkgs.rust-bin.nightly."2026-10-17";

      cotCliFor =
        pkgs:
        let
          toolchain = toolchainFor pkgs;
          rustPlatform = pkgs.makeRustPlatform {
            cargo = toolchain;
            rustc = toolchain;
          };
        in
        rustPlatform.buildRustPackage {
          pname = "cot-cli";
          inherit (cotSource) version src;
          cargoLock.lockFile = "${cotSource.src}/Cargo.lock";
          cargoBuildFlags = [
            "-p"
            "cot-cli"
          ];
          doCheck = false;
        };

      eventuallyFor =
        pkgs:
        pkgs.callPackage ./nix/package.nix {
          toolchain = toolchainFor pkgs;
          trunk = trunkFor pkgs;
        };
    in
    {
      packages = forAllSystems (
        pkgs:
        let
          eventually = eventuallyFor pkgs;
        in
        {
          default = eventually;
          inherit eventually;
          trunk = trunkFor pkgs;
        }
        // lib.optionalAttrs (cotSource != null) {
          cot-cli = cotCliFor pkgs;
        }
      );

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          packages = [
            (toolchainFor pkgs)
            (trunkFor pkgs)
            pkgs.wasm-bindgen-cli
            pkgs.binaryen
            pkgs.cargo-nextest
            pkgs.cargo-deny
            pkgs.cargo-insta
            pkgs.bacon
            pkgs.just
            pkgs.nodejs
          ]
          ++ lib.optional (cotSource != null) (cotCliFor pkgs);

          PLAYWRIGHT_BROWSERS_PATH = pkgs.playwright-driver.browsers;
          PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS = "true";
        };

        # For working on the Cot fork (docs/STACK.md 6), whichever branch is checked out there:
        # `nix develop ../eventually#cot` in the fork. Cot's rustfmt.toml uses unstable options, so
        # `cargo fmt` runs Cot's pinned nightly rustfmt; everything else runs on stable.
        cot = pkgs.mkShell {
          packages = [
            (pkgs.rust-bin.stable.latest.default.override { extensions = [ "rust-src" ]; })
            pkgs.cargo-nextest
            # for the TLS of Cot's email and redis features
            pkgs.pkg-config
            pkgs.openssl
          ];
          RUSTFMT = "${(cotNightlyFor pkgs).minimal.override { extensions = [ "rustfmt" ]; }}/bin/rustfmt";
          # Cot's snapshot tests expect temporary files under /tmp; `nix develop` sets its own TMPDIR
          # after the shell's variables, so this has to be a hook
          shellHook = "export TMPDIR=/tmp";
        };

        # Cot's macro UI tests (`cargo test -p cot_macros --test tests`, and
        # `cargo test -p cot --all-features --test compile_tests`) compare nightly diagnostics.
        cot-nightly = pkgs.mkShell {
          packages = [
            (cotNightlyFor pkgs).default
            pkgs.pkg-config
            pkgs.openssl
          ];
          shellHook = "export TMPDIR=/tmp";
        };
      });

      overlays.default = final: _prev: {
        eventually = self.packages.${final.stdenv.hostPlatform.system}.eventually;
      };

      nixosModules.default = import ./nix/module.nix self;

      checks = lib.genAttrs [ "x86_64-linux" "aarch64-linux" ] (system: {
        inherit (self.packages.${system}) eventually;
        nixos = import ./nix/test.nix self { pkgs = nixpkgs.legacyPackages.${system}; };
      });

      formatter = forAllSystems (pkgs: pkgs.nixfmt);
    };
}
