{
  description = "Fast pager for reading, selecting and copying text with the keyboard or mouse";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      inherit (nixpkgs) lib;
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];

      # A flake has no tags to describe: the last release is the first
      # heading of CHANGELOG.md, and the commit tells builds since it apart.
      release = lib.pipe ./CHANGELOG.md [
        builtins.readFile
        (lib.splitString "\n")
        (lib.findFirst (lib.hasPrefix "## v") (throw "CHANGELOG.md names no release"))
        (lib.splitString " ")
        (words: builtins.elemAt words 1)
      ];
      version = "${release}+${self.shortRev or self.dirtyShortRev or "dirty"}";

      package =
        {
          rustPlatform,
          installShellFiles,
          bashInteractive,
          git,
          mandoc,
        }:
        rustPlatform.buildRustPackage {
          pname = "vedi";
          version = lib.removePrefix "v" version;

          src = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.difference ./. (
              lib.fileset.unions [
                ./site
                ./docs/media
              ]
            );
          };
          cargoLock.lockFile = ./Cargo.lock;

          env.VEDI_VERSION = version;

          cargoBuildFlags = [
            "-p"
            "vedi"
          ];
          cargoTestFlags = [
            "-p"
            "vedi"
          ];

          # An install does not build the tests, which take longer to compile
          # than vedi; `nix flake check` does.
          doCheck = false;

          nativeBuildInputs = [ installShellFiles ];
          # Tests that run vedi under git and lint the man page skip without
          # them. The stdenv's bash is built without `complete`, which the
          # completion test calls.
          nativeCheckInputs = [
            bashInteractive
            git
            mandoc
          ];

          postInstall = ''
            installManPage vedi/man/vedi.1
            installShellCompletion vedi/completions/{vedi.bash,vedi.fish,_vedi}
          '';

          meta = {
            description = "Fast pager for reading, selecting and copying text with the keyboard or mouse";
            homepage = "https://vedi.dlh.dev/";
            license = lib.licenses.gpl3Only;
            mainProgram = "vedi";
            platforms = lib.platforms.unix;
          };
        };
    in
    {
      packages = lib.genAttrs systems (system: rec {
        vedi = nixpkgs.legacyPackages.${system}.callPackage package { };
        default = vedi;
      });

      checks = lib.genAttrs systems (system: {
        vedi = self.packages.${system}.vedi.overrideAttrs { doCheck = true; };
      });
    };
}
