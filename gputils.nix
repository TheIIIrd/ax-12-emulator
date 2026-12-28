{ pkgs }:
pkgs.gputils or (pkgs.stdenv.mkDerivation rec {
  pname = "gputils";
  version = "1.5.2";
  src = pkgs.fetchurl {
    url = "https://deb.debian.org/debian/pool/main/g/gputils/gputils_${version}.orig.tar.bz2";
    sha256 = "8fb8820b31d7c1f7c776141ccb3c4f06f40af915da6374128d752d1eee3addf2";
  };
  enableParallelBuilding = true;
})
