// The SDK pins the library graph, never the App Store implementation. No
// repository-supplied build scripts, manifests or schema executables run.
import { bytes } from "./sdk/input.mjs";
import { cargoTools, lockedDriver, sha } from "./cargo-driver.mjs";
import { optimizeService } from "./cargo-opt.mjs";
import { generateSchemas } from "./cargo-schema.mjs";
import { reflectPlugin } from "./client-schema.mjs";
import { safePath } from "./files.mjs";

const decoder = new TextDecoder("utf-8", { fatal: true });
const text = (b) => decoder.decode(b);
const encode = (s) => new TextEncoder().encode(s);
const json = (b) => JSON.parse(text(b));
const unitsByRoot = new Map([
  ["service", "appstore"],
  ["query-service", "r-appstore"],
  ["client-plugin/api", "appstore-client-api"],
  ["client-plugin", "appstore-client-plugin"],
]);

const reflection = encode(String.raw`
use appstore::service_wasm_interface::psibase::ToServiceSchema;
type App = appstore::service_wasm_interface::Wrapper;
type Rpc = r_appstore::service_wasm_interface::Wrapper;
#[no_mangle]
pub extern "C" fn pside_schema(index: u32) -> u64 {
    let bytes = match index {
        0 => psio::to_ijson(&App::schema()).into_bytes(),
        1 => psio::to_ijson(&Rpc::schema()).into_bytes(),
        2 => Rpc::query_sdl().unwrap().into_bytes(),
        3 => psio::to_ijson(&App::ui_events_schema().unwrap()).into_bytes(),
        _ => return 0,
    };
    let bytes = Box::leak(bytes.into_boxed_slice());
    ((bytes.len() as u64) << 32) | (bytes.as_ptr() as u64)
}
`);

// The plugin is a real client library which declares Supervisor imports.
// The restricted reflection host rejects any attempted calls to Supervisor.
const liveReflection = encode(String.raw`
use appstore_client_plugin::live::Root;
#[no_mangle]
pub extern "C" fn pside_live_schema(index: u32) -> u64 {
    let bytes = match index {
        0 => psio::graphql::service::published_schema::<Root>().unwrap().0,
        1 => psio::graphql::to_sdl(&psio::graphql::schema_of::<Root>().unwrap()).into_bytes(),
        _ => return 0,
    };
    let bytes = Box::leak(bytes.into_boxed_slice());
    ((bytes.len() as u64) << 32) | (bytes.as_ptr() as u64)
}
`);

