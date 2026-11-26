{
  description = "fray - AI music stem separation in your terminal";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs { inherit system; };
      in
      {
        packages.default = pkgs.rustPlatform.buildRustPackage {
          pname = "fray";
          version = "0.1.0";
          src = ./.;
          cargoLock = {
            lockFile = ./Cargo.lock;
          };
          nativeBuildInputs = [ pkgs.pkg-config pkgs.gcc pkgs.makeWrapper ];
          buildInputs = [ pkgs.alsa-lib pkgs.openssl pkgs.onnxruntime ];

          postFixup = ''
            wrapProgram $out/bin/fray \
              --prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath [ pkgs.onnxruntime pkgs.alsa-lib pkgs.openssl ]}
          '';
        };

        devShells.default = pkgs.mkShell {
          nativeBuildInputs = [
            pkgs.cargo
            pkgs.rustc
            pkgs.pkg-config
            pkgs.gcc
          ];
          buildInputs = [
            pkgs.alsa-lib
            pkgs.openssl
            pkgs.onnxruntime
          ];
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath [
            pkgs.alsa-lib
            pkgs.openssl
            pkgs.onnxruntime
          ];
        };
      }
    );
}
