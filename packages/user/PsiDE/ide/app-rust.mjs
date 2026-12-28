// Source builds of the platform apps use the regular Wasm compiler and
// linker. Only their external dependency graph is part of the locked SDK.
import { bytes } from "./sdk/input.mjs";
import { cargoTools, lockedDriver, sha } from "./cargo-driver.mjs";
import { optimizeService } from "./cargo-opt.mjs";
import { generateSchemas } from "./cargo-schema.mjs";
import { safePath } from "./files.mjs";
import { appAccount } from "./developer.mjs";

const text = new TextDecoder("utf-8", { fatal: true });
const utf8 = (value) => new TextEncoder().encode(value);
const roots = new Map([
  ["git", "Git"],
  ["github", "Github"],
  ["pside", "PsiDE"],
]);

// This is a compiler helper, linked to the two freshly compiled service
// crates. It exports only the reflection function, not either service.
const reflection = String.raw`
use git::service_wasm_interface::psibase::ToServiceSchema;
type App = git::service_wasm_interface::Wrapper;
type Rpc = r_git::service_wasm_interface::Wrapper;
#[no_mangle]
pub extern "C" fn pside_schema(index: u32) -> u64 {
    let bytes = match index {
        0 => psio::to_ijson(&App::schema()).into_bytes(),
        1 => psio::to_ijson(&Rpc::schema()).into_bytes(),
        2 => Rpc::query_sdl().unwrap().into_bytes(),
        _ => return 0,
    };
    let bytes = Box::leak(bytes.into_boxed_slice());
    ((bytes.len() as u64) << 32) | (bytes.as_ptr() as u64)
}
`;
async function buildServices(driver, account, files, log) {
  const generator = await driver.helper("git_schema", utf8(reflection), {
    git: "@git",
    r_git: "@r-git",
    psio: driver.units.get("git").externs.psio,
  });
  const roles = [
    [
      "git",
      account,
      "service",
      ["registerKey", "revokeKey", "getKey", "getKeys"],
    ],
    ["r-git", account + "+1", "query", ["serveSys"]],
  ];
  const paths = roles.map(([, name]) => ["schema/" + name + ".json"]);
  paths.push(["schema/schema.graphql"]);
  const schemas = await generateSchemas(
    driver.tools.schema(generator),
    paths,
    account,
    (index, raw) => {
      const value = text.decode(raw);
      if (index === 2) {
        if (!/\btype Query\s*\{/.test(value))
          throw Error("Missing Git query schema.");
        return;
      }
      const [, name, role, actions] = roles[index];
      const schema = JSON.parse(value);
      if (
        schema?.service !== name ||
        !Array.isArray(schema.types?.types) ||
        !actions.every(
          (key) =>
            schema.actions?.[key]?.params &&
            typeof schema.actions[key].params === "object" &&
            !Array.isArray(schema.actions[key].params),
        )
      )
        throw Error("Invalid generated service schema for " + name);
      files.set(
        "server/" + role + ".schema.json",
        utf8(JSON.stringify(schema) + "\n"),
      );
    },
  );
  for (const [path, data] of schemas) files.set(path, data);
  log("Schema  Git service, query and GraphQL from compiled Rust types");
  const services = await driver.batch(roles, async ([name, , role]) => {
    const linked = await driver.service(name);
    log("wasm-opt  " + name);
    return ["server/" + role + ".wasm", driver.tools.finish(await optimizeService(linked))];
  });
  for (const [path, data] of services) files.set(path, data);
}

function sourceFiles(account, sources, destination) {
  if (!roots.has(account) || !appAccount(destination))
    throw Error("Invalid application Rust profile or target account.");
  const project = new Map();
  for (const [source, data] of sources) {
    // The terminal's Cargo pin comes from the same Tickets example that
    // the editor ships. Map that one text file to its include_bytes! path.
    const cargoPin = account === "pside" && source === "ui/examples/tickets/pside.lock";
    const path = cargoPin ? "ide/examples/tickets/pside.lock" : source;
    if (
      !cargoPin &&
      !/^(client-plugin|cli-view|test-chain|service|query-service|templates)\/|^starter_names\.rs$/.test(
        path,
      )
    )
      continue;
    safePath(path);
    if (
      !(data instanceof Uint8Array) ||
      project.has(path) ||
      (data[0] === 0 && data[1] === 97 && data[2] === 115 && data[3] === 109) ||
      /\.(?:rlib|rmeta|wasm|o|so|dylib|dll|bin|a|z|zip|br|gz)$/i.test(path) ||
      path.endsWith("/build.rs") ||
      path.startsWith("test-chain/kit/")
    )
      throw Error("Unexpected Rust build input " + path);
    if (
      account !== destination &&
      /^(?:client-plugin(?:\/api)?|cli-view|service|query-service)\/src\/lib\.rs$/.test(
        path,
      )
    ) {
      // Change only the local app's account literals. Upstream Git/GitHub
      // imports in a fork of PsiDE must still refer to their own accounts.
      const original = text.decode(data);
      const fork = original
        .replaceAll('"' + account + '"', '"' + destination + '"')
        .replaceAll('"' + account + '/view"', '"' + destination + '/view"')
        .replaceAll('"' + account + '+1"', '"' + destination + '+1"');
      project.set(path, utf8(fork));
    } else project.set(path, data);
  }
  return project;
}

export async function buildAppRust(
  account,
  sources,
  log = () => {},
  destination = account,
) {
  const project = sourceFiles(account, sources, destination);
  const [raw, extra, tools] = await Promise.all([
    bytes("cargo/manifest.json"),
    bytes("cargo/app-rust.json"),
    cargoTools(),
  ]);
  const graph = JSON.parse(text.decode(raw));
  const profile = JSON.parse(text.decode(extra));
  const app = profile.apps[account];
  if (profile.format !== 1 || profile.manifest !== (await sha(raw)) || !app)
    throw Error("The Rust app profile requires its matching Cargo SDK.");
  const units = new Map();
  for (const { name, root, manifest, externs } of app.units) {
    const path = root + "/Cargo.toml";
    const data = project.get(path);
    if (!data || (await sha(data)) !== manifest)
      throw Error(
        "Missing or changed " +
          path +
          ". Select a matching SDK dependency profile.",
      );
    const [doc] = tools.manifests([text.decode(data)]);
    const entry = root + "/src/lib.rs";
    if (doc.package.name !== name || !project.has(entry))
      throw Error("Missing Rust target " + entry);
    units.set(name, {
      root,
      entry,
      externs,
      package: doc.package,
      types: doc.lib?.["crate-type"] ?? ["rlib"],
    });
  }
  const kit = [];
  for (const file of profile.files) {
    if (app.dependencies.includes(file.path)) graph.files.push(file);
    if (account === "pside" && file.path.startsWith("/work/")) {
      graph.files.push(file);
      if (file.path.startsWith("/work/kit/")) kit.push(file.path);
    }
  }
  const driver = await lockedDriver({
    project,
    projectRoot: "/work/" + roots.get(account),
    graph,
    tools,
    units,
    log,
    account,
    source: () => true,
  });
  for (const file of kit)
    driver.fs.writeFile(
      driver.root + "/test-chain" + file.slice(5),
      driver.fs.readFile(file),
    );
  const files = new Map();
  await driver.libraries([...units].filter(([name, unit]) =>
    name === "pside-test-chain" || !unit.types.includes("cdylib")).map(([name]) => name));
  if (account === "git") await buildServices(driver, destination, files, log);
  const targets = [["client/client-plugin.wasm", account + "-client-plugin"]];
  if (units.has(account + "-cli-view"))
    targets.push(["cli/cli.wasm", account + "-cli-view"]);
  if (account === "pside") {
    targets.push(
      ["site/sdk/test-chain.wasm", "pside-test-chain", ['feature="live"']],
      ["site/sdk/debug-service.wasm", "pside-test-chain", ['feature="live"', 'feature="debug-hooks"']],
    );
  }
  const outputs = await driver.batch(targets, async ([path, name, cfg]) => {
    const data = await driver.compile(name, "cdylib", cfg);
    return [path, cfg ? data : driver.tools.client(data)];
  });
  for (const [path, data] of outputs) files.set(path, data);
  for (const [path, data] of files)
    log("Built  " + path + " · " + data.length + " bytes");
  return files;
}
