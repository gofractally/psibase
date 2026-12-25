{ pkgs, src, yarnBerry, nodejs24 }:
let
  inherit (pkgs) lib;
  fetcher = lib.getExe pkgs.yarn-berry_4-fetcher.yarn-berry-fetcher;
  optionalHashes = lib.importJSON ./yarn-optional.json;

  # Yarn emits blank-line-separated records. Only read top-level fields, not
  # dependency descriptors. Keep the generated header for yarn-berry-fetcher.
  blocks = lib.splitString "\n\n" (builtins.readFile (src + "/yarn.lock"));
  header = lib.concatStringsSep "\n\n" (lib.take 2 blocks);
  parse = block:
    let
      lines = lib.splitString "\n" block;
      field = key: let prefix = "  ${key}: "; in
        lib.removePrefix prefix (lib.findFirst (lib.hasPrefix prefix) "" lines);
      locator = builtins.fromJSON (field "resolution");
      npm = builtins.match "(@[a-zA-Z0-9._-]+/)?([a-zA-Z0-9._-]+)@npm:([0-9a-zA-Z.-]+)" locator;
      checksum = field "checksum";
      conditions = field "conditions";
      supported = lib.all (condition:
        if builtins.match "(os|cpu|libc)=[a-zA-Z0-9_-]+" condition == null then
          throw "Unsupported Yarn condition: ${condition}"
        else builtins.elem condition [ "os=linux" "cpu=x64" "cpu=arm64" "libc=glibc" ]
      ) (lib.splitString " & " conditions);
    in
    if lib.hasInfix "@workspace:" locator || lib.hasInfix "@patch:" locator then null
    else if npm == null then throw "Unsupported Yarn resolution: ${locator}"
    else if checksum == "" && conditions != "" && !supported then null
    else {
      inherit locator;
      ident = lib.head (lib.splitString "@npm:" locator);
      version = builtins.elemAt npm 2;
      optional = checksum == "" && conditions != "";
      hash = if checksum == "" && conditions != "" then
        optionalHashes.${locator} or (throw "Missing checksum for ${locator}; run nix run .#update-yarn-hashes")
      else if builtins.match "10c0/[0-9a-f]{128}" checksum != null then lib.removePrefix "10c0/" checksum
      else throw "Missing or unsupported Yarn checksum for ${locator}";
    };
  packages = assert lib.hasSuffix "  cacheKey: 10c0" header;
    builtins.filter (p: p != null) (map parse (builtins.filter (b: b != "") (lib.drop 2 blocks)));

  # Give the fetcher just the resolved npm entries. It converts registry
  # tarballs to Yarn ZIPs using the compression setting from the cache key.
  lock = entries: header + "\n" + lib.concatMapStrings (p: ''

    "${p.locator}":
      version: ${p.version}
      resolution: "${p.locator}"
    ${lib.optionalString (!p.optional) "  checksum: 10c0/${p.hash}\n"}  languageName: node
      linkType: hard
  '') entries;

  fetch = p:
    let
      # Yarn's structUtils.slugifyLocator and Cache.getLocatorPath. Unstable
      # (conditional) locators use the cache key rather than a checksum suffix.
      sha = builtins.hashString "sha512";
      short = builtins.substring 0 10;
      identHash = sha (builtins.replaceStrings [ "@" "/" ] [ "" "" ] p.ident);
      slug = builtins.replaceStrings [ "/" ] [ "-" ] p.ident;
      locatorHash = short (sha (identHash + "npm:${p.version}"));
      suffix = if p.optional then "10c0" else short p.hash;
      filename = "${slug}-npm-${p.version}-${locatorHash}-${suffix}.zip";
      archive = pkgs.runCommand "yarn-${filename}" {
        outputHashAlgo = "sha512";
        outputHash = p.hash;
        outputHashMode = "flat";
        impureEnvVars = lib.fetchers.proxyImpureEnvVars;
        SSL_CERT_FILE = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
        TOKIO_WORKER_THREADS = "2";
        yarnLock = lock [ (p // { optional = false; }) ];
      } ''
        printf '%s' "$yarnLock" > yarn.lock
        ${fetcher} fetch yarn.lock --out-dir fetched
        mv fetched/cache/*.zip "$out"
      '';
    in "${archive} ${filename}\n";
in {
  update = pkgs.writeShellScriptBin "update-yarn-hashes" ''
    set -eu
    export TOKIO_WORKER_THREADS=2
    tmp=$(mktemp)
    trap 'rm -f "$tmp"' EXIT
    ${fetcher} --fetch-concurrency 2 missing-hashes ${pkgs.writeText "yarn.lock" (lock (builtins.filter (p: p.optional) packages))} > "$tmp"
    cp "$tmp" nix/yarn-optional.json
  '';

  cache = pkgs.stdenvNoCC.mkDerivation {
    pname = "psibase-yarn-cache";
    version = yarnBerry.version;
    inherit src;
    nativeBuildInputs = [ yarnBerry nodejs24 ];
    archives = lib.concatMapStrings fetch packages;
    passAsFile = [ "archives" ];
    dontConfigure = true;
    dontFixup = true;
    dontInstall = true;
    buildPhase = ''
      export HOME=$TMPDIR/home YARN_CACHE_FOLDER=$out
      export YARN_ENABLE_GLOBAL_CACHE=false YARN_ENABLE_NETWORK=false YARN_ENABLE_TELEMETRY=0
      mkdir -p "$HOME" "$out"
      while read -r archive filename; do
        cp "$archive" "$out/$filename"
      done < "$archivesPath"
      # Let the pinned Yarn generate its built-in patches and verify the cache.
      yarn config set supportedArchitectures --json \
        '{"os":["linux"],"cpu":["x64","arm64"],"libc":["glibc"]}'
      yarn install --immutable --mode=skip-build
    '';
  };
}
