// Create a plain Files app folder. Run only with a new output directory.
import { mkdir, cp, readFile, writeFile } from "node:fs/promises";
import { execFileSync } from "node:child_process";
import { prepareOffline } from "./offline-prepare.mjs";
import { resolve, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
const src = fileURLToPath(new URL(".", import.meta.url));
if (!process.argv[2] || process.argv[2].startsWith("-"))
  throw Error("node assemble.mjs NEW_FOLDER [--with-tools | --release]");
const release = process.argv.includes("--release");
if (release) {
  if (process.argv.length !== 4)
    throw Error("--release includes both SDKs. Supply only an output folder and --release.");
  execFileSync(
    process.execPath,
    [join(src, "source-setup.mjs"), "--check", "--runtime-only"],
    { stdio: "inherit" },
  );
}
const out = resolve(process.argv[2]),
  rust =
    process.argv.includes("--with-rust") ||
    release || process.argv.includes("--with-tools"),
  cpp =
    process.argv.includes("--with-cpp") ||
    release || process.argv.includes("--with-tools");
await mkdir(out);
async function put(file, text) {
  const d = join(out, file);
  await mkdir(join(d, ".."), { recursive: true });
  await writeFile(
    d,
    typeof text === "string" ? text : JSON.stringify(text, null, 2) + "\n",
  );
}
const copy = (from, to) =>
  cp(join(src, from), join(out, to), { recursive: true });
for (const file of [
  "index.html",
  "mark.svg",
  "desk.css",
  "desk.mjs",
  "debug.mjs","debug-panel.mjs","debug-compile.mjs","debug-probes.mjs","debug-session.mjs",
  "ai-core.mjs",
  "ai-panel.mjs",
  "ai-client.mjs",
  "ai-workspace.mjs",
  "ai-git.mjs",
  "github.mjs",
  "github-vault.mjs",
  "github-panel.mjs",
  "github-view.mjs",
  "github-graph.mjs",
  "github-full.mjs",
  "git-sync.mjs",
  "git-panel.mjs",
  "git-store.mjs",
  "git-app.mjs",
  "git-exchange.mjs",
  "git-integrate.mjs",
  "git-diff.mjs",
  "pinned.mjs",
  "test-funding.mjs",
  "ai-practice.mjs",
  "ai-check.mjs",
  "ai-preview.mjs",
  "ai-capture.mjs",
  "ai-checkout.mjs",
  "publish.mjs",
  "deploy-panel.mjs",
  "store-read.mjs",
  "archive.mjs",
  "verify-panel.mjs",
  "verify.mjs",
  "home-shell.mjs",
  "pass.css",
  "pass-broker.mjs",
  "playground.mjs",
  "live.mjs",
  "ai-chain.mjs",
  "chain-runtime.mjs",
  "example-upgrade.mjs",
  "preview-build.mjs",
  "vim.mjs",
  "chain.mjs",
  "chain-panel.mjs",
  "engine.mjs",
  "layout.mjs",
  "app-view.mjs",
  "account-api.mjs",
  "api-docs.mjs",
  "service-api.mjs",
  "doc-markdown.mjs",
  "doc-reference.mjs",
  "dependencies.mjs",
  "dependencies.css",
  "files.mjs",
  "rust.mjs",
  "cargo.mjs",
  "compiler-cache.mjs",
  "compiler-store.mjs",
  "annotations.mjs",
  "schema-docs.mjs",
  "cpp-service.mjs",
  "interface-project.mjs",
  "interface-compat.mjs",
  "interface-bindings.mjs",
  "project-libraries.mjs",
  "ai-tools.mjs",
  "typecheck.mjs",
  "native-profile.mjs",
  "cargo-driver.mjs",
  "macro-host.mjs",
  "cargo-opt.mjs",
  "cargo-schema.mjs",
  "cpp.mjs",
  "worker.mjs",
  "git.mjs",
  "project.mjs",
  "prompt.mjs",
  "schema.mjs",
  "provenance.mjs",
]) {
  if (file === "index.html")
    await put(
      "site/index.html",
      (await readFile(join(src, file), "utf8")).replace(
        "<head>",
        '<head>\n<meta name="pside-host" content="psibase"><meta name="psibase-plugins" content="host-only">',
      ),
    );
  else await copy(file, "site/" + file);
}
await cp(join(src, "sdk"), join(out, "site/sdk"), {
  recursive: true,
  filter: (p) => {
    if (!rust && p === join(src, "sdk/rust")) return false;
    if (!rust && p.startsWith(join(src,"sdk/cargo")+"/")) return cpp && p === join(src,"sdk/cargo/psidk.json");
    if (cpp) return true;
    // Rust's Cargo driver statically imports the two shared WASI adapters.
    const path = relative(join(src, "sdk/cpp"), p);
    return path.startsWith("..") || (rust && ["", "fs.mjs", "wasi.mjs"].includes(path));
  },
});
await copy("cli/cli.wasm", "cli/cli.wasm");
const examples = JSON.parse(
  await readFile(join(src, "examples/index.json"), "utf8"),
).filter((e) => rust || !["gate", "tickets"].includes(e.folder));
for (const e of examples)
  for (const f of e.files) {
    const path = "examples/" + e.folder + "/" + f;
    await copy(path, "site/" + path);
  }
await put("site/examples/index.json", examples);
await copy("templates", "site/templates");
await copy("client/client-plugin.wasm", "client/client-plugin.wasm");
await copy("mark.svg", "appstore/img/icon.svg");
await copy("listing", "appstore");
await put("profile.json", {
  name: "PsiDE",
  category: "tools",
  summary:
    "Edit, build and preview Psibase apps on your device. Review each release in the App Store.",
});
const policy =
  "default-src 'self';script-src 'self' data: 'wasm-unsafe-eval';worker-src 'self';connect-src 'self' https: http://*.localhost:*;style-src 'self' data: 'unsafe-inline';img-src 'self' data:;frame-src 'self' supervisor.{{root}} vault.{{root}};frame-ancestors 'self' home.{{root}};base-uri 'none';form-action 'self';object-src 'none';";
await put("site/_csp", policy);
await put("psibase.json", {
  account: "pside",
  site: { "single-page": false, "content-policy": policy },
  dependencies: {
    git: { reason: "Share selected repositories and sign Git commits with your Vault." },
    github: { reason: "Connect to the GitHub repositories you approve." },
    ai: { reason: "Use a model you connect in AI for approved assistant requests." },
    ipfs: { reason: "Store the reviewed release in your Files." },
    appstore: { reason: "Approve the exact release before making it live." },
  },
});
await put(
  "terms-of-service.md",
  "Projects are saved in this browser. Export source to keep a backup. Publishing uploads public files and can replace your live site. Review the complete release and keep keys and private data outside your project.\n",
);
await prepareOffline(join(out, "site"));
if (release) {
  const { packHostedSDK } = await import("./hosted-release.mjs");
  const { files } = JSON.parse(await readFile(join(src, "source-setup.json"), "utf8"));
  await packHostedSDK(join(out, "site"), files);
}
