// The system and currency apps have fixed account identities: their
// authorization policies and peer interfaces are bound to the real account.
import { bytes } from "./sdk/input.mjs";
import { cargoTools, lockedDriver, sha } from "./cargo-driver.mjs";
import { optimizeService } from "./cargo-opt.mjs";
import { generateSchemas } from "./cargo-schema.mjs";
import { generateDocs } from "./schema-docs.mjs";
import { safePath } from "./files.mjs";
const text = new TextDecoder("utf-8", { fatal: true });
const encode = (data) => new TextEncoder().encode(data);
const json = (data) => JSON.parse(text.decode(data));
const prefix = "/deps/";
const jsonFile = (data) => encode(JSON.stringify(data) + "\n");

// Both helpers are compiled from the very same rlibs used for release.
// The reflection host never exposes a filesystem, wallet or network.
async function reflect(driver, imports, queries, deps, paths, validate) {
  const source =
    imports +
    '\n#[no_mangle]\npub extern "C" fn pside_schema(index:u32) -> u64 {\n' +
    "let bytes = match index {\n" +
    queries.map((query, index) => index + " => " + query + ",").join("\n") +
    "\n_ => return 0, }; let bytes = Box::leak(bytes.into_boxed_slice());" +
    " ((bytes.len() as u64) << 32) | (bytes.as_ptr() as u64) }";
  const client = typeof deps === "string";
  let generated;
  if (client) {
    // Keep private resolver types and their proc-macro dependencies in
    // the originating crate. Never ship this compiler-only entry point.
    const entry = driver.root + "/" + driver.units.get(deps).entry;
    const original = driver.fs.readFile(entry);
    try {
      driver.fs.writeFile(
        entry,
        encode(
          text.decode(original) +
            "\nmod __pside_reflection {\n" +
            source +
            "\n}\n",
        ),
      );
      generated = await driver.compile(deps, "cdylib");
    } finally {
      driver.fs.writeFile(entry, original);
    }
  } else generated = await driver.helper("reflect", encode(source), deps);
  const code = client
    ? driver.tools.client(generated)
    : driver.tools.schema(generated);
  return generateSchemas(
    code,
    paths.map((p) => [p]),
    null,
    validate,
    client ? "client" : undefined,
  );
}

