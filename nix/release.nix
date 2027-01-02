# `nix build .#psibase` runs the normal CMake build in the sandbox.
#
# The build itself is defined by CMake. This file only supplies what CMake would
# otherwise fetch from the network, through the hooks CMake already has:
#   wasm-deps     archives of the wasm libraries, as PSIBASE_WASM_DEPS_DIR
#   CommonApi's JS, placed where packages/CMakeLists.txt looks before fetching
#   psio, psitri, ucc, psizam and simdjson, as FETCHCONTENT_SOURCE_DIR_*
#   the WASI SDK, as WASI_SDK_PREFIX
#   cargo-vendor  crates for every Cargo.lock in the tree
#   yarn-cache    packages for yarn.lock
{ pkgs
, src
, rustToolchain
, wasiSdk
, cargoComponent
, nodejs24
, yarnBerry
, binaryen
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

  archive = name: url: hash: {
    inherit name;
    path = pkgs.fetchurl { inherit name url hash; };
  };

  # Names, URLs and hashes are those CMake pins (CMakeLists.txt, wasm/CMakeLists.txt,
  # wasm/sqlite3, wasm/boost). CMake checks its own hashes, so a dependency bumped
  # there and not here fails the build when CMake tries to download it.
  depUrl = "https://github.com/gofractally/psibase/releases/download/deps";
  bearsslCommit = "7bea48e5e850ab4cafbe68d3765cdaba13a86d6f";
  boostSha256 = "71feeed900fbccca04a3b4f2f84a7c217186f28a940ed8b7ed4725986baf99fa";

  wasmArchives = [
    (archive "Botan-3.14.1.tar.xz" "https://botan.randombit.net/releases/Botan-3.14.1.tar.xz" "sha256-W4XLoPAU00TrjpkZruCjvcMeFqywWBZBACW+m+4eCTA=")
    (archive "secp256k1-0.6.0.tar.gz" "https://github.com/bitcoin-core/secp256k1/archive/refs/tags/v0.6.0.tar.gz" "sha256-eFu5jn1nBcUcjfqKw69qosz6N3RxTVHAueKPrBFG6fE=")
    (archive "BearSSL-${bearsslCommit}.tar.gz" "https://github.com/gofractally/BearSSL/archive/${bearsslCommit}.tar.gz" "sha256-jwL/hTuIR3p2DfnJY6P+6o+gVzKPUOvblKe+aIa4Ys0=")
    (archive "blst-0.3.17.tar.gz" "https://github.com/supranational/blst/archive/refs/tags/v0.3.17.tar.gz" "sha256-w/7ze1ZrZ0GXA7K7tkjhUXYnavmogMIqqPXy6M7MLk0=")
    (archive "zlib-1.2.13.tar.gz" "${depUrl}/zlib-1.2.13.tar.gz" "sha256-s6JN6XqP28g1uYMxaVAQMLiXcDG8tUs7OsE3QPhGqzA=")
    (archive "gmp-6.2.1.tar.zst" "${depUrl}/gmp-6.2.1.tar.zst" "sha256-igw1lsCYVUUOtn9ugcX7ahC6v8SoA9ASqHe1TEMOpms=")
    (archive "openssl-3.0.7.tar.gz" "${depUrl}/openssl-3.0.7.tar.gz" "sha256-gwSdBComDmlvYkBqxcCL9wb9hDg/lFzyG9YentlcOW4=")
    (archive "sqlite-autoconf-3450200.tar.gz" "${depUrl}/sqlite-autoconf-3450200.tar.gz" "sha256-vJBnRC7t8905mJtcXPv/83rmbMnJknTgwwUtxNSo9q4=")
  ];

  boostDir = "boost_1_81_0-${builtins.substring 0 16 boostSha256}";
  boostArchive = archive "boost_1_81_0.tar.bz2" "${depUrl}/boost_1_81_0.tar.bz2" "sha256-cf7u2QD7zMoEo7Ty+Ep8IXGG8oqUDti37UclmGuvmfo=";

  wasmDeps = pkgs.linkFarm "psibase-wasm-deps" (wasmArchives ++ [
    { name = "${boostDir}/${boostArchive.name}"; inherit (boostArchive) path; }
  ]);

  # packages/user/CommonApi/CMakeLists.txt
  commonApiFiles = [
    (archive "htm.module.js" "https://unpkg.com/htm@3.1.0/dist/htm.module.js" "sha256-qzPdPzgFm5vk1fU1ASju+yNWY5xOC76dnos7p1hH6eQ=")
    (archive "react.production.min.js" "https://unpkg.com/react@18.3.1/umd/react.production.min.js" "sha256-2Unxw2h67a3O2shSYYZfKbF80nOZfn9rK/xTsvnUxN0=")
    (archive "react-dom.production.min.js" "https://unpkg.com/react-dom@18.3.1/umd/react-dom.production.min.js" "sha256-NfT5dPSyvNRNpzljNH+JUuNB+DkJ5EmCJ9Tia5j2bw0=")
  ];

  # The repository and commit cmake/PsibaseDependencies.cmake declares for <name>.
  # A source dir given to FetchContent is built as it is, so the pin is read from
  # there rather than copied here.
  fetchContentSource = name:
    let
      lines = lib.splitString "\n" (builtins.readFile (src + "/cmake/PsibaseDependencies.cmake"));
      at = lib.lists.findFirstIndex
        (line: builtins.match "[[:space:]]*FetchContent_Declare\\(${name}[[:space:]]*" line != null)
        (throw "cmake/PsibaseDependencies.cmake declares no ${name}")
        lines;
      field = key: line: builtins.head (builtins.match "[[:space:]]*${key}[[:space:]]+([^[:space:]]+)[[:space:]]*" line);
    in
    builtins.fetchGit {
      url = field "GIT_REPOSITORY" (builtins.elemAt lines (at + 1));
      rev = field "GIT_TAG" (builtins.elemAt lines (at + 2));
      allRefs = true;
    };

  psio = fetchContentSource "psio";
  psitri = fetchContentSource "psitri";
  ucc = fetchContentSource "ucc";
  psizam = fetchContentSource "psizam";

  # PSIO builds in a copy of its source. Match npm ci by lockfile, not cwd.
  npmRoots = [ (psio + "/js") ];
  npmCase = npmRoot:
    let
      lockHash = builtins.hashFile "sha256" (npmRoot + "/package-lock.json");
      modules = pkgs.importNpmLock.buildNodeModules { inherit npmRoot; nodejs = nodejs24; };
    in ''
      ${lockHash}) modules=${modules}/node_modules ;;
    '';
  offlineNpm = pkgs.writeShellScriptBin "npm" ''
    set -eu
    if [ "''${1:-}" != ci ]; then
      exec ${nodejs24}/bin/npm "$@"
    fi
    hash=$(sha256sum package-lock.json)
    case "''${hash%% *}" in
      ${lib.concatMapStrings npmCase npmRoots}
      *) echo "Unknown npm lockfile in $PWD; add its source to npmRoots in nix/release.nix" >&2; exit 1 ;;
    esac
    # Favor writes a lock marker inside node_modules after npm ci.
    rm -rf node_modules
    cp -R "$modules" node_modules
    chmod -R u+w node_modules
  '';

  # psio fetches simdjson itself (cpp/CMakeLists.txt), at a release and hash it pins.
  simdjson =
    let
      lines = lib.splitString "\n" (builtins.readFile (psio + "/cpp/CMakeLists.txt"));
      pinned = var:
        let assignment = line: builtins.match "set\\(${var} ([0-9a-f.]+)\\)[[:space:]]*" line; in
        builtins.head (assignment (lib.findFirst (line: assignment line != null)
          (throw "psio's cpp/CMakeLists.txt sets no ${var}")
          lines));
      simdjsonVersion = pinned "PSIO_SIMDJSON_VERSION";
      tarball = pkgs.fetchurl {
        name = "simdjson-${simdjsonVersion}.tar.gz";
        url = "https://github.com/simdjson/simdjson/archive/refs/tags/v${simdjsonVersion}.tar.gz";
        sha256 = pinned "PSIO_SIMDJSON_SHA256";
      };
    in
    pkgs.runCommand "simdjson-${simdjsonVersion}-source" { } ''
      mkdir $out
      tar xf ${tarball} -C $out --strip-components=1
    '';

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

  lockPackages = lockFile: (builtins.fromTOML (builtins.readFile lockFile)).package or [ ];
  fromGit = package: lib.hasPrefix "git+" (package.source or "");

  # Some lockfiles take a crate from a git fork at the same name and version that
  # others take from crates.io, so git crates are kept in a directory of their own.
  mkCargoVendor = locks: pkgs.runCommand "psibase-cargo-vendor" { } ''
    mkdir -p $out/registry $out/git
    ${lib.concatMapStrings (lockFile:
      let
        vendor = pkgs.rustPlatform.importCargoLock { inherit lockFile; allowBuiltinFetchGit = true; };
        gitCrates = map (p: "${p.name}-${p.version}") (lib.filter fromGit (lockPackages lockFile));
      in ''
        for crate in ${vendor}/*; do
          name=$(basename "$crate")
          case " ${toString gitCrates} " in
            *" $name "*) dir=$out/git ;;
            *) dir=$out/registry ;;
          esac
          if [ "$name" != Cargo.lock ] && [ ! -e "$dir/$name" ]; then
            ln -s "$crate" "$dir/$name"
          fi
        done
      '') locks}
  '';
  cargoVendor = mkCargoVendor cargoLocks;

  # A git source is replaced only by a section that names the same repository and
  # the same rev (or branch, or tag) as the dependency does.
  gitSources = locks: lib.unique (lib.concatMap
    (lockFile: map (p: builtins.head (lib.splitString "#" (lib.removePrefix "git+" p.source)))
      (lib.filter fromGit (lockPackages lockFile)))
    locks);

  mkCargoConfig = locks: vendor: pkgs.writeText "psibase-cargo-config.toml" (''
    [net]
    offline = true

    [source.crates-io]
    replace-with = "vendored-sources"

    [source.vendored-sources]
    directory = "${vendor}/registry"

    [source.vendored-git]
    directory = "${vendor}/git"
  '' + lib.concatMapStrings (spec:
    let
      parts = lib.splitString "?" spec;
      query = lib.optionals (builtins.length parts > 1) (lib.splitString "&" (builtins.elemAt parts 1));
    in
    ''

      [source."git+${spec}"]
      git = "${builtins.head parts}"
    '' + lib.concatMapStrings (kv:
      let p = lib.splitString "=" kv; in ''
        ${builtins.head p} = "${builtins.elemAt p 1}"
      '') query + ''
      replace-with = "vendored-git"
    '') (gitSources locks));
  cargoConfig = mkCargoConfig cargoLocks cargoVendor;

  yarn = import ./yarn-cache.nix { inherit pkgs src yarnBerry nodejs24; };
  yarnCache = yarn.cache;

  # Cargo reads the workspace even when building just one binary. Keep the
  # node and SDK workspaces separate, including their vendored lockfiles.
  rustTool = { name, crate, workspace, sources, extraLocks ? [ ] }:
    let
      toolSrc = lib.fileset.toSource {
        root = ../.;
        fileset = lib.fileset.unions [
          sources
          ../rust/psibase
          ../rust/psibase_names
          ../rust/psibase_checker_list
          ../rust/psibase_macros
          ../rust/rust-workspace-hack
          # rust/psibase/src/lib.rs imports this module by path.
          ../packages/user/Ipfs/core/src
          # rust/psibase/Cargo.toml names this crate by path, and the crate
          # takes its version, edition and dependencies from that workspace.
          ../packages/user/Nft/interface
          ../packages/user/Cargo.toml
        ];
      };
      locks = map (path: "${toolSrc}/${path}") ([ "${workspace}/Cargo.lock" ] ++ extraLocks);
      config = mkCargoConfig locks (mkCargoVendor locks);
    in stdenv.mkDerivation {
      pname = name;
      inherit version;
      src = toolSrc;
      nativeBuildInputs = [ rustToolchain pkgs.pkg-config pkgs.cmake pkgs.python3 pkgs.perl ];
      buildInputs = [ pkgs.openssl pkgs.zlib llvmPackages.libclang ];
      LIBCLANG_PATH = "${llvmPackages.libclang.lib}/lib";
      dontUseCmakeConfigure = true;
      postPatch = ''
        mkdir -p external
        ln -s ${psio} external/psio
      '';
      buildPhase = ''
        runHook preBuild
        export CARGO_HOME=$TMPDIR/cargo-home
        mkdir -p "$CARGO_HOME"
        cp ${config} "$CARGO_HOME/config.toml"
        export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=${stdenv.cc}/bin/gcc
        export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=${stdenv.cc}/bin/gcc
        cargo build --frozen --release --manifest-path ${workspace}/Cargo.toml \
          --target-dir "$TMPDIR/target" -j "$NIX_BUILD_CORES" -p ${crate} --bin ${name}
        runHook postBuild
      '';
      installPhase = ''
        runHook preInstall
        install -Dm755 "$TMPDIR/target/release/${name}" "$out/bin/${name}"
        runHook postInstall
      '';
      meta.mainProgram = name;
    };

  nodeTool = args: rustTool (args // {
    workspace = "rust/node";
    sources = lib.fileset.unions [
      ../rust/node
      ../rust/Cargo.toml
      ../rust/psibase_app_keys
      ../rust/psibase_vault
    ];
  });
  rustNode = nodeTool { name = "psinoder"; crate = "psinode"; };
  rustTester = nodeTool { name = "psitestr"; crate = "psitest"; };
  cargoPsibase = rustTool {
    name = "cargo-psibase";
    crate = "cargo-psibase";
    workspace = "rust";
    # Cargo discovers targets from workspace members' manifests and entry
    # points, even for members it won't compile. Exclude the node workspace.
    sources = lib.fileset.unions [
      (lib.fileset.difference (lib.fileset.fileFilter (file:
        builtins.elem file.name [ "Cargo.toml" "lib.rs" "main.rs" ]
      ) ../rust) ../rust/node)
      ../rust/Cargo.lock
      ../rust/cargo-psibase
    ];
    extraLocks = [ "rust/cargo-psibase/service_wasi_polyfill/Cargo.lock" ];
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
      pkgs.git
      binaryen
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

      thirdParty=packages/user/CommonApi/common/resources/thirdParty/src
      mkdir -p $thirdParty
      ${lib.concatMapStrings (f: ''
        cp ${f.path} $thirdParty/${f.name}
      '') commonApiFiles}

      # Cargo workspaces and web-apps.cmake read these from external/<name>.
      ln -sfn ${psio} external/psio
      ln -sfn ${psitri} external/psitri
      ln -sfn ${ucc} external/ucc
      ln -sfn ${psizam} external/psizam
    '';

    configurePhase = ''
      runHook preConfigure

      export HOME=$TMPDIR/home
      mkdir -p "$HOME"

      export CARGO_HOME=$TMPDIR/cargo-home
      mkdir -p "$CARGO_HOME"
      cp ${cargoConfig} "$CARGO_HOME/config.toml"
      export CARGO_NET_OFFLINE=true
      export CARGO_BUILD_JOBS=$NIX_BUILD_CORES
      export CMAKE_BUILD_PARALLEL_LEVEL=$NIX_BUILD_CORES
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
      # Some pages spawn npm directly rather than using CMake's PSIBASE_NPM.
      export PATH=${offlineNpm}/bin:$PATH
      export npm_config_offline=true
      export npm_config_update_notifier=false
      export npm_config_cache=$TMPDIR/npm-cache

      # CMake locks, builds and unpacks in this directory, so it is writable.
      # With its mark, wasm/boost keeps the directory and unpacks the archive.
      wasmDeps=$TMPDIR/wasm-deps
      mkdir -p $wasmDeps
      cp -R ${wasmDeps}/. $wasmDeps/
      chmod -R u+w $wasmDeps
      touch $wasmDeps/${boostDir}/complete

      export WASI_SDK_PREFIX=${wasiSdk}

      cmake -S . -B build \
        -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_INSTALL_PREFIX=$out \
        -DCMAKE_SKIP_BUILD_RPATH=ON \
        -DCMAKE_PREFIX_PATH=${boostForCMake} \
        -DICU_LIBRARY_DIR=${pkgs.icu}/lib \
        -DWASI_SDK_PREFIX=${wasiSdk} \
        -DPSIBASE_WASM_DEPS_DIR=$wasmDeps \
        -DFETCHCONTENT_SOURCE_DIR_PSIO=${psio} \
        -DFETCHCONTENT_SOURCE_DIR_PSITRI=${psitri} \
        -DFETCHCONTENT_SOURCE_DIR_UCC=${ucc} \
        -DFETCHCONTENT_SOURCE_DIR_PSIZAM=${psizam} \
        -DFETCHCONTENT_SOURCE_DIR_SIMDJSON=${simdjson} \
        -DPSIBASE_NPM=${offlineNpm}/bin/npm \
        -DPSIBASE_CARGO_PSIBASE=${lib.getExe cargoPsibase} \
        -DPSIBASE_TESTER_EXECUTABLE=${lib.getExe rustTester} \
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
    psinoder = rustNode;
    psitestr = rustTester;
    cargo-psibase = cargoPsibase;
    wasm-deps = wasmDeps;
    cargo-vendor = cargoVendor;
    yarn-cache = yarnCache;
    update-yarn-hashes = yarn.update;
  };
}
