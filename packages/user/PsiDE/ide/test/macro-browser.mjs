// Rebuild a macro crate and two dependents entirely in Wasm. Run the exact
// same fixture in Node and the two browser worker engines. Pass --node to
// omit Playwright when exercising only the compiler process adapter.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { serve } from "../host.mjs";

async function scenario(base) {
  const load = (path) => import(new URL(path, base).href);
  const [
    { MemFS },
    { WASI, ExitError },
    { attachMacroHost },
    { bytes },
    { default: libs },
  ] = await Promise.all(
    [
      "sdk/rust/fs.mjs",
      "sdk/rust/wasi.mjs",
      "macro-host.mjs",
      "sdk/input.mjs",
      "sdk/rust/libs.mjs",
    ].map(load),
  );
  const preopens = ["/", "/sysroot", "/work", "/tmp", "/out"];
  const fs = new MemFS();
  for (const p of preopens) fs.mkdir(p);
  const manifest = JSON.parse(
    new TextDecoder().decode(await bytes("cargo/manifest.json")),
  );
  const compiler = await WebAssembly.compile(await bytes("rust/rustc.wasm"));
  for (const name of libs)
    fs.writeFile(
      "/sysroot/lib/rustlib/wasm32-wasip1/lib/" + name,
      await bytes("rust/" + name),
    );
  for (const { path, sha256 } of manifest.files)
    if (path.startsWith("/sysroot/"))
      fs.writeFile(path, await bytes("cargo/files/" + sha256));
  const env = [
    "RUSTC_BOOTSTRAP=1",
    "PSISERVE_WASM_CWD=/work",
    "PWD=/work",
    "TMPDIR=/tmp",
    "CARGO=/sdk/cargo",
    "RUSTC=/sdk/rustc",
    "RUST_SYSROOT=/sysroot",
    "CARGO_MANIFEST_DIR=/work/app",
  ];
  function run(wasm, args, expected = 0) {
    let output = "",
      status = 0;
    const capture = (s) => {
      output += s;
    };
    const w = new WASI({
      fs,
      env,
      preopens,
      args,
      stdout: capture,
      stderr: capture,
    });
    const imports = w.imports();
    attachMacroHost(imports, w, { compiler, preopens });
    const instance = new WebAssembly.Instance(wasm, imports);
    w.bind(instance);
    try {
      instance.exports._start();
    } catch (e) {
      if (e instanceof ExitError) status = e.code;
      else if (
        e instanceof WebAssembly.RuntimeError &&
        output.includes("proc macro panicked")
      )
        status = 1;
      else throw Error(e.message + "\n" + output);
    } finally {
      w._flush();
    }
    if (status !== expected)
      throw Error("Unexpected exit " + status + "\n" + output);
    return output;
  }
  const flags = [
    "rustc",
    "--sysroot",
    "/sysroot",
    "--target",
    "wasm32-wasip1",
    "--edition",
    "2021",
    "-Zwasm-proc-macros",
    "-Clink-arg=--import-undefined",
  ];
  fs.writeFile("/work/Cargo.toml", '[workspace]\nmembers = ["app"]\n');
  fs.writeFile(
    "/work/app/Cargo.toml",
    '[package]\nname="app"\nversion="0.1.0"\n',
  );
  fs.writeFile(
    "/work/macros.rs",
    `
    extern crate proc_macro;
    use proc_macro::TokenStream;
    use std::{io::Write, process::{Command, Stdio}, env, fs};
    #[proc_macro_derive(Seats)]
    pub fn seats(_:TokenStream) -> TokenStream {
      "impl Hall { fn limit() -> u32 { 7 } }".parse().unwrap()
    }
    #[proc_macro_attribute]
    pub fn doubled(_:TokenStream, item:TokenStream) -> TokenStream {
      format!("{item} fn pair() -> u32 {{ 2 * price() }}").parse().unwrap()
    }
    #[proc_macro]
    pub fn read_price(_:TokenStream) -> TokenStream {
      let cargo = env::var("CARGO").unwrap();
      let root = Command::new(&cargo)
        .args(["locate-project", "--workspace", "--message-format=plain", "--manifest-path=/work/app/Cargo.toml"])
        .output().unwrap();
      assert!(root.status.success());
      assert_eq!(root.stdout, b"/work/Cargo.toml\\n");
      assert!(Command::new(&cargo).arg("build").output().is_err());
      assert!(Command::new("/bin/sh").output().is_err());
      let mut child = Command::new(env::var("RUSTC").unwrap())
        .args(["--crate-type=lib", "--crate-name=probe", "--emit=metadata", "--out-dir=/out", "-"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
      assert!(child.try_wait().unwrap().is_none());
      child.stdin.take().unwrap().write_all(b"pub const A:u8 = 4;").unwrap();
      let result = child.wait_with_output().unwrap();
      assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
      assert!(fs::metadata("/out/libprobe.rmeta").unwrap().len() > 0);
      fs::read_to_string(env::current_dir().unwrap().join("price.txt")).unwrap().parse().unwrap()
    }
    #[proc_macro]
    pub fn refuse(_:TokenStream) -> TokenStream { panic!("intentional diagnostic") }
  `,
  );
  run(compiler, [
    ...flags,
    "--crate-type=proc-macro",
    "/work/macros.rs",
    "-o",
    "/out/macros.wasm",
  ]);
  flags.push("--extern", "macros=/out/macros.wasm");
  fs.writeFile(
    "/work/app.rs",
    `
    #[derive(macros::Seats)]
    struct Hall;
    #[macros::doubled]
    fn price() -> u32 { macros::read_price!() }
    fn main() { println!("{}", Hall::limit() * pair()); }
  `,
  );
  const hashes = {};
  for (const price of [3, 5]) {
    fs.writeFile("/work/price.txt", String(price));
    const target = "/out/app.wasm";
    run(compiler, [...flags, "/work/app.rs", "-o", target]);
    const code = fs.readFile(target);
    const answer = run(await WebAssembly.compile(code), [target]);
    if (answer.trim() !== String(price * 14))
      throw Error("Unexpected macro result " + answer);
    hashes[price] = Array.from(
      new Uint8Array(await crypto.subtle.digest("SHA-256", code)),
      (n) => n.toString(16).padStart(2, "0"),
    ).join("");
  }
  fs.writeFile("/work/rejection.rs", "fn main(){ macros::refuse!() }");
  const log = run(
    compiler,
    [...flags, "/work/rejection.rs", "-o", "/out/rejection.wasm"],
    1,
  );
  if (
    !log.includes("proc macro panicked") ||
    fs.readFile("/out/rejection.wasm")
  )
    throw Error("Expected macro error");
  return hashes;
}

