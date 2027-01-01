{
  description = "Fluffmind — Nuxt monorepo development environment";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { nixpkgs, flake-utils, ... }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = nixpkgs.legacyPackages.${system};
      in {
        # The agent CLI is the binary's own (`fluffmind note …`, ADR-034 § 2): no package here.
        packages = pkgs.lib.optionalAttrs (system == "x86_64-linux") {
          # The release's Linux desktop build (native window), WebKitGTK from nixpkgs.
          fluffmind-desktop = pkgs.callPackage ./nix/fluffmind-desktop.nix { };
        };

        # `cargo build -p fluffmind-server --features window` on NixOS (WebKitGTK headers).
        devShells = pkgs.lib.optionalAttrs pkgs.stdenv.isLinux {
          window = pkgs.mkShell {
            packages = with pkgs; [ cargo rustc clippy rustfmt pkg-config webkitgtk_4_1 gtk3 libsoup_3 ];
          };
        } // pkgs.lib.optionalAttrs (system == "x86_64-linux") {
          # Builds and signs the Android APK (RELEASING.md § Android).
          android = import ./nix/android-shell.nix { inherit nixpkgs system; };
        } // {
        # Daily Node/pnpm: prefer Mise (mise.toml). This flake remains the hermetic fallback.
        default = pkgs.mkShell {
          packages = with pkgs; [
            nodejs_22
            pnpm
            git
            jq
            docker-compose
            # fluffmind-daemon (ADR-020)
            cargo
            rustc
            clippy
            rustfmt
          ];

          shellHook = ''
            # Prefer nixpkgs pnpm over a project-local corepack shim.
            export PATH="${pkgs.pnpm}/bin:${pkgs.nodejs_22}/bin:$PATH"
            export PNPM_HOME="$PWD/.pnpm"
            export PATH="$PNPM_HOME:$PATH"
            echo "[nix develop] node=$(node --version) pnpm=$(pnpm --version)"
            echo "  pnpm install && pnpm dev"
            echo "  cp .env.example .env  # set VAULT_PATH for apps/web"
          '';
        };
        };
      });
}
