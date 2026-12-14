# `nix build .#psibase` runs the normal CMake build in the sandbox.
#
# The build itself is defined by CMake. This file only supplies what CMake would
# otherwise fetch from the network:
#   deps-mirror   archives CMake downloads, passed as PSIBASE_DEP_MIRROR
#   cargo-vendor  crates for every Cargo.lock in the tree
#   yarn-cache    packages for packages/yarn.lock
{ pkgs
, src
, rustToolchain
, wasiSdk
, cargoComponent
, nodejs24
, yarnBerry
, mdbook
, mdbookMermaid
, mdbookPagetoc
, mdbookPlugins
, mdbookLinkcheck
, llvmPackages
, boostForCMake
}:

let
  inherit (pkgs) lib stdenv;

  version = (builtins.fromTOML (builtins.readFile (src + "/rust/Cargo.toml"))).workspace.package.version;

  # File names must match what CMake requests. CMake checks its own hashes for the
  # archives, so a dependency bump in CMake fails the build here until it is
  # added to this list.
  depsMirror =
    let
      depUrl = "https://github.com/avelsi-io/psibase/releases/download/deps";
      dep = name: hash: { inherit name; url = "${depUrl}/${name}"; inherit hash; };
    in
    pkgs.linkFarm "psibase-deps-mirror" (map (d: {
      inherit (d) name;
      path = pkgs.fetchurl { inherit (d) url hash; };
    }) [
      (dep "zlib-1.2.13.tar.gz" "sha256-s6JN6XqP28g1uYMxaVAQMLiXcDG8tUs7OsE3QPhGqzA=")
      (dep "gmp-6.2.1.tar.zst" "sha256-igw1lsCYVUUOtn9ugcX7ahC6v8SoA9ASqHe1TEMOpms=")
      (dep "openssl-3.0.7.tar.gz" "sha256-gwSdBComDmlvYkBqxcCL9wb9hDg/lFzyG9YentlcOW4=")
      (dep "sqlite-autoconf-3450200.tar.gz" "sha256-vJBnRC7t8905mJtcXPv/83rmbMnJknTgwwUtxNSo9q4=")
      (dep "boost_1_81_0.tar.bz2" "sha256-cf7u2QD7zMoEo7Ty+Ep8IXGG8oqUDti37UclmGuvmfo=")
      (dep "Botan-3.1.1.tar.xz" "sha256-MMhP6RmTapj+9TMfJGxiqiwOTSCFstRREgf2ogr6Oms=")
      {
        name = "htm.module.js";
        url = "https://unpkg.com/htm@3.1.0/dist/htm.module.js";
        hash = "sha256-qzPdPzgFm5vk1fU1ASju+yNWY5xOC76dnos7p1hH6eQ=";
      }
      {
        name = "react.production.min.js";
        url = "https://unpkg.com/react@18.3.1/umd/react.production.min.js";
        hash = "sha256-2Unxw2h67a3O2shSYYZfKbF80nOZfn9rK/xTsvnUxN0=";
      }
      {
        name = "react-dom.production.min.js";
        url = "https://unpkg.com/react-dom@18.3.1/umd/react-dom.production.min.js";
        hash = "sha256-NfT5dPSyvNRNpzljNH+JUuNB+DkJ5EmCJ9Tia5j2bw0=";
      }
    ]);

  # Every Cargo.lock in the tree, found at evaluation time.
  cargoLocks =
    let
      find = dir:
        lib.concatLists (lib.mapAttrsToList
          (name: type:
            let path = "${dir}/${name}"; in
            if type == "directory" then
              (if name == "target" || name == "node_modules" then [ ] else find path)
            else if name == "Cargo.lock" then [ path ]
            else [ ])
          (builtins.readDir dir));
    in
    find "${src}";

  # A crate used by several lockfiles is linked once.
  cargoVendor = pkgs.runCommand "psibase-cargo-vendor" { } ''
    mkdir $out
    ${lib.concatMapStrings (lockFile: ''
      for crate in ${pkgs.rustPlatform.importCargoLock { inherit lockFile; }}/*; do
        name=$(basename "$crate")
        if [ "$name" != Cargo.lock ] && [ ! -e "$out/$name" ]; then
          ln -s "$crate" "$out/$name"
        fi
      done
    '') cargoLocks}
  '';

  yarnCache = stdenv.mkDerivation {
    pname = "psibase-yarn-cache";
    version = yarnBerry.version;
    inherit src;
    nativeBuildInputs = [ yarnBerry nodejs24 pkgs.cacert pkgs.git ];
    outputHashAlgo = "sha256";
    outputHashMode = "recursive";
    outputHash = "sha256-bA8+QBmW1CkPbuZXKyhopMxbKc/ofeeSaO9mp4OkZ7k=";
    dontConfigure = true;
    dontFixup = true;
    buildPhase = ''
      export HOME=$TMPDIR/home
      mkdir -p "$HOME"
      export YARN_CACHE_FOLDER=$out
      export YARN_ENABLE_GLOBAL_CACHE=false
      cd packages
      # Yarn only caches optional packages that match the current CPU. Fetch
      # both Linux architectures so one outputHash is valid on either.
      yarn config set supportedArchitectures --json \
        '{"os":["linux"],"cpu":["x64","arm64"],"libc":["glibc"]}'
      yarn install --immutable
    '';
    dontInstall = true;
  };

  psibase = stdenv.mkDerivation {
    pname = "psibase";
    inherit version src;

    nativeBuildInputs = [
      pkgs.cmake
      pkgs.pkg-config
      pkgs.python3
      pkgs.perl
      pkgs.zstd
      pkgs.binaryen
      rustToolchain
      cargoComponent
      nodejs24
      yarnBerry
      mdbook
      mdbookMermaid
      mdbookPagetoc
      mdbookPlugins
      mdbookLinkcheck
    ];
    buildInputs = [ boostForCMake pkgs.openssl pkgs.zlib pkgs.icu llvmPackages.libclang ];
    LIBCLANG_PATH = "${llvmPackages.libclang.lib}/lib";

    dontUseCmakeConfigure = true;
    # Stripping breaks the WASI SDK's patched binaries and can't handle the wasm
    # archives in $out/share. A CMake install doesn't strip either.
    dontStrip = true;

    postPatch = ''
      for f in external/Catch2/CMakeLists.txt external/eos-vm/CMakeLists.txt external/rapidjson/include/rapidjson/document.h; do
        if [ ! -f "$f" ]; then
          echo "missing $f; run: git submodule update --init --recursive" >&2
          exit 1
        fi
      done
      patchShebangs .
      # The sandbox has no /usr/bin/env.
      substituteInPlace doc/book.toml.in --replace-fail /usr/bin/env ${pkgs.coreutils}/bin/env
    '';

    configurePhase = ''
      runHook preConfigure

      export HOME=$TMPDIR/home
      mkdir -p "$HOME"

      export CARGO_HOME=$TMPDIR/cargo-home
      mkdir -p "$CARGO_HOME"
      cat > "$CARGO_HOME/config.toml" <<EOF
      [net]
      offline = true

      [source.crates-io]
      replace-with = "vendored-sources"

      [source.vendored-sources]
      directory = "${cargoVendor}"
      EOF
      export CARGO_NET_OFFLINE=true
      export CARGO_BUILD_JOBS=$NIX_BUILD_CORES
      export CARGO_COMPONENT_CACHE_DIR=$TMPDIR/cargo-component
      # Keep native Rust links on the Nix gcc wrapper (see flake.nix shellHook).
      export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=${stdenv.cc}/bin/gcc
      export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=${stdenv.cc}/bin/gcc

      mkdir -p $TMPDIR/yarn-cache
      cp -a ${yarnCache}/. $TMPDIR/yarn-cache/
      chmod -R u+w $TMPDIR/yarn-cache
      export YARN_CACHE_FOLDER=$TMPDIR/yarn-cache
      export YARN_ENABLE_GLOBAL_CACHE=false
      export YARN_ENABLE_OFFLINE_MODE=1
      export YARN_ENABLE_IMMUTABLE_INSTALLS=1
      export YARN_ENABLE_TELEMETRY=0
      export PSIREBUILD=true

      export WASI_SDK_PREFIX=${wasiSdk}

      cmake -S . -B build \
        -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_INSTALL_PREFIX=$out \
        -DCMAKE_SKIP_BUILD_RPATH=ON \
        -DCMAKE_PREFIX_PATH=${boostForCMake} \
        -DICU_LIBRARY_DIR=${pkgs.icu}/lib \
        -DWASI_SDK_PREFIX=${wasiSdk} \
        -DPSIBASE_DEP_MIRROR=file://${depsMirror} \
        -DFORCE_COLORED_OUTPUT=OFF

      runHook postConfigure
    '';

    buildPhase = ''
      runHook preBuild
      cmake --build build -j$NIX_BUILD_CORES
      runHook postBuild
    '';

    installPhase = ''
      runHook preInstall
      # Setting WASI_SDK_PREFIX makes the WASI component EXCLUDE_FROM_ALL.
      # Install it so the SDK works outside nix develop.
      cmake --install build --component WASI
      # Its files keep the store's read-only mode, and the main install writes
      # into its sysroot.
      chmod -R u+w $out
      cmake --install build
      test -x $out/bin/clang++
      test -f $out/share/wasi-sysroot/lib/wasm32-wasip1/crt1.o
      test -f $out/share/psibase/cmake/toolchain.cmake
      test -x $out/bin/psinode
      test -x $out/bin/psibase
      test -f $out/share/psibase/packages/index.json
      test -f $out/share/psibase/packages/ProdDefault.psi
      runHook postInstall
    '';

    meta = {
      description = "psinode, the psibase CLI, the SDK, and the default packages";
      mainProgram = "psinode";
      platforms = [ "x86_64-linux" "aarch64-linux" ];
    };
  };
in
{
  packages = {
    default = psibase;
    psibase = psibase;
    deps-mirror = depsMirror;
    cargo-vendor = cargoVendor;
    yarn-cache = yarnCache;
  };
}