const reference = await scenario(new URL("../", import.meta.url).href);
assert.notEqual(reference[3], reference[5]);
console.log("Node", reference);
if (!process.argv.includes("--node")) {
  const pw = createRequire(
    process.env.PLAYWRIGHT_CORE
      ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
      : import.meta.url,
  )("playwright-core");
  const server = await serve({ port: 0 });
  const url = "http://127.0.0.1:" + server.address().port + "/";
  try {
    for (const kind of ["chromium", "webkit"]) {
      const browser = await pw[kind].launch({
        executablePath:
          kind === "webkit" ? process.env.WEBKIT : process.env.CHROME,
      });
      try {
        const page = await browser.newPage();
        await page.route(url, (route) =>
          route.fulfill({
            contentType: "text/html",
            body: "<!doctype html><title>Macro test</title>",
          }),
        );
        await page.goto(url);
        const result = await page.evaluate(
          (source) =>
            new Promise((resolve, reject) => {
              const w = new Worker(
                URL.createObjectURL(
                  new Blob([source], { type: "text/javascript" }),
                ),
                { type: "module" },
              );
              const t = setTimeout(
                () => reject(Error("Macro test timed out")),
                60000,
              );
              w.onmessage = ({ data }) => {
                clearTimeout(t);
                w.terminate();
                if (data.error) reject(Error(data.error));
                else resolve(data.hashes);
              };
              w.onerror = (e) => {
                clearTimeout(t);
                w.terminate();
                reject(Error(e.message));
              };
            }),
          "(" +
            scenario.toString() +
            ")(" +
            JSON.stringify(url) +
            ").then(hashes=>postMessage({hashes}),e=>postMessage({error:e.message}))",
        );
        assert.deepEqual(result, reference);
        console.log(kind, "macro outputs matched");
      } finally {
        await browser.close();
      }
    }
  } finally {
    server.close();
  }
}