async function reflect(driver) {
  const tool = await driver.helper("appstore_schema", reflection, {
    appstore: "@appstore",
    r_appstore: "@r-appstore",
    psio: driver.units.get("appstore").externs.psio,
  });
  const paths = [
    ["schema/appstore.json"],
    ["schema/appstore+1.json"],
    ["schema/schema.graphql"],
    ["schema/appstore.ui-events.json"],
  ];
  const out = await generateSchemas(
    driver.tools.schema(tool),
    paths,
    "appstore",
    (i, b) => {
      if (i === 2) {
        if (!/\btype Query\s*\{/.test(text(b)))
          throw Error("Missing App Store PQL root.");
        return;
      }
      const schema = json(b);
      const service = i === 1 ? "appstore+1" : "appstore";
      const actions =
        i === 0 ? ["install", "release", "list"] : i === 1 ? ["serveSys"] : [];
      if (
        schema.service !== service ||
        !Array.isArray(schema.types?.types) ||
        !actions.every((a) => schema.actions?.[a]?.params)
      )
        throw Error("Invalid generated " + paths[i][0]);
    },
  );
  for (const [role, name] of [
    ["service", "appstore"],
    ["query", "appstore+1"],
  ]) {
    const raw = out.get("schema/" + name + ".json");
    out.set(
      "server/" + role + ".schema.json",
      encode(JSON.stringify(json(raw)) + "\n"),
    );
  }
  const probe = await driver.helper("appstore_live", liveReflection, {
    appstore_client_plugin: "@appstore-client-plugin",
    psio: driver.units.get("appstore").externs.psio,
  });
  const plugin = await reflectPlugin(driver.tools.client(probe));
  for (const [i, key] of ["schema/live.bin", "schema/live.graphql"].entries()) {
    const span = plugin.pside_live_schema(i);
    const ptr = Number(span & 0xffffffffn),
      n = Number(span >> 32n);
    if (
      !ptr ||
      n <= 0 ||
      n > 4 << 20 ||
      ptr + n > plugin.memory.buffer.byteLength
    )
      throw Error("Invalid App Store live schema range");
    out.set(key, new Uint8Array(plugin.memory.buffer, ptr, n).slice());
  }
  if (!/\btype Query\s*\{/.test(text(out.get("schema/live.graphql"))))
    throw Error("Missing live query root");
  return out;
}

export async function buildAppStoreRust(
  source,
  log = () => {},
  destination = "appstore",
) {
  // App Store.install and Files.releaseSite require the canonical service.
  // Renaming this privileged service cannot create a standalone store.
  if (destination !== "appstore")
    throw Error("App Store requires the appstore service account.");
  const [base, extra, manifest, tools] = await Promise.all([
    bytes("cargo/manifest.json"),
    bytes("cargo/app-rust.json"),
    bytes("store-rust/manifest.json"),
    cargoTools(),
  ]);
  const graph = json(base),
    apps = json(extra),
    profile = json(manifest);
  if (
    profile.format !== 1 ||
    profile.manifest !== (await sha(base)) ||
    profile.supplement !== (await sha(extra)) ||
    profile.units.length !== unitsByRoot.size
  )
    throw Error("App Store requires its matching locked Cargo SDK.");
  for (const name of ["ipfs_core", "psibase_client_plugin"]) {
    const file = apps.files.find(
      (f) => f.path === "/deps/lib" + name + ".rlib",
    );
    if (!file) throw Error("Missing SDK library " + name);
    graph.files.push(file);
  }
  const project = new Map(),
    units = new Map();
  for (const [path, data] of source) {
    if (!/^(service|query-service|client-plugin(?:\/api)?)\//.test(path))
      continue;
    safePath(path);
    if (
      !/^(service|query-service|client-plugin(?:\/api)?)\/(Cargo\.toml|src\/.+\.rs)$/.test(
        path,
      )
    ) {
      if (/^client-plugin\/queries\/[a-z-]+\.graphql$/.test(path)) continue;
      throw Error("Unexpected App Store Rust input " + path);
    }
    if (
      !(data instanceof Uint8Array) ||
      path.endsWith("/build.rs") ||
      (data[0] === 0 && data[1] === 97 && data[2] === 115 && data[3] === 109)
    )
      throw Error("Invalid App Store Rust input " + path);
    project.set(path, data);
  }
  for (const { root, name, manifest, externs } of profile.units) {
    const input = project.get(root + "/Cargo.toml"),
      entry = root + "/src/lib.rs";
    if (
      unitsByRoot.get(root) !== name ||
      units.has(name) ||
      !input ||
      (await sha(input)) !== manifest ||
      !project.has(entry)
    )
      throw Error("Incorrect App Store dependency profile for " + root);
    const [doc] = tools.manifests([text(input)]);
    units.set(name, {
      root,
      entry,
      package: doc.package,
      types: doc.lib?.["crate-type"] ?? ["rlib"],
      externs,
    });
  }
  // No checked-in schema bytes. First build only reflects the plugin's Root
  // type. The final plugin is compiled from the resulting live publication.
  const publication = "client-plugin/api/schema.bin";
  project.set(publication, new Uint8Array());
  const driver = await lockedDriver({
    project,
    projectRoot: "/work/AppStore",
    graph,
    tools,
    units,
    log,
    account: destination,
    source: () => true,
  });
  const missing = new Set(
    ["ipfs", "r_ipfs", "profiles_core", "profiles"].map(
      (n) => "/deps/lib" + n + ".rlib",
    ),
  );
  for (const { path, sha256, size } of profile.files) {
    if (!missing.delete(path) || !/^[0-9a-f]{64}$/.test(sha256))
      throw Error("Bad App Store library entry.");
    const data = await bytes("store-rust/" + sha256);
    if (data.length !== size || (await sha(data)) !== sha256)
      throw Error("Damaged SDK library " + path);
    driver.fs.writeFile(path, data);
  }
  if (missing.size) throw Error("Incomplete App Store library profile.");
  await driver.libraries([...unitsByRoot.values()]);
  const out = await reflect(driver);
  log(
    "Schema  App Store service, UI events, query and live PQL from compiled Rust",
  );
  driver.fs.writeFile(
    driver.root + "/" + publication,
    out.get("schema/live.bin"),
  );
  driver.nextPass();
  await driver.compile("appstore-client-api");
  // The same pinned Binaryen pass keeps the plugin below Files' 1 MiB
  // single-chunk upload limit. The linked client already passed its ABI check.
  const plugin = tools.client(
    await driver.compile("appstore-client-plugin", "cdylib"),
  );
  out.set("client/client-plugin.wasm", await optimizeService(plugin));
  const services = await driver.batch([
    ["appstore", "service"],
    ["r-appstore", "query"],
  ], async ([name, role]) => {
    const linked = await driver.service(name);
    log("wasm-opt  " + name);
    return ["server/" + role + ".wasm", tools.finish(await optimizeService(linked))];
  });
  for (const [path, data] of services) out.set(path, data);
  for (const [name, data] of out)
    log("Built  " + name + " · " + data.length + " bytes");
  return out;
}
