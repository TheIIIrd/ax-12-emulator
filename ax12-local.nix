{ pkgs ? import <nixpkgs> {} , withGpasm ? true }:

let
  # Support both current and older X11 package names.
  libs = [
    pkgs.libGL
    pkgs.libxkbcommon
    pkgs.wayland
    (pkgs.libx11 or pkgs.xorg.libX11)
    (pkgs.libxcursor or pkgs.xorg.libXcursor)
    (pkgs.libxrandr or pkgs.xorg.libXrandr)
    (pkgs.libxi or pkgs.xorg.libXi)
    (pkgs.libxcb or pkgs.xorg.libxcb)
    (pkgs.libxrender or pkgs.xorg.libXrender)
    (pkgs.libxfixes or pkgs.xorg.libXfixes)
    (pkgs.libxext or pkgs.xorg.libXext)
  ];
in
pkgs.mkShell {
  name = "ax12-local";
  packages = [ pkgs.pkg-config pkgs.alsa-lib ] ++ pkgs.lib.optional withGpasm (import ./gputils.nix { inherit pkgs; });

  shellHook = ''
    if [ ! -f Cargo.toml ] || [ ! -f src/gui/main.rs ]; then
      echo "Run nix-shell from the AX12 project directory" >&2
      exit 1
    fi
    if ! command -v cargo >/dev/null || ! command -v rustc >/dev/null; then
      echo "cargo and rustc must be on PATH. Do not use --pure." >&2
      exit 1
    fi

    export AX12_CONFIG_DIR="$PWD/.ax12"
    export CARGO_HOME="$PWD/.ax12/cargo"
    export CARGO_TARGET_DIR="$PWD/.ax12/target"
    export CARGO_BUILD_BUILD_DIR="$CARGO_TARGET_DIR"
    export LD_LIBRARY_PATH="${pkgs.lib.makeLibraryPath libs}:/run/opengl-driver/lib''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

    ax12() {
      cargo run --locked --release --features audio,serial --bin ax12-gui -- "$@"
    }
  '';
}
