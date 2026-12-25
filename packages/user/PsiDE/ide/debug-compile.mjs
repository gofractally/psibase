// A debug module belongs to one lab session only. Keep release and Verify
// paths independent, including compiler cache keys and package manifests.
import { safePath } from "./files.mjs";
import { checkComponents, sourceLayout } from "./layout.mjs";
import { resolveInterfaces } from "./interface-project.mjs";
import { groupLibraries, libraryPlan } from "./project-libraries.mjs";
import { embedSchemas, extractSchemas } from "./schema.mjs";

const utf8 = new TextDecoder("utf-8", { fatal: true });
function read(project, name) {
  if (!project.has(name)) throw Error("Missing " + name);
  return project.get(name);
}

export function debugTargets(project) {
  const m = JSON.parse(utf8.decode(read(project, "pside.json")));
  if (!m.cargo) {
    return ["cpp", "rust"]
      .filter((lang) => m[lang])
      .map((language) => {
        const source = safePath(m[language]);
        const output = m.artifacts?.find((item) => item.source === source);
        return {
          source,
          language,
          role: "module",
          target: safePath(output?.path ?? "site/tables.wasm"),
        };
      });
  }
  return m.components
    .filter(({ role, language }) =>
      role === "service"
        ? language === m.implementation
        : ["query", "verify", "plugin"].includes(role),
    )
    .map(({ role, account, source, language }) => ({
      role,
      account,
      language,
      source: safePath(source),
      target:
        role === "plugin"
          ? "client/client-plugin.wasm"
          : safePath("server/" + account + ".wasm"),
    }));
}

async function rustTarget(project, files, log, role, account) {
  const { cargoDriver, withCargoInputs } = await import("./cargo-driver.mjs");
  const name =
    role === "query"
      ? "r-" + account
      : role === "plugin"
        ? account + "-client-plugin"
        : role === "verify"
          ? "verify-tkt"
          : account;
  const debug = new Set([name, "wrap_" + name.replaceAll("-", "_")]);
  return withCargoInputs(async (attempt) => {
    const d = await cargoDriver(project, log, attempt, undefined, debug);
    for (const path of [
      "client-plugin/api/schema.bin",
      "client-plugin/api/node.bin",
    ])
      d.fs.writeFile(d.root + "/" + path, read(files, path));
    // Build the selected crate and its transitive inputs in Cargo driver order.
    // SDK rlibs retain their original compilation flags.
    const needed = new Set();
    function visit(crate) {
      if (needed.has(crate)) return;
      needed.add(crate);
      debug.add(crate); // include project-owned shared types and libraries
      for (const child of d.units.get(crate).dependencies) visit(child);
    }
    visit(name);
    for (const [n, unit] of d.units)
      if (needed.has(n) && !unit.types.includes("cdylib")) await d.compile(n);
    const wasm =
      role === "plugin"
        ? d.tools.client(await d.compile(name, "cdylib"), true)
        : await d.service(name);
    return { wasm, root: d.root };
  }, log);
}

/** Compile one lab target. Pass files from this snapshot's release build
 * to reuse the generated interface metadata, never its executable code. */
export async function compileDebug(
  project,
  { target, log = () => {}, files } = {},
) {
  const targets = debugTargets(project);
  const item = target
    ? targets.find((t) => [t.target, t.source, t.role].includes(target))
    : targets[0];
  if (!item) throw Error("No matching Rust or C++ debug target.");
  const { language, role, source } = item;
  const m = JSON.parse(utf8.decode(read(project, "pside.json")));
  const inputs = sourceLayout(project);
  const app = JSON.parse(utf8.decode(read(inputs, "release/psibase.json")));
  checkComponents(inputs, m, app.account);
  const { generated } = await resolveInterfaces(inputs);
  const bound = new Map([...inputs, ...generated]);
  log("Debug  " + source + " · DWARF 4");
  let wasm,
    root = "/work";
  if (role === "module") {
    const code = utf8.decode(read(bound, source));
    const libs = await libraryPlan(inputs);
    wasm =
      language === "cpp"
        ? await (await import("./cpp.mjs")).compileCpp(code, bound, source)
        : await (
            await import("./rust.mjs")
          ).compileRust(code, libs, groupLibraries(inputs), source);
  } else {
    const { validateCargo, buildCargo } = await import("./cargo.mjs");
    validateCargo(bound, m, app);
    files ??= (await buildCargo(bound, log)).files;
    const metadata = extractSchemas(read(files, item.target));
    if (language === "cpp") {
      const { generateBindings } = await import("./interface-bindings.mjs");
      const { compileCppService } = await import("./cpp-service.mjs");
      const own = generateBindings(
        read(files, "schema/" + app.account + ".json"),
      );
      wasm = await compileCppService(bound, source, log, undefined, own, true);
    } else {
      ({ wasm, root } = await rustTarget(bound, files, log, role, app.account));
    }
    wasm = embedSchemas(wasm, metadata);
  }
  const module = await WebAssembly.compile(wasm);
  for (const section of [".debug_line", ".debug_info"])
    if (!WebAssembly.Module.customSections(module, section)[0]?.byteLength)
      throw Error(
        "No " + section + " in " + source + ". Update the PsiDE SDK.",
      );
  return { ...item, wasm, root };
}
