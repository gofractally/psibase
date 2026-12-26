import { parseArgs } from "node:util";
import { readTree, createTree } from "./host.mjs";
import { checkDependencies, dependencyTool } from "./dependency-reads.mjs";
import {
  resolveInterfaces,
  describeCheck,
  readLock,
} from "./interface-project.mjs";
import { vendorLibrary, libraryPlan } from "./project-libraries.mjs";
import { accountName, json } from "./interface-compat.mjs";

function pick(source, id) {
  accountName(id);
  for (const name of [
    "interfaces/" + id + "/service.schema.json",
    "deps/" + id + "/contract.json",
    "service/" + id + ".json",
    id + ".json",
    "service.schema.json",
  ])
    if (source.has(name)) return source.get(name);
  throw Error("No schema for @" + id + " in the selected folder");
}

export async function main(argv) {
  const { positionals, values } = parseArgs({
    args: argv,
    allowPositionals: true,
    options: Object.fromEntries(
      [
        "report",
        "network",
        "account",
        "methods",
        "out",
        "publisher",
        "source",
      ].map((k) => [k, { type: "string" }]),
    ),
  });
  const [action, dir] = positionals;
  if (!dir || positionals.length !== 2)
    throw Error(
      "Use deps list|check|add|update|remove|bindings|vendor|export PROJECT [options]",
    );
  if (values.network && values.source)
    throw Error("Choose a network or local source");
  const input = await readTree(dir);
  const files = input.has("source/pside.json")
    ? new Map(
        [...input]
          .filter(([name]) => name.startsWith("source/"))
          .map(([name, b]) => [name.slice(7), b]),
      )
    : input;
  if (!files.has("pside.json"))
    throw Error("Expected a project or source-bearing release.");
  const source = values.source ? await readTree(values.source) : null;
  const target = source
    ? {
        contract: async (id) => pick(source, id),
        plugin: async (id) => {
          const data =
            source.get(id + ".wasm") ??
            source.get(id + ".wasm.br") ??
            source.get("client/client-plugin.wasm");
          if (!data)
            throw Error(
              "Missing client plugin for @" + id + " in the selected folder",
            );
          return data;
        },
        querySchema: async (id) => {
          const data =
            source.get(id + ".bin") ?? source.get("schema/schema.bin");
          if (!data)
            throw Error(
              "Missing query schema for @" + id + " in the selected folder",
            );
          return data;
        },
      }
    : undefined;
  let report, output, message;
  if (action === "vendor") {
    if (!source)
      throw Error(
        "Choose a library directory with --source and identify its --publisher.",
      );
    output = await vendorLibrary(files, source, values.publisher);
    message = "Vendored source library into a new project snapshot.";
  } else if (action === "check") {
    await libraryPlan(files);
    await resolveInterfaces(files, { partial: true });
    report = await checkDependencies(files, {
      target,
      network: values.network,
    });
    if (source) report.target = "Selected local snapshot";
    message = describeCheck(report);
  } else if (action === "export") {
    const id = accountName(values.account);
    const root = "interfaces/" + id + "/";
    output = new Map(
      [...input]
        .filter(([p]) => p.startsWith(root))
        .map(([p, b]) => [p.slice(root.length), b]),
    );
    if (!output.size)
      throw Error("Choose a built provider folder with interfaces for @" + id);
    message = "Exported interface @" + id;
  } else {
    const res = await dependencyTool(files, {
      ...values,
      action,
      from: source ? json(pick(source, values.account)) : undefined,
    });
    if (action === "list") {
      report = {
        ...readLock(files),
        resolvedLibraries: Object.fromEntries(await libraryPlan(files)),
      };
      message = JSON.stringify(report, null, 2);
    } else message = res.message;
    output = res.files ?? (values.out ? res.bindings : undefined);
  }
  if (output) {
    if (!values.out)
      throw Error("Choose --out NEW_DIR for the resulting snapshot.");
    await createTree(values.out, output);
  } else if (values.out)
    throw Error("This command prints a report. Omit --out.");
  console.log(
    values.report === "json"
      ? JSON.stringify(report ?? { message }, null, 2)
      : message,
  );
  if (report?.ok === false) process.exitCode = 1;
}
