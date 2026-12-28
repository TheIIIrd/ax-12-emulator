{ pkgs ? import <nixpkgs> {} , withGpasm ? true }:
pkgs.mkShell {
  packages = with pkgs; [ cargo rustc clippy rustfmt pkg-config alsa-lib ] ++ pkgs.lib.optional withGpasm (import ./gputils.nix { inherit pkgs; });
  LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (with pkgs; [
    libGL libxkbcommon wayland
    xorg.libX11 xorg.libXcursor xorg.libXrandr xorg.libXi
    xorg.libxcb xorg.libXrender xorg.libXfixes
  ]);
}
