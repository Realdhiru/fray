{ pkgs ? import <nixpkgs> {} }:

pkgs.mkShell {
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
}
