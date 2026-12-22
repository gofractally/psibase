// Assemble the AppStore release from the same package that was built and tested.
// Usage: node tools/app-folder.mjs path/to/WasmPow.psi [path/to/LuckyBlock.app]
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliCompressSync, constants } from "node:zlib";

const root = fileURLToPath(new URL("../", import.meta.url));
const archive = resolve(process.argv[2] ?? join(root, "../target/wasm32-wasip1/release/packages/WasmPow.psi"));
const out = resolve(process.argv[3] ?? join(dirname(archive), "LuckyBlock.app"));
const manifest = JSON.parse(readFileSync(join(root, "psibase.json"), "utf8"));
const account = manifest.account;
assert.equal(account, "wasmpow");
assert.deepEqual(manifest.code, { "server/service.wasm": "", "server/query.wasm": "+1" });
assert(manifest.dependencies["verify-wsm"], "The app requires the shared verify-wsm service");
assert.equal(basename(out), "LuckyBlock.app", "Choose an output folder named LuckyBlock.app");
if (existsSync(out)) {
    assert.equal(JSON.parse(readFileSync(join(out, "psibase.json"), "utf8")).account, account, "Refusing to replace a different app");
}

// Read individual package members without extracting arbitrary paths.
const members = execFileSync("unzip", ["-Z1", archive], { encoding: "utf8" }).trimEnd().split("\n");
assert.equal(new Set(members).size, members.length, "Duplicate package entry");
const read = (name) => {
    assert(members.includes(name), `Missing ${name} in ${archive}`);
    const bytes = execFileSync("unzip", ["-p", archive, name], { maxBuffer: 32 * 1024 * 1024 });
    if (name.endsWith(".wasm")) assert.equal(bytes.toString("ascii", 0, 4), "\0asm", `Invalid module ${name}`);
    return bytes;
};
const meta = JSON.parse(read("meta.json"));
assert.equal(meta.name, "WasmPow");
assert.deepEqual(meta.services.sort(), [account, account + "+1"], "Rebuild WasmPow.psi with only wasmpow and its query service");

mkdirSync(dirname(out), { recursive: true });
const stage = mkdtempSync(out + "-");
function write(path, bytes) {
    const target = join(stage, path);
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, bytes, { flag: "wx" });
}
function listing(name, limit) {
    const bytes = readFileSync(join(root, name));
    assert(bytes.length > 0 && bytes.length <= limit, `${name} must be 1 to ${limit} bytes for the AppStore`);
    write(name, bytes);
}

try {
    // The deploy transaction sets ordinary code only. A verifier belongs to
    // the network and cannot be installed or changed by this app.
    for (const [path, sub] of Object.entries(manifest.code)) {
        const source = "service/" + account + sub.replace("+", "/");
        const info = JSON.parse(read(source + ".json"));
        assert.deepEqual(info.flags, [], `${source} has service flags`);
        assert.equal(info.schema?.service, account + sub, `Missing or mismatched schema for ${source}`);
        write(path, read(source + ".wasm"));
        write(path.replace(".wasm", ".schema.json"), JSON.stringify(info.schema, null, 2) + "\n");
    }

    // Files serves the plugin directly under /client. Pages, their worker,
    // and the generator at /pow.wasm are served from the site/ subtree.
    const prefix = `data/${account}/`;
    const plugin = "client/client-plugin.wasm";
    write(plugin + ".br", brotliCompressSync(read(prefix + plugin), { params: { [constants.BROTLI_PARAM_QUALITY]: 11 } }));
    write("site/index.html", read(prefix + "index.html"));
    write("site/pow.wasm", read(prefix + "pow.wasm"));
    const pages = members.filter((entry) => entry.startsWith(prefix)).map((entry) => entry.slice(prefix.length));
    assert(pages.some((name) => /^worker-.*\.js$/.test(name)), "The mining worker is missing");
    for (const name of pages) {
        if ([plugin, "index.html", "pow.wasm"].includes(name)) continue;
        assert(/^(assets\/|worker-)[\w.-]+$/.test(name) && !name.endsWith(".wasm"), `Unexpected site file ${name}`);
        write("site/" + name, read(prefix + name));
    }
    write("site/_csp", manifest.site["content-policy"]);
    if (manifest.site["single-page"]) write("site/_spa", "");

    // AppStore/STORE.md limits each listing asset to a single chunk.
    listing("psibase.json", 16 * 1024);
    listing("profile.json", 16 * 1024);
    listing("terms-of-service.md", 32 * 1024);
    listing("appstore/listing.md", 32 * 1024);
    listing("appstore/img/icon.svg", 3072);
    listing("appstore/img/banner.svg", 6144);
    for (let n = 1; n <= 3; ++n) listing(`appstore/img/screenshot-${n}.jpg`, 256 * 1024);

    // Never carry stale Vite assets over from an earlier release.
    rmSync(out, { force: true, recursive: true });
    renameSync(stage, out);
    console.log(`Built ${out} from ${archive} (${meta.version})`);
} finally {
    rmSync(stage, { force: true, recursive: true });
}