async function services(driver, account, project, files, log) {
  const roles = [[account, account, "service"]];
  const paths = ["schema/" + account + ".json"];
  let imports =
    "use app::service_wasm_interface::psibase::ToServiceSchema;\n" +
    "type Service=app::service_wasm_interface::Wrapper;";
  const items = ["psio::to_ijson(&Service::schema()).into_bytes()"];
  const deps = {
    app: "@" + account,
    psio: driver.units.get(account).externs.psio,
  };
  if (driver.units.has("r-" + account)) {
    roles.push(["r-" + account, account + "+1", "query"]);
    imports += "\ntype Query=rpc::service_wasm_interface::Wrapper;";
    deps.rpc = "@r-" + account;
    paths.push("schema/" + account + "+1.json", "schema/schema.graphql");
    items.push(
      "psio::to_ijson(&Query::schema()).into_bytes()",
      "Query::query_sdl().unwrap().into_bytes()",
    );
  }
  const events = "schema/" + account + ".ui-events.json";
  paths.push(events);
  items.push(
    'Service::ui_events_schema().map(|schema| psio::to_ijson(&schema).into_bytes()).unwrap_or_else(||b"null".to_vec())',
  );
  const result = await reflect(
    driver,
    imports,
    items,
    deps,
    paths,
    (index, data) => {
      if (paths[index] === events) {
        const doc = json(data);
        if (
          doc !== null &&
          (doc.service !== account ||
            !Array.isArray(doc.events) ||
            !Array.isArray(doc.types?.types))
        )
          throw Error("Invalid UI event schema for " + account);
        return;
      }
      if (index === 2) {
        if (!/\btype Query\s*\{/.test(text.decode(data)))
          throw Error("Missing generated query schema.");
        return;
      }
      const [, id, role] = roles[index];
      const schema = json(data),
        keys = Object.keys(schema?.actions ?? {});
      if (
        schema?.service !== id ||
        !Array.isArray(schema.types?.types) ||
        !keys.length ||
        !keys.every((name) => schema.actions[name].params) ||
        (role === "query" && !keys.includes("serveSys"))
      )
        throw Error("Invalid generated schema for " + id);
      files.set("server/" + role + ".schema.json", jsonFile(schema));
    },
  );
  for (const [path, data] of result)
    if (path !== events || json(data) !== null) files.set(path, data);
  for (const [name, id, role] of roles) {
    const root = driver.units.get(name).root;
    const doc = await generateDocs(
      result.get("schema/" + id + ".json"),
      [
        {
          path: root + "/src/lib.rs",
          language: "rust",
          data: project.get(root + "/src/lib.rs"),
        },
      ],
      project,
    );
    if (doc) files.set("schema/" + id + ".docs.json", doc);
    const linked = await driver.service(name);
    log("wasm-opt  " + name);
    files.set(
      "server/" + role + ".wasm",
      driver.tools.finish(await optimizeService(linked)),
    );
  }
}

async function liveSchema(driver, account, live, files) {
  const client = account + "-client-plugin";
  const api = account + "-client-api";

  const paths = ["schema/live.bin", "schema/live.graphql"];
  const schema = await reflect(
    driver,
    "use crate::" + live + "::Root;",
    [
      "psio::graphql::service::published_schema::<Root>().unwrap().0",
      "psio::graphql::to_sdl(&psio::graphql::schema_of::<Root>().unwrap()).into_bytes()",
    ],
    client,
    paths,
    (index, data) => {
      if (index === 1 && !/\btype Query\s*\{/.test(text.decode(data)))
        throw Error("Missing LiveQuery schema.");
    },
  );
  for (const [path, data] of schema) files.set(path, data);
  driver.fs.writeFile(
    driver.root + "/client-plugin/api/schema.bin",
    schema.get(paths[0]),
  );
  driver.nextPass();
  await driver.compile(api);
}

export async function buildNetworkRust(
  account,
  sources,
  log = () => {},
  destination = account,
) {
  if (typeof account !== "string" || destination !== account)
    throw Error(
      "This SDK cannot retarget network authority or cross-service account identities.",
    );
  const [graphRaw, baseRaw, raw, tools] = await Promise.all([
    bytes("cargo/manifest.json"),
    bytes("cargo/app-rust.json"),
    bytes("cargo/network-rust.json"),
    cargoTools(),
  ]);
  const graph = json(graphRaw),
    base = json(baseRaw),
    profile = json(raw);
  if (
    profile.format !== 1 ||
    profile.base !== (await sha(baseRaw)) ||
    base.manifest !== (await sha(graphRaw)) ||
    !Object.hasOwn(profile.apps, account)
  )
    throw Error("Invalid network dependency profile.");
  const app = profile.apps[account],
    project = new Map(),
    units = new Map();
  for (const path of app.additional)
    if (!sources.has(path)) throw Error("Missing network app input " + path);
  const manifests = new Set(app.units.map(({ root }) => root + "/Cargo.toml"));
  for (const [path, data] of sources) {
    if (
      !/^(?:client-plugin|cli-view|core|service|query-service|plugin|terms|terms-service)\//.test(
        path,
      )
    )
      continue;
    safePath(path);
    if (
      !(data instanceof Uint8Array) ||
      project.has(path) ||
      path.endsWith("/build.rs") ||
      (!app.additional.includes(path) &&
        !manifests.has(path) &&
        !app.units.some(
          ({ root }) => path.startsWith(root + "/src/") && path.endsWith(".rs"),
        )) ||
      (data[0] === 0 && data[1] === 97 && data[2] === 115 && data[3] === 109)
    )
      throw Error("Unexpected Rust input " + path);
    project.set(path, data);
  }
  for (const { name, root, externs, manifest } of app.units) {
    const path = root + "/Cargo.toml",
      data = project.get(path),
      entry = root + "/src/lib.rs";
    if (!data || (await sha(data)) !== manifest)
      throw Error(
        "Missing or changed " + path + ". Select a matching SDK profile.",
      );
    const [doc] = tools.manifests([text.decode(data)]);
    if (doc.package.name !== name || !project.has(entry))
      throw Error("Missing " + name + " crate entry.");
    const types = doc.lib?.["proc-macro"]
      ? ["proc-macro"]
      : (doc.lib?.["crate-type"] ?? ["rlib"]);
    units.set(name, { root, entry, externs, types, package: doc.package });
  }
  // The base SDK includes API crates for downstream clients. Their
  // manifests and libraries must never shadow the app's own sources.
  graph.files = graph.files.filter(
    (f) =>
      !f.path.startsWith("/work/" + app.dir + "/") &&
      !f.path.startsWith(
        "/deps/lib" + account.replaceAll("-", "_") + "_client_api-",
      ),
  );
  const available = new Map(
    [...base.files, ...profile.files].map((file) => [file.path, file]),
  );
  for (const path of app.files) {
    const input = available.get(path);
    if (!input || !path.startsWith(prefix))
      throw Error("Missing network dependency " + path);
    graph.files.push(input);
  }
  const driver = await lockedDriver({
    projectRoot: "/work/" + app.dir,
    project,
    graph,
    units,
    tools,
    log,
    account,
    source: () => true,
  });
  if (app.live)
    driver.fs.writeFile(
      driver.root + "/client-plugin/api/schema.bin",
      new Uint8Array(),
    );
  const files = new Map();
  for (const [name, unit] of units) {
    if (!unit.types.includes("cdylib"))
      await driver.compile(
        name,
        unit.types.includes("proc-macro") ? "proc-macro" : "rlib",
      );
  }
  if (units.has(account)) await services(driver, account, project, files, log);
  if (account === "accounts") {
    const { buildAccountsServices } = await import("./accounts-service.mjs");
    await buildAccountsServices(sources, files, profile.cpp, driver.tools, log);
  }
  if (app.live) await liveSchema(driver, account, app.live, files);
  for (const [suffix, path] of [
    ["client-plugin", "client/client-plugin.wasm"],
    ["cli-view", "cli/cli.wasm"],
  ]) {
    const name = account + "-" + suffix;
    if (units.has(name))
      files.set(
        path,
        driver.tools.client(await driver.compile(name, "cdylib")),
      );
  }
  for (const [path, data] of files)
    log("Built  " + path + " · " + data.length + " bytes");
  return files;
}
