// Compile a relocatable object. Only C++ inputs from the snapshot are
// mounted, never the host include path, compiler cache or Node filesystem.
import { MemFS } from "./sdk/cpp/fs.mjs";
import { WASI, ExitError } from "./sdk/cpp/wasi.mjs";
import { safePath } from "./files.mjs";

export const isCppSource = path => /^(services|shared)\/.+\.(cpp|hpp|h)$/.test(path);

export async function compileServiceObject(files, source, clangBytes, log = () => {}) {
  const fs = new MemFS();
  const preopens = ["/", "/work", "/tmp", "/sysroot"];
  for (const p of preopens) fs.mkdir(p);
  for (const [path, data] of files)
    if (isCppSource(path))
      fs.writeFile("/work/" + safePath(path), data);
  const args = [
    "clang++",
    "--target=wasm32-unknown-unknown",
    "-std=c++20",
    "-ffreestanding",
    "-fno-exceptions",
    "-fno-rtti",
    "-fno-stack-protector",
    "-nostdinc",
    "-Werror=date-time",
    "-O0",
    "-c",
    "/work/" + safePath(source),
    "-o",
    "/tmp/logic.o",
  ];
  let output = "";
  const write = (s) => {
    if (output.length < 16384) output += s;
  };
  const wasi = new WASI({
    args,
    env: ["PWD=/work", "TMPDIR=/tmp", "LANG=C", "SOURCE_DATE_EPOCH=946684800"],
    fs,
    preopens,
    stdout: write,
    stderr: write,
  });
  log("Clang  " + source + " · C++20");
  const { instance } = await WebAssembly.instantiate(clangBytes, wasi.imports());
  wasi.bind(instance);
  let error;
  try {
    instance.exports._start();
  } catch (e) {
    if (!(e instanceof ExitError && e.code === 0)) error = e;
  } finally {
    wasi._flush();
  }
  const data = fs.readFile("/tmp/logic.o");
  if (error || !data?.length)
    throw Error(
      "C++ service compilation failed\n" +
        (output.trim() || error?.message || source),
    );
  return data;
}
