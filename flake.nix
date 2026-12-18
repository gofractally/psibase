{
  description = "Psibase dev environment";

  inputs = {
    # Package versions are intended to match `psibase-contributor`. Places where that's
    # impossible for nix packaging logical reason (packages not available where we need
    # them or the set of packages we need not available from the same place), we diverge.
    # Each divergence is called out and re-synced with `psibase-contributor` when possible.

    # nixos-26.05 provides Boost 1.88. Native C++ uses stdenv GCC.
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";
    flake-utils.url = "github:numtide/flake-utils";

    fenix = {
      url = "github:nix-community/fenix";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # Fragile cargo tools, each pinned to the exact nixpkgs revision that packages
    # the required version (chosen for Rust 1.98.0 / psibase compatibility). These
    # MUST stay at their pinned versions, so they deliberately do NOT `follow`
    # nixpkgs — the frozen revision is the whole point. No single nixpkgs rev
    # carries all required versions at once, hence one input per tool (cargo-generate
    # and cargo-edit share a rev that packages both 0.23.5 and 0.13.7).
    #   cargo-component 0.15.0
    nixpkgs-cargo-component.url = "github:NixOS/nixpkgs/b1e27a8646234340ea2c8b4e3f73e9e2b2bca505";
    #   cargo-generate 0.23.5, cargo-edit 0.13.7 (same nixpkgs rev)
    nixpkgs-cargo-generate.url = "github:NixOS/nixpkgs/1d0bb7b61b251a261b0963aacf4b141e770a4f1d";
    #   cursor-cli (cursor-agent; not in nixos-26.05)
    nixpkgs-cursor-cli.url = "github:NixOS/nixpkgs/nixos-unstable";
    # mdbook / plugins pinned separately — nixos-26.05 ships mdbook 0.5.x.
    #   mdbook 0.4.52, wasm-pack 0.13.1 (same nixpkgs rev)
    nixpkgs-mdbook.url = "github:NixOS/nixpkgs/bd16676f18040e23761b54a98e9d906a962220ae";
    #   mdbook-mermaid 0.16.2
    nixpkgs-mdbook-mermaid.url = "github:NixOS/nixpkgs/afd39ffbac700ed696fdee83842309302cae4c4e";
    #   mdbook-tabs 0.2.3 (mdbook-plugins; last release compatible with mdbook 0.4.x)
    nixpkgs-mdbook-plugins.url = "github:NixOS/nixpkgs/aaf821b4208b829d6a398cdd6b8db795daf4eb6d";
    #   mdbook-linkcheck 0.7.7 (removed from nixos-26.05)
    nixpkgs-mdbook-linkcheck.url = "github:NixOS/nixpkgs/bd16676f18040e23761b54a98e9d906a962220ae";
    #   mdbook-pagetoc 0.2.0 — DIVERGES from psibase-contributor (0.2.2): no nixpkgs rev
    #   ships 0.2.2 while keeping mdbook 0.4.x compatibility (0.3.0 breaks mdbook 0.4.x).
    nixpkgs-mdbook-pagetoc.url = "github:NixOS/nixpkgs/ac62194c3917d5f474c1a844b6fd6da2db95077d";
    #   nodejs 24.22.1 — rev-pinned to nixos-26.05 tip (substitutable; not master bump)
    nixpkgs-nodejs.url = "github:NixOS/nixpkgs/ac588ef1c914865dad517b337ea0eb9694a4021c";
    #   playwright-driver 1.64.1 — must match e2e/@playwright/test; nixos-26.05 is 1.59.1.
    #   Rev-pinned so `nix flake update` does not drift the browser revision Playwright expects.
    nixpkgs-playwright.url = "github:NixOS/nixpkgs/0bb2eedc20e4739f29e8045034f2828ad7054f8f";
  };

  outputs = { self, nixpkgs, flake-utils, fenix, nixpkgs-cargo-component, nixpkgs-cargo-generate, nixpkgs-cursor-cli, nixpkgs-mdbook, nixpkgs-mdbook-mermaid, nixpkgs-mdbook-plugins, nixpkgs-mdbook-linkcheck, nixpkgs-mdbook-pagetoc, nixpkgs-nodejs, nixpkgs-playwright }:
    flake-utils.lib.eachSystem [ "x86_64-linux" "aarch64-linux" ] (system:
      let
        pkgs = import nixpkgs {
          inherit system;
          config.allowUnfree = true;
        };

        # Fragile cargo tools, each from its own pinned nixpkgs revision (see inputs).
        # cargo-edit ships the cargo-set-version binary used by the build.
        cargoComponent = (import nixpkgs-cargo-component { inherit system; }).cargo-component;
        cargoToolsPkgs = import nixpkgs-cargo-generate { inherit system; };
        cargoGenerate = cargoToolsPkgs.cargo-generate;
        cargoEdit = cargoToolsPkgs.cargo-edit;
        cursorCli = (import nixpkgs-cursor-cli {
          inherit system;
          config.allowUnfree = true;
        }).cursor-cli;

        mdbook = (import nixpkgs-mdbook { inherit system; }).mdbook;
        mdbookMermaid = (import nixpkgs-mdbook-mermaid { inherit system; }).mdbook-mermaid;
        mdbookPlugins = (import nixpkgs-mdbook-plugins { inherit system; }).mdbook-plugins;
        mdbookLinkcheck = (import nixpkgs-mdbook-linkcheck { inherit system; }).mdbook-linkcheck;
        mdbookPagetoc = (import nixpkgs-mdbook-pagetoc { inherit system; }).mdbook-pagetoc;
        wasmPack = (import nixpkgs-mdbook { inherit system; }).wasm-pack;
        nodejs24 = (import nixpkgs-nodejs { inherit system; }).nodejs_24;
        # Same Playwright version / browsers as image-builders Ubuntu builders
        # (PLAYWRIGHT_VERSION / chromium+webkit+ffmpeg). Playwright's own
        # `install --with-deps` expects apt/sudo and does not work on NixOS.
        playwrightDriver = (import nixpkgs-playwright { inherit system; }).playwright-driver;
        playwrightBrowsers = playwrightDriver.browsers.override {
          withChromium = true;
          withWebkit = true;
          withFfmpeg = true; # e2e `video: retain-on-failure`
          withFirefox = false;
          withChromiumHeadlessShell = false;
        };

        # Rust 1.98.0 toolchain with WASM targets (see nix/rust-toolchain.toml)
        rustToolchain = fenix.packages.${system}.fromToolchainFile {
          file = ./nix/rust-toolchain.toml;
          sha256 = "sha256-P30Tm3O7vQAE725YtDCDHGjNrSsfZO4us11UwJGZSJo=";
        };

        # DIVERGES from psibase-contributor (wasi-sdk 24 embedded in llvm-18): standalone
        # wasi-sdk 29 matches psibase CMakeLists.txt default. Releases 24→29 are incremental
        # libc/toolchain updates on wasm32-wasip1; output may differ in size/debug metadata
        # but remains ABI-compatible for psibase's CMake/wasip1 build.
        wasiSdk = pkgs.stdenv.mkDerivation rec {
          pname = "wasi-sdk";
          version = "29";

          src =
            let
              base = "https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-${version}";
            in
            if pkgs.stdenv.hostPlatform.isAarch64 then
              pkgs.fetchurl {
                url = "${base}/wasi-sdk-${version}.0-arm64-linux.tar.gz";
                sha256 = "sha256-BSrXczl9yeWqmftM/vaUF15rHoG7KtHTyOez/IFEG3w=";
              }
            else
              pkgs.fetchurl {
                url = "${base}/wasi-sdk-${version}.0-x86_64-linux.tar.gz";
                sha256 = "sha256-h9HRooedE5zcYkuWjvrT1Kl7gHjN/5XmOsiOyv0aAXE=";
              };

          nativeBuildInputs = pkgs.lib.optionals pkgs.stdenv.isLinux [
            pkgs.autoPatchelfHook
          ];

          buildInputs = pkgs.lib.optionals pkgs.stdenv.isLinux [
            pkgs.stdenv.cc.cc.lib
            pkgs.zlib
          ];

          dontBuild = true;
          dontConfigure = true;

          installPhase = ''
            runHook preInstall
            mkdir -p $out
            cp -r * $out/
            runHook postInstall
          '';
        };

        llvmPackages = pkgs.llvmPackages_18;

        boost = pkgs.boost188.override {
          enableStatic = true;
          enableShared = true;
        };

        # Nix splits Boost static libs (out) from CMake config (dev). CMake's
        # imported targets point at dev/lib, which has no .a files. Merge both
        # outputs so find_package(Boost CONFIG) resolves libraries correctly.
        boostForCMake = pkgs.symlinkJoin {
          name = "boost188-cmake";
          paths = [ boost boost.dev ];
        };

        # Bash init for inner shells (e.g. Cursor/VS Code terminal via psibase-nix-bash).
        nixDevelopBashrc = pkgs.writeText "nix-develop-bashrc" ''
          set -o vi
          if [[ -n "$BASH_VERSION" ]] && shopt -s progcomp 2>/dev/null; then
            [[ -r ${pkgs.bash-completion}/share/bash-completion/bash_completion ]] && source ${pkgs.bash-completion}/share/bash-completion/bash_completion
          fi
          [[ -f "$HOME/.bashrc" ]] && . "$HOME/.bashrc"
        '';

        nixDevelopBash = pkgs.writeShellScriptBin "psibase-nix-bash" ''
          exec ${pkgs.bashInteractive}/bin/bash --init-file ${nixDevelopBashrc} "$@"
        '';

        yarnBerry = pkgs.stdenv.mkDerivation rec {
          pname = "yarn-berry";
          version = "4.18.0";

          src = pkgs.fetchFromGitHub {
            owner = "yarnpkg";
            repo = "berry";
            rev = "@yarnpkg/cli/${version}";
            sha256 = "sha256-pO89wh17cW9/RGKjo70yiefr+9nlJAQs4ZEdUnzdgQM=";
          };

          nativeBuildInputs = [ pkgs.makeWrapper ];

          dontBuild = true;
          dontConfigure = true;

          installPhase = ''
            runHook preInstall
            mkdir -p $out/lib/yarn $out/bin
            cp -r . $out/lib/yarn/
            makeWrapper ${nodejs24}/bin/node $out/bin/yarn \
              --add-flags "$out/lib/yarn/packages/yarnpkg-cli/bin/yarn.js"
            runHook postInstall
          '';
        };

        # wasm-tools: unpinned from nixpkgs (floats with nixos-26.05), like contributor's
        # unpinned `cargo install wasm-tools`.
        wasmTools = pkgs.wasm-tools;

        # nixos-26.05 ships binaryen 129. Services are compiled with wide
        # arithmetic, and wasm-opt cannot read those instructions before 133.
        binaryen133 = pkgs.stdenv.mkDerivation rec {
          pname = "binaryen";
          version = "133";

          src =
            let
              base = "https://github.com/WebAssembly/binaryen/releases/download/version_${version}";
            in
            if pkgs.stdenv.hostPlatform.isAarch64 then
              pkgs.fetchurl {
                url = "${base}/binaryen-version_${version}-aarch64-linux.tar.gz";
                sha256 = "sha256-icB+pW+vOND77PNsqOwHIXVnFhhfJltWjhM9Qn8pm/g=";
              }
            else
              pkgs.fetchurl {
                url = "${base}/binaryen-version_${version}-x86_64-linux.tar.gz";
                sha256 = "sha256-LcnHgT9TdduT2W6tS3giL8w+Jne7uDIpevR5d4KjdIk=";
              };

          dontBuild = true;
          dontConfigure = true;
          sourceRoot = "binaryen-version_${version}";

          installPhase = ''
            runHook preInstall
            mkdir -p $out
            cp -r bin include lib $out/
            runHook postInstall
          '';
        };

        # nixpkgs gnumake ships only `make`. CMake and some configure scripts look for
        # `gmake` first, so without this a host `gmake` would be picked up via the
        # inherited PATH.
        gmake = pkgs.runCommand "gmake" { } ''
          mkdir -p $out/bin
          ln -s ${pkgs.gnumake}/bin/make $out/bin/gmake
        '';

        commonPackages = with pkgs; [
          cmake
          ninja
          gnumake
          gmake
          autoconf
          automake
          libtool
          pkg-config
          ccache
          sccache
          llvmPackages.clang
          llvmPackages.llvm
          llvmPackages.lld
          llvmPackages.libclang
          llvmPackages.clang-tools
          boostForCMake
          openssl
          zlib
          zstd
          rustToolchain
          cargoComponent
          cargoGenerate
          cargoEdit
          binaryen133
          wabt
          wasmPack
          wasmTools
          nodejs24
          yarnBerry
          eslint
          prettier
          python3
          python3Packages.websockets
          python3Packages.requests
          git
          gh
          curl
          wget
          jq
          xxd
          unzip
          icu
          direnv
          mkcert
          softhsm
          mdbook
          mdbookMermaid
          mdbookPagetoc
          mdbookPlugins
          mdbookLinkcheck
          cacert
          # Shell and editor UX in nix develop
          vim
          bashInteractive
          bash-completion
          nixDevelopBash
          cursorCli
          playwrightBrowsers
        ];

        linuxPackages = with pkgs; [
          iproute2
          strace
          gdb
        ];

      in
      {
        devShells.default = pkgs.mkShell {
          name = "psibase-dev";

          packages = commonPackages ++ linuxPackages;

          WASI_SDK_PREFIX = "${wasiSdk}";
          WASI_SDK_AR = "${wasiSdk}/bin/ar";
          WASI_SDK_RANLIB = "${wasiSdk}/bin/ranlib";

          LIBCLANG_PATH = "${llvmPackages.libclang.lib}/lib";
          ICU_ROOT = "${pkgs.icu}";
          ICU_LIBRARY_DIR = "${pkgs.icu}/lib";
          CMAKE_IGNORE_PATH = "/usr/lib:/usr/lib64";
          CMAKE_SYSTEM_IGNORE_PATH = "/usr/lib:/usr/lib64";
          RUST_SRC_PATH = "${rustToolchain}/lib/rustlib/src/rust/library";
          # Loopback admin IP for Launch/Continue tasks and launch.sh (set automatically in psibase-contributor).
          HOST_IP = "127.0.0.1";

          # Playwright e2e: same role as PLAYWRIGHT_BROWSERS_PATH in the Ubuntu
          # builder images. Bump nixpkgs-playwright with e2e/@playwright/test
          # and image-builders PLAYWRIGHT_VERSION.
          PLAYWRIGHT_BROWSERS_PATH = "${playwrightBrowsers}";
          PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD = "1";
          PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS = "true";

          shellHook = ''
            export NIX_SHELL_DEPTH=$(("''${NIX_SHELL_DEPTH:-0}" + 1))
            export IN_NIX_SHELL=1
            # nix develop may run this hook under non-interactive bash (no progcomp/complete).
            # Point SHELL at bashInteractive so subshells and IDE terminals get a usable bash.
            export SHELL="${pkgs.bashInteractive}/bin/bash"

            export PATH="$PATH:${wasiSdk}/bin"

            export ICU_LIBRARY_DIR="${pkgs.icu}/lib"
            export CMAKE_PREFIX_PATH="${boostForCMake}''${CMAKE_PREFIX_PATH:+:$CMAKE_PREFIX_PATH}"
            export BOOST_LIBRARYDIR="${boost}/lib"
            export BOOST_INCLUDEDIR="${boost.dev}/include"
            # Library resolution policy: let Nix do it.
            #
            # Every Nix-built binary (including the cargo tools pinned from other
            # nixpkgs revisions) carries its own RUNPATH, and the Nix cc/ld wrapper
            # bakes a RUNPATH for each -L dir it links against. So the shell sets
            # NO LD_LIBRARY_PATH and does NOT disable wrapper rpaths. Setting
            # LD_LIBRARY_PATH here would override every RUNPATH in the process
            # tree: the host /usr/bin/env (newer glibc) dies on shebangs, Cursor's
            # FHS launcher stack-smashes, and older-pinned cargo tools abort.
            #
            # Link-time search dirs for -lrt/-ldl/-lstdc++/-lssl/-licu go via
            # NIX_LDFLAGS / LIBRARY_PATH; the wrapper turns them into RUNPATH.
            # Cursor's FHS sandbox prepends -L/usr/lib to NIX_LDFLAGS; that is
            # scrubbed by nix/linker-env.sh (sourced at the end of this hook and by
            # build.sh). CMake ignores /usr/lib via CMAKE_IGNORE_PATH, and build.sh
            # passes -DCMAKE_SKIP_BUILD_RPATH=ON so CMake never rewrites the
            # wrapper's RUNPATH at install time.
            unset LD_LIBRARY_PATH
            unset NIX_LDFLAGS_BEFORE
            _psibase_nix_libc="${pkgs.stdenv.cc.libc}/lib"
            _psibase_nix_cc_lib="${pkgs.stdenv.cc.cc.lib}/lib"
            _psibase_nix_icu="${pkgs.icu}/lib"
            _psibase_nix_ssl="${pkgs.openssl.out}/lib"
            export NIX_CFLAGS_LINK=""
            export NIX_LDFLAGS="-L$_psibase_nix_libc -L$_psibase_nix_cc_lib -L$_psibase_nix_icu -L$_psibase_nix_ssl"
            export LIBRARY_PATH="$_psibase_nix_libc:$_psibase_nix_cc_lib:$_psibase_nix_icu:$_psibase_nix_ssl"
            export CMAKE_LIBRARY_PATH="$_psibase_nix_icu''${CMAKE_LIBRARY_PATH:+:$CMAKE_LIBRARY_PATH}"
            unset _psibase_nix_libc _psibase_nix_cc_lib _psibase_nix_icu _psibase_nix_ssl

            # Native Rust links go through the Nix *gcc* wrapper (as nixpkgs'
            # rustPlatform does). Rust >= 1.90 links x86_64-linux-gnu with its
            # bundled rust-lld (`-fuse-ld=lld -B<rustlib>/gcc-ld`) whenever the
            # linker is the default `cc`; that bypasses the Nix ld wrapper, so no
            # RUNPATH is baked and cargo-psibase (and its build script) cannot
            # find libstdc++, needed by the wasm-opt/binaryen dependency. Naming
            # the wrapper's `gcc` (not its `cc` symlink) keeps the link on the Nix
            # ld wrapper. A per-target linker, unlike RUSTFLAGS, does not leak
            # into the nested `cargo --target wasm32-*` builds that
            # cargo-psibase's build.rs runs.
            export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="${pkgs.stdenv.cc}/bin/gcc"
            export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER="${pkgs.stdenv.cc}/bin/gcc"

            # Discover psibase repo root and add built binaries to PATH so
            # tools like psinode / psibase are runnable from anywhere.
            if command -v git >/dev/null 2>&1; then
              PSIBASE_ROOT="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
            else
              PSIBASE_ROOT="$(pwd)"
            fi
            export PSIBASE_ROOT
            export PATH="$PSIBASE_ROOT/build/psidk/bin:$PATH"
            export PATH="$PSIBASE_ROOT/build/rust/release:$PATH"
            export PATH="$PSIBASE_ROOT/build:$PATH"

            export CCACHE_DIR="''${CCACHE_DIR:-$HOME/.cache/ccache}"
            export SCCACHE_DIR="''${SCCACHE_DIR:-$HOME/.cache/sccache}"
            export CARGO_COMPONENT_CACHE_DIR="''${CARGO_COMPONENT_CACHE_DIR:-$HOME/.cache/cargo-component}"
            export WASM_PACK_CACHE="''${WASM_PACK_CACHE:-$HOME/.cache/wasm-pack}"
            # nix-shell puts TMPDIR on /tmp, often a separate mount from $HOME. cargo-component
            # atomically renames temp outputs into the build tree, which fails across devices.
            export TMPDIR="$HOME/.cache/psibase-nix/tmp"
            mkdir -p "$TMPDIR"

            alias ll="ls -alF"
            parse_git_branch() {
              git branch 2> /dev/null | sed -e '/^[^*]/d' -e 's/* \(.*\)/ (\1)/'
            }
            export PS1="🔧 \[\033[01;32m\]psibase-nix\[\033[00m\]:\[\033[01;34m\]\w\[\033[32m\]\$(parse_git_branch)\[\033[00m\]\$ "

            if [ -n "$BASH_VERSION" ]; then
              if shopt -s progcomp 2>/dev/null && [[ -r ${pkgs.bash-completion}/share/bash-completion/bash_completion ]]; then
                source ${pkgs.bash-completion}/share/bash-completion/bash_completion
              fi
              export NIX_BASH_INIT="${nixDevelopBashrc}"
              if command -v direnv &> /dev/null; then
                eval "$(direnv hook bash)"
              fi
            fi

            # cargo-component / cargo-generate / cargo-set-version are provided by the
            # flake at pinned versions; keep any user-installed cargo tools available too.
            export PATH="$PATH:$HOME/.cargo/bin"

            if [ "$NIX_SHELL_DEPTH" -eq 1 ]; then
              echo ""
              echo "Psibase Nix Development Environment"
              echo "  GCC:   $(gcc --version | head -1)"
              echo "  Clang: $(clang --version | head -1)  (WASM / clangd)"
              echo "  Rust:  $(rustc --version)"
              echo "  Node:  $(node --version)"
              echo "  Yarn:  $(yarn --version)"
              echo "  WASI SDK: ${wasiSdk}"
              echo "  cargo-component: $(cargo-component --version 2>/dev/null | head -1)"
              echo "  cargo-generate:  $(cargo-generate --version 2>/dev/null | head -1)"
              echo "  cargo-edit:      0.13.7 (cargo-set-version)"
              echo "  cursor-agent:    $(cursor-agent --version 2>/dev/null | head -1)"
              echo "  Playwright browsers: ${playwrightDriver.version} (chromium+webkit+ffmpeg; $PLAYWRIGHT_BROWSERS_PATH)"
              echo ""
            fi

            # Re-scrub after direnv/FHS may have re-prepended -L/usr/lib.
            if [ -f "$PSIBASE_ROOT/nix/linker-env.sh" ]; then
              . "$PSIBASE_ROOT/nix/linker-env.sh"
            fi
          '';
        };

        packages.wasi-sdk = wasiSdk;
      }
    );
}
