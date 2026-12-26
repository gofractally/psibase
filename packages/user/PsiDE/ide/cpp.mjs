// Freestanding C++ in a browser worker or command-line WebAssembly host.
import { MemFS } from "./sdk/cpp/fs.mjs";
import { WASI, ExitError } from "./sdk/cpp/wasi.mjs";
import { bytes } from "./sdk/input.mjs";
import { safePath } from "./files.mjs";
import { headerFiles } from "./project-libraries.mjs";
let tools;
async function execute(module, fs, args) {
  let output = "";
  const collect = (x) => (output += x);
  const wasi = new WASI({
    args,
    env: ["PWD=/work", "TMPDIR=/tmp", "LANG=C", "SOURCE_DATE_EPOCH=946684800"],
    fs,
    preopens: ["/", "/work", "/tmp"],
    stdout: collect,
    stderr: collect,
  });
  const inst = await WebAssembly.instantiate(module, wasi.imports());
  wasi.bind(inst);
  let failure;
  try {
    inst.exports._start();
  } catch (e) {
    if (!(e instanceof ExitError && e.code === 0)) failure = e;
  } finally {
    wasi._flush();
  }
  if (failure)
    throw Error(
      args[0] + " · " + (output.trim() || failure.message || "failed"),
    );
}
export async function compileCpp(source, project = new Map(), debugPath) {
  tools ??= Promise.all(
    ["clang", "wasm-ld"].map(async (name) =>
      WebAssembly.compile(await bytes("cpp/" + name + ".wasm")),
    ),
  ).catch((e) => {
    tools = null;
    throw e;
  });
  const [clang, ld] = await tools;
  const fs = new MemFS();
  for (const dir of ["/work", "/tmp", "/sysroot"]) fs.mkdir(dir);
  const entry = debugPath ? "/work/" + safePath(debugPath) : "/work/main.cpp";
  fs.writeFile(entry, source);
  const include = new Set();
  for (const [path,data] of headerFiles(project)) {
    fs.writeFile("/work/"+path,data);
    include.add("-I/work/"+path.split("/").slice(0,3).join("/"));
  }
  await execute(clang, fs, [
    "clang++",
    "--target=wasm32-unknown-unknown",
    "-std=c++20",
    "-ffreestanding",
    "-fno-exceptions",
    "-fno-rtti",
    "-nostdinc",
    ...include,
    "-Werror=date-time",
    ...(debugPath ? ["-O0", "-g", "-gdwarf-4"] : ["-Os", "-flto=full"]),
    "-c",
    entry,
    "-o",
    "/work/main.o",
  ]);
  await execute(ld, fs, [
    "wasm-ld",
    "--threads=1",
    "--no-entry",
    "--export-all",
    ...(debugPath ? [] : ["--strip-all", "--lto-O2"]),
    "/work/main.o",
    "-o",
    "/work/main.wasm",
  ]);
  const out = fs.readFile("/work/main.wasm");
  if (!out || !WebAssembly.validate(out))
    throw Error("Linker produced no valid WebAssembly.");
  return out;
}
