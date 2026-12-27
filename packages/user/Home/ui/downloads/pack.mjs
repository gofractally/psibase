// THE DESKTOP APP'S DOWNLOADS, MADE READY TO PUBLISH (README, decision 41): a folder with one archive for each
// platform a build exists for, and the list the dock's pages read, `downloads.pjson`.
//
//     cd packages/user/Home/ui
//     yarn node downloads/pack.mjs --out <folder> --version 0.29.0 --commit <commit> --built 2026-12-12 \
//         --add macos-arm64=<path to psibrowser> [--note macos-arm64="…"] [--add linux-x64=<path> …]
//
// For each `--add <os>-<arch>=<program>` it makes `<folder>/psibrowser-<version>-<os>-<arch>.tar.gz`, which holds the
// program and a README (for macOS: README-macos.txt beside this file, which says how to run it and what macOS does
// with a build that is not notarized). The list has, for each archive, its size and SHA-256, and for macOS HOW IT IS
// SIGNED AS THIS MACHINE'S OWN TOOLS SAY (`codesign`, `spctl`): nothing of that is assumed.
//
// THE LIST IS PJSON, as every document of a psibase app is (it is written with psio's own encoder, the source the
// build fetches to external/psio; nothing is packed by hand), and is read back here before it is left. What it holds
// is src/downloads-core.ts `Downloads`. Then: publish.sh, beside this file.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { transformWithEsbuild } from "vite";

const here = path.dirname(new URL(import.meta.url).pathname);
const args = process.argv.slice(2);
const one = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
const many = (name) => args.flatMap((arg, i) => (arg === name ? [args[i + 1]] : []));
const out = one("--out");
const version = one("--version");
const commit = one("--commit") ?? "";
const built = one("--built") ?? new Date().toISOString().slice(0, 10);
const source = one("--source") ?? "rust/node/psibrowser";
const adds = many("--add").map((add) => add.split("="));
const notes = Object.fromEntries(many("--note").map((note) => [note.slice(0, note.indexOf("=")), note.slice(note.indexOf("=") + 1)]));
if (!out || !version || !adds.length || adds.some(([platform, file]) => !/^[a-z]+-[a-z0-9]+$/.test(platform) || !file)) {
    console.error("usage: yarn node downloads/pack.mjs --out <folder> --version <v> [--commit <c>] [--built <date>] --add <os>-<arch>=<program> [--note <os>-<arch>=<text>]");
    process.exit(2);
}

/** psio's pjson, as the build has it (TypeScript, turned into a script here: vite's own transform). */
const psio = async () => {
    const from = path.resolve(here, "../../../../../external/psio/js/src");
    const to = fs.mkdtempSync(path.join(os.tmpdir(), "home-downloads-"));
    for (const name of ["pjson", "xxh3"]) fs.writeFileSync(path.join(to, `${name}.mjs`), (await transformWithEsbuild(fs.readFileSync(path.join(from, `${name}.ts`), "utf8"), `${name}.ts`, { loader: "ts", format: "esm" })).code.replace("./xxh3.js", "./xxh3.mjs"));
    const made = await import(pathToFileURL(path.join(to, "pjson.mjs")).href);
    fs.rmSync(to, { recursive: true });
    return made;
};
const sha256 = (file) => createHash("sha256").update(fs.readFileSync(file)).digest("hex");
const said = (command, params) => {
    try {
        return execFileSync(command, params, { stdio: ["ignore", "pipe", "pipe"], encoding: "utf8" });
    } catch (failed) {
        return `${failed.stdout ?? ""}${failed.stderr ?? ""}`;
    }
};
/** How a macOS program is signed, by the system's own tools. */
const signingOf = (program) => {
    if (process.platform !== "darwin") return {};
    const sign = said("codesign", ["-dv", "--verbose=2", program]) + execFileSync("sh", ["-c", 'codesign -dv --verbose=2 "$0" 2>&1 || true', program], { encoding: "utf8" });
    const assess = execFileSync("sh", ["-c", 'spctl --assess --type execute -vv "$0" 2>&1 || true', program], { encoding: "utf8" });
    const developer = /Authority=Developer ID Application/.test(sign);
    const signed = developer ? "developer-id" : /Signature=adhoc/.test(sign) ? "ad-hoc" : "none";
    return { signed, notarized: developer && /source=Notarized Developer ID/.test(assess) };
};

fs.mkdirSync(out, { recursive: true });
const files = [];
for (const [platform, program] of adds) {
    const [system, arch] = platform.split("-");
    const folder = `psibrowser-${version}-${platform}`;
    const archive = `${folder}.tar.gz`;
    const signing = system === "macos" ? signingOf(program) : {};
    const work = fs.mkdtempSync(path.join(os.tmpdir(), "home-pack-"));
    fs.mkdirSync(path.join(work, folder));
    fs.copyFileSync(program, path.join(work, folder, "psibrowser"));
    fs.chmodSync(path.join(work, folder, "psibrowser"), 0o755);
    const readme = path.join(here, `README-${system}.txt`);
    if (!fs.existsSync(readme)) throw new Error(`there is no README for ${system} (${readme}): a download says how it is run`);
    const signedAs = signing.signed === "ad-hoc" ? "its signature is ad hoc, the linker's own" : signing.signed === "none" ? "it has no signature" : "see below";
    const words = { version, built, source, commit: commit || "commit not recorded", archive, folder, signed: signedAs };
    fs.writeFileSync(path.join(work, folder, "README.txt"), fs.readFileSync(readme, "utf8").replace(/\{(\w+)\}/g, (all, name) => words[name] ?? all));
    // (No `._` files of this Mac's in the archive, and the same bytes whoever packs it: names sorted, no owner.)
    execFileSync("tar", ["czf", path.resolve(out, archive), "-C", work, folder], { env: { ...process.env, COPYFILE_DISABLE: "1" } });
    fs.rmSync(work, { recursive: true });
    files.push({ os: system, arch, path: archive, size: fs.statSync(path.join(out, archive)).size, sha256: sha256(path.join(out, archive)), ...signing, ...(notes[platform] ? { note: notes[platform] } : {}) });
}
const list = { v: 1, program: "psibrowser", version, commit, built, source, files };
const { pjsonEncode, pjsonDecode, PjsonObject, PjsonRows } = await psio();
/** What was decoded, as plain values (src/pjson.ts `plain` is the page's same reading). */
const plain = (value) =>
    value instanceof PjsonObject
        ? Object.fromEntries(value.entries.map(([key, member]) => [key, plain(member)]))
        : value instanceof PjsonRows
          ? value.records.map(plain)
          : value instanceof Map
            ? Object.fromEntries([...value].map(([key, member]) => [key, plain(member)]))
            : Array.isArray(value)
              ? value.map(plain)
              : typeof value === "bigint"
                ? Number(value)
                : value;
const bytes = pjsonEncode(list);
if (JSON.stringify(plain(pjsonDecode(bytes))) !== JSON.stringify(list)) throw new Error("the list does not read back as it was written");
fs.writeFileSync(path.join(out, "downloads.pjson"), bytes);
console.log(JSON.stringify(list, null, 2));
console.log(`${out}: ${files.length} archive(s), downloads.pjson ${bytes.length} bytes`);
