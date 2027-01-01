import { spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "vite";

const here = path.dirname(fileURLToPath(import.meta.url));
const ui = path.join(here, "../ui");
const dist = path.join(ui, "dist");
const settings = path.join(here, "../site-settings");
const example = path.join(here, "../../../../examples/sealed-sum/target/wasm32-unknown-unknown/release/sealed_sum.wasm");
const playwright = createRequire(process.env.PLAYWRIGHT_FROM ? path.join(process.env.PLAYWRIGHT_FROM, "/") : import.meta.url)("playwright-core");
const engines = process.argv.slice(2);
if (!engines.length || !fs.existsSync(path.join(dist, "runner.html"))) {
    console.error("usage: build the vault's pages first (yarn build in ui/), then name the engines: chromium webkit");
    process.exit(2);
}
// THE TERMINAL'S HALF (rust/psicl): the program of psicl's own tests (`cargo test --no-run -p psicl --bin psicl` names
// it), where the walk is also to hand its records to a terminal's vault and open the terminal's. Not named: not run.
const terminal = process.env.SEALED_RUN_TERMINAL;
const TERMINALS_HALF = "sealed_modules::tests::the_terminals_vault_opens_what_the_browsers_vault_sealed_and_seals_what_the_browsers_opens";

const bundled = async (entry) => {
    const made = await build({
        configFile: false,
        logLevel: "silent",
        root: ui,
        resolve: { alias: { "@psibase/common-lib/tapos": path.join(ui, "../../CommonApi/common/packages/common-lib/src/tapos.ts") } },
        build: { write: false, minify: false, target: "esnext", lib: { entry, formats: ["es"], fileName: "bundle" }, rollupOptions: { output: { inlineDynamicImports: true } } },
    });
    return made[0].output[0].code;
};
const seedScript = await bundled(path.join(here, "sealed-run-seed.ts"));
const forTerminal = terminal ? await import(`data:text/javascript;base64,${Buffer.from(await bundled(path.join(here, "sealed-run-terminal.ts"))).toString("base64")}`) : undefined;
const kit = await import(`data:text/javascript;base64,${Buffer.from(await bundled(path.join(ui, "src/sealed/wasm.testkit.ts"))).toString("base64")}`);

const CHAIN = "07".repeat(32);
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".txt": "text/plain", ".json": "application/json", ".wasm": "application/wasm" };
const pathPolicies = JSON.parse(fs.readFileSync(path.join(settings, "_csp-paths"), "utf8"));
const sitePolicy = fs.readFileSync(path.join(settings, "_csp"), "utf8").trim();
const HARNESS_POLICY = "default-src 'none';script-src 'self';connect-src 'self';frame-ancestors {{root}} *.{{root}};";

let root = "";
const supervisorPage = () => `<!doctype html><title>stand-in for Supervisor</title><body><script>
const VAULT = "http://vault.${root}";
const waiting = new Map();
let ready;
const isReady = new Promise((r) => (ready = r));
addEventListener("message", (ev) => {
    if (ev.origin !== VAULT) return;
    if (ev.data?.harness === "seeded") window.seeded?.();
    if (ev.data?.type === "vault-ready") ready();
    if (ev.data?.type === "vault-reply") {
        waiting.get(ev.data.id)?.(ev.data);
        waiting.delete(ev.data.id);
    }
});
window.seed = (asked) => new Promise((resolve) => {
    const frame = document.createElement("iframe");
    window.seeded = () => (frame.remove(), resolve());
    frame.src = VAULT + "/harness/seed.html#" + asked;
    document.body.append(frame);
});
window.openVault = async () => {
    const frame = document.createElement("iframe");
    frame.id = "vault";
    frame.src = VAULT + "/frame.html";
    document.body.append(frame);
    await isReady;
};
window.ask = (request, service = "host") => new Promise((resolve) => {
    const id = crypto.randomUUID();
    // THE MESSAGE CARRIES BYTES AS BYTES (a Uint8Array). The walk writes them as text, a module's as base64 and the
    // rest as hex: they are turned here, and every Uint8Array of the answer is handed back to the walk as hex.
    const asHex = (value) => value instanceof Uint8Array ? Array.from(value, (b) => b.toString(16).padStart(2, "0")).join("") : Array.isArray(value) ? value.map(asHex) : value && typeof value === "object" ? Object.fromEntries(Object.entries(value).map(([name, member]) => [name, asHex(member)])) : value;
    waiting.set(id, (reply) => resolve(asHex(reply)));
    setTimeout(() => waiting.delete(id) && resolve({ ok: false, code: "unavailable", message: "the vault did not answer" }), 30000);
    const bytes = (text) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
    const ofHex = (text) => Uint8Array.from(text.match(/../g) ?? [], (b) => parseInt(b, 16));
    if (typeof request.module === "string") request.module = bytes(request.module);
    if (request.libraries) request.libraries = request.libraries.map(bytes);
    if (typeof request.hash === "string") request.hash = ofHex(request.hash);
    if (Array.isArray(request.records)) request.records = request.records.map(ofHex);
    if (typeof request.args === "string") request.args = ofHex(request.args);
    document.getElementById("vault").contentWindow.postMessage({ type: "vault-request", id, service, account: "host", request }, VAULT);
});
</script>`;
const appPage = () => `<!doctype html><title>stand-in for an app's page</title><body><script>
window.handRunnerAPort = () => new Promise((resolve) => {
    const frame = document.createElement("iframe");
    frame.src = "http://vault.${root}/runner.html";
    frame.addEventListener("load", () => {
        const channel = new MessageChannel();
        channel.port1.onmessage = () => resolve("answered");
        frame.contentWindow.postMessage({ type: "vault-runner-port" }, "*", [channel.port2]);
        setTimeout(() => resolve("silent"), 1500);
    });
    document.body.append(frame);
});
</script>`;

const server = http.createServer((req, res) => {
    const host = (req.headers.host ?? "").split(".")[0];
    const file = new URL(req.url, "http://x").pathname;
    const send = (status, type, body, more = {}) => res.writeHead(status, { "content-type": type, "x-content-type-options": "nosniff", "cache-control": "no-cache", ...more }).end(body);
    if (host === "home") return send(200, "text/html", `<!doctype html><title>stand-in for the dock</title><body><iframe src="http://supervisor.${root}/"></iframe>`);
    if (host !== "vault") return send(200, "text/html", host === "supervisor" ? supervisorPage() : appPage());
    const shared = { "access-control-allow-origin": "*", "access-control-expose-headers": "ETag, Psibase-Site-Version" };
    if (file === "/common/chainid") return send(200, "application/json", JSON.stringify(CHAIN), shared);
    const policy = (text) => ({ "content-security-policy": text.replaceAll("{{root}}", root) });
    if (file === "/harness/seed.html") return send(200, "text/html", `<!doctype html><script type="module" src="/harness/seed.js"></script>`, policy(HARNESS_POLICY));
    if (file === "/harness/seed.js") return send(200, "text/javascript", seedScript, policy(HARNESS_POLICY));
    const sent = file === "/" ? "/index.html" : file;
    const onDisk = path.join(dist, sent);
    if (!onDisk.startsWith(dist + path.sep) || !fs.existsSync(onDisk) || !fs.statSync(onDisk).isFile()) return send(404, "text/plain", "not found", { ...shared, ...policy(pathPolicies[sent] ?? sitePolicy) });
    const body = fs.readFileSync(onDisk);
    send(200, TYPES[path.extname(sent)] ?? "application/octet-stream", body, { ...shared, etag: `"${crypto.createHash("sha256").update(body).digest("hex")}"`, ...policy(pathPolicies[sent] ?? sitePolicy) });
});
await new Promise((listening) => server.listen(0, "127.0.0.1", listening));
root = `net.localhost:${server.address().port}`;

const sha256 = (bytes) => crypto.createHash("sha256").update(bytes).digest("hex");
const base64 = (bytes) => Buffer.from(bytes).toString("base64");
const hexOf = (bytes) => Buffer.from(bytes).toString("hex");
const u64 = (value) => {
    const out = Buffer.alloc(8);
    out.writeBigUInt64LE(BigInt(value));
    return out.toString("hex");
};

let failed = 0;
const step = (ok, what, seen) => {
    if (!ok) failed++;
    console.log(`  ${ok ? "ok  " : "FAIL"} ${what}${ok || seen === undefined ? "" : `\n       seen: ${JSON.stringify(seen)}`}`);
};

const walk = async (name) => {
    const browser = await playwright[name].launch({ headless: true });
    console.log(`\n${name} ${browser.version()}`);
    try {
        const context = await browser.newContext();
        const page = await context.newPage();
        const refusedByPolicy = [];
        page.on("console", (message) => /Content Security Policy|Refused to/.test(message.text()) && refusedByPolicy.push(message.text().slice(0, 160)));
        await page.goto(`http://home.${root}/`);
        const supervisor = page.frames().find((frame) => frame.url() === `http://supervisor.${root}/`);
        await supervisor.evaluate(() => window.seed("alice"));
        await supervisor.evaluate(() => window.seed("bob"));
        await supervisor.evaluate(() => window.openVault());
        const vault = () => page.frames().find((frame) => frame.url() === `http://vault.${root}/frame.html`);
        const runners = () => page.frames().filter((frame) => frame.url() === `http://vault.${root}/runner.html`);
        const ask = (request) => supervisor.evaluate((r) => window.ask(r), request);
        const run = (module, method, records, args, more = {}) =>
            ask({ op: "ks/sealed-run", account: "alice", app: "notes", hash: sha256(module), module: base64(module), method, records, args, ...more });
        const reasonOf = (said) => (said.ok ? "answered" : `${said.code}${said.detail?.reason ? `/${said.detail.reason}` : ""}`);

        step((await vault().evaluate(() => self.isSecureContext && !!crypto.subtle)) === true, "the vault's frame is a secure context under this name");
        const compiled = await vault().evaluate(() => WebAssembly.compile(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0])).then(() => "compiled", (e) => e.name));
        step(compiled === "CompileError", "the vault's own frame may not compile wasm (its policy is unchanged in that)", compiled);
        step(runners().length === 0, "no runner exists before the first sealed run", runners().length);

        const test = kit.sealedModule();
        const wrapped = await run(test, "wrap", [], hexOf(Buffer.from("amount 250")));
        step(wrapped.ok && wrapped.value.sealed.length === 1 && wrapped.value.result === "", "a module is compiled and run in the runner, and what it says to seal comes back sealed", wrapped);
        step(wrapped.ok && !wrapped.value.sealed[0].includes(hexOf(Buffer.from("amount 250"))), "the sealed bytes do not hold the plain bytes");
        step(runners().length === 1, "the runner is one frame inside the vault's frame", runners().length);
        const record = wrapped.ok ? wrapped.value.sealed[0] : "";
        const again = await ask({ op: "ks/sealed-run", account: "alice", app: "notes", hash: sha256(test), method: "reveal", records: [record], args: "" });
        step(again.ok && Buffer.from(again.value.result, "hex").includes(Buffer.from("amount 250")), "the same module opens it, named by its hash alone: the runner kept the compiled module", again);
        step(runners().length === 1, "and it is the same runner", runners().length);

        const walls = await runners()[0].evaluate(async () => {
            const tried = async (attempt) => {
                try {
                    return await attempt();
                } catch (e) {
                    return `refused: ${e.name}`;
                }
            };
            return {
                origin: self.origin,
                localStorage: await tried(() => (localStorage.setItem("a", "b"), "written")),
                indexedDB: await tried(() => new Promise((done, fail) => {
                    const opening = indexedDB.open("x");
                    opening.onsuccess = () => done("opened");
                    opening.onerror = () => fail(opening.error ?? new Error("refused"));
                })),
                cookie: await tried(() => ((document.cookie = "a=b"), "written")),
                fetch: await tried(async () => `fetched ${(await fetch(new URL("/common/chainid", location.href))).status}`),
                vaultFrame: await tried(() => `reached ${parent.document.title}`),
                vaultStorage: await tried(() => `reached ${parent.indexedDB}`),
            };
        });
        step(walls.origin === "null", "the runner's page has no origin", walls.origin);
        for (const what of ["localStorage", "indexedDB", "cookie", "fetch", "vaultFrame", "vaultStorage"]) step(String(walls[what]).startsWith("refused"), `the runner's page is refused: ${what}`, walls[what]);

        const other = kit.sealedModule({ onlyChangesTheHash: 1 });
        const byOther = await run(other, "reveal", [record], "");
        step(reasonOf(byOther) === "invalid-input/not-sealed-here", "another module's bytes open nothing of it", byOther);
        const asBob = await run(test, "reveal", [record], "", { account: "bob" });
        step(reasonOf(asBob) === "invalid-input/not-sealed-here", "another account's vault opens nothing of it", asBob);
        const asChat = await run(test, "reveal", [record], "", { app: "chat" });
        step(reasonOf(asChat) === "invalid-input/not-sealed-here", "another app that runs the same bytes opens nothing of it", asChat);
        const changed = record.slice(0, -2) + (record.endsWith("00") ? "01" : "00");
        step(reasonOf(await run(test, "reveal", [changed], "")) === "invalid-input/not-sealed-here", "a changed record does not open");
        step(reasonOf(await run(other, "wrap", [], "", { hash: sha256(test) })) === "invalid-input/not-this-module", "bytes handed under another module's hash are refused");
        step(reasonOf(await run(kit.sealedModule({ imports: ["clock"] }), "wrap", [], "")) === "invalid-input/module-refused", "a module that imports more than randomness is refused");
        step(reasonOf(await run(kit.sealedModule({ start: true }), "wrap", [], "")) === "invalid-input/module-refused", "a module with a start function is refused");
        step(reasonOf(await run(kit.sealedModule({ memory: [0x00, 1] }), "wrap", [], "")) === "invalid-input/module-refused", "a module whose memory states no most is refused");
        step(reasonOf(await run(kit.sealedModule({ run: kit.RUN.traps }), "wrap", [], "")) === "invalid-input/module-failed", "a module that traps has failed, and the runner goes on");
        const random = await run(kit.sealedModule({ imports: ["random"], run: kit.RUN.answersEightRandomBytes }), "any", [], "");
        const randomAgain = await run(kit.sealedModule({ imports: ["random"], run: kit.RUN.answersEightRandomBytes }), "any", [], "");
        step(random.ok && randomAgain.ok && random.value.result.length === 16 && random.value.result !== randomAgain.value.result, "a module is given randomness", [random, randomAgain]);
        const counted = [];
        for (let i = 0; i < 3; i++) counted.push((await run(kit.sealedModule({ run: kit.RUN.answersHowOftenItsInstanceRan }), "count", [], "")).value?.result);
        step(counted.every((count) => count === "01000000"), "each call is an instance of its own: nothing is kept from one call to the next", counted);
        step(reasonOf(await ask({ op: "ks/sealed-run", account: "alice", app: "notes", hash: sha256(test), module: base64(test), method: "wrap", records: [], args: "" })) === "answered" && reasonOf(await supervisor.evaluate((r) => window.ask(r, "notes"), { op: "ks/sealed-run", account: "alice", app: "notes", hash: sha256(test), method: "wrap", records: [], args: "" })) === "invalid-input", "an app's own request for a sealed run is refused: only Supervisor's host asks");

        if (terminal) {
            // THE SAME RECORDS IN A TERMINAL'S VAULT, BOTH WAYS. The two vaults meet in a folder: this one's records,
            // the module's bytes, and for each account the record a sign-in through the browser hands a terminal
            // (sealed-run-terminal.ts). The terminal's half is psicl's own code from a plugin's call to its vault
            // process (rust/psicl/src/sealed_modules.rs, its test of that name); what it sealed it leaves there.
            const dir = fs.mkdtempSync(path.join(os.tmpdir(), "sealed-run-both-"));
            const files = [];
            const put = (name, what) => (fs.writeFileSync(path.join(dir, name), what), files.push(name));
            const said = (name) => (fs.existsSync(path.join(dir, name)) ? (files.push(name), fs.readFileSync(path.join(dir, name), "utf8")) : "");
            const sealedHere = await run(test, "wrap", [], hexOf(Buffer.from("sealed in the browser")));
            put("module.wasm", test);
            put("other.wasm", other);
            put("from-browser.hex", sealedHere.value?.sealed?.[0] ?? "");
            for (const account of ["alice", "bob"]) put(`record-${account}.json`, forTerminal.recordFor(account, CHAIN));
            const sum = fs.existsSync(example) ? fs.readFileSync(example) : undefined;
            if (sum) {
                const amounts = [];
                for (const amount of [250, 1, 49]) amounts.push((await run(sum, "put", [], u64(amount))).value?.sealed?.[0]);
                put("sum.wasm", sum);
                put("sum-from-browser.json", JSON.stringify(amounts));
            }
            const ran = spawnSync(terminal, [TERMINALS_HALF, "--exact", "--ignored", "--nocapture"], { env: { ...process.env, PSICL_SEALED_EXCHANGE: dir }, encoding: "utf8" });
            const output = `${ran.stdout ?? ""}${ran.stderr ?? ""}`;
            step(ran.status === 0 && /test result: ok\. 1 passed/.test(output), "the terminal's half ran: psicl's vault, handed this account's vault secret as a sign-in through the browser hands it", output.slice(-1500));
            for (const line of output.split("\n").filter((line) => line.startsWith("terminal: "))) console.log(`       ${line}`);

            const fromTerminal = said("from-terminal.hex");
            const opened = await run(test, "reveal", [fromTerminal], "");
            step(opened.ok && Buffer.from(opened.value.result, "hex").includes(Buffer.from("sealed in the terminal")), "this vault opens what the terminal's vault sealed with the same module for the same app and account", opened);
            step(reasonOf(await run(test, "reveal", [fromTerminal], "", { account: "bob" })) === "invalid-input/not-sealed-here", "the terminal's record: another account's vault here opens nothing of it");
            step(reasonOf(await run(test, "reveal", [fromTerminal], "", { app: "chat" })) === "invalid-input/not-sealed-here", "the terminal's record: another app that runs the same bytes here opens nothing of it");
            step(reasonOf(await run(other, "reveal", [fromTerminal], "")) === "invalid-input/not-sealed-here", "the terminal's record: a module whose bytes differ in one byte opens nothing of it");
            const byShared = await run(test, "reveal", [said("from-terminal-shared.hex")], "");
            step(byShared.ok && Buffer.from(byShared.value.result, "hex").includes(Buffer.from("by a shared module")), "this vault opens what the terminal sealed in a run of the same bytes as another package's module (`sealed_run_shared`): the key is the app's and the bytes'", byShared);
            if (sum) {
                const theirs = JSON.parse(said("sum-from-terminal.json") || "[]");
                const total = await run(sum, "sum", theirs, "");
                step(total.ok && theirs.length === 2 && total.value.result === u64(15), "the example module (Rust): the amounts the terminal's vault sealed (7 and 8) are summed here: 15", total);
            }
            for (const name of new Set(files)) fs.rmSync(path.join(dir, name), { force: true });
            fs.rmdirSync(dir);
        } else {
            console.log("  (the terminal's half was not run: SEALED_RUN_TERMINAL names no program)");
        }

        const library = kit.sealedModule({ onlyChangesTheHash: 9 });
        const caller = kit.sealedModule({ imports: [{ library: kit.libraryName(sha256(library)) }], run: kit.CALLS.andAnswersWhatItSaid(0) });
        const lacking = await run(caller, "wrap", [], hexOf(Buffer.from("through a library")));
        step(reasonOf(lacking) === "invalid-input/library-needed" && lacking.detail.package === "tools" && lacking.detail.module === "prove" && lacking.detail.hash === sha256(library), "a module that calls a library is not run while the runner lacks the library: the vault says which one, by package, module and hash", lacking);
        const wrongBytes = await run(caller, "wrap", [], "", { libraries: [base64(other)] });
        step(reasonOf(wrongBytes) === "invalid-input/library-needed", "bytes that are not the library named leave it lacking: the vault names a library by the hash it makes of the bytes", wrongBytes);
        const called = await ask({ op: "ks/sealed-run", account: "alice", app: "notes", hash: sha256(caller), libraries: [base64(library)], method: "wrap", records: [], args: hexOf(Buffer.from("through a library")) });
        step(called.ok && called.value.sealed.length === 1, "handed the library's bytes, the module calls it, and what the library answered is sealed for the module", called);
        const viaLibrary = called.ok ? called.value.sealed[0] : "";
        const opened = await ask({ op: "ks/sealed-run", account: "alice", app: "notes", hash: sha256(caller), method: "reveal", records: [viaLibrary], args: "" });
        step(opened.ok && Buffer.from(opened.value.result, "hex").includes(Buffer.from("through a library")), "the same module opens it through the library again, named by its hash alone: the runner kept both", opened);
        step(reasonOf(await run(library, "reveal", [viaLibrary], "")) === "invalid-input/not-sealed-here", "the library run as a module opens nothing the calling module sealed: the key is the calling module's");
        step(reasonOf(await run(caller, "reveal", [viaLibrary], "", { app: "chat" })) === "invalid-input/not-sealed-here", "another app that runs the same module and library opens nothing of it");
        const second = kit.sealedModule({ imports: [{ library: kit.libraryName(sha256(library), "range-proof", "prove.v2") }], run: kit.CALLS.andAnswersWhatItSaid(0), onlyChangesTheHash: 3 });
        const shared = await run(second, "wrap", [], hexOf(Buffer.from("x")), { app: "chat" });
        step(shared.ok && shared.value.sealed.length === 1, "another app's module that names the same library is not asked for it: one compiled copy serves both", shared);
        const twice = kit.sealedModule({ imports: [{ library: kit.libraryName(sha256(kit.sealedModule({ run: kit.RUN.answersHowOftenItsInstanceRan }))) }], run: kit.CALLS.twiceAndAnswersWhatItSaidLast(0) });
        const counts = [];
        for (let i = 0; i < 2; i++) counts.push((await run(twice, "count", [], "", { libraries: [base64(kit.sealedModule({ run: kit.RUN.answersHowOftenItsInstanceRan }))] })).value?.result);
        step(counts.every((count) => count === "02000000"), "a library has one instance for a run and a new one for the next: two calls in a run count 2, every run", counts);
        const viaTrap = kit.sealedModule({ imports: [{ library: kit.libraryName(sha256(kit.sealedModule({ run: kit.RUN.traps }))) }], run: kit.CALLS.andAnswersWhatItSaid(0) });
        step(reasonOf(await run(viaTrap, "wrap", [], "", { libraries: [base64(kit.sealedModule({ run: kit.RUN.traps }))] })) === "invalid-input/module-failed", "a library that traps fails the run, and the runner goes on");
        const top = kit.sealedModule({ imports: [{ library: kit.libraryName(sha256(caller), "tools", "middle") }], run: kit.CALLS.andAnswersWhatItSaid(0) });
        step(reasonOf(await run(top, "wrap", [], "")) === "invalid-input/module-refused", "a library that itself calls a library is refused as one");
        step(reasonOf(await run(kit.sealedModule({ imports: [{ library: `lib:tools/prove@${"5e".repeat(31)}` }] }), "wrap", [], "")) === "invalid-input/module-refused", "an import that names no library by a whole hash is refused");

        if (fs.existsSync(example)) {
            const sum = fs.readFileSync(example);
            const put = [];
            for (const amount of [250, 1, 49]) put.push(await run(sum, "put", [], u64(amount)));
            const amounts = put.map((said) => said.value?.sealed?.[0]);
            step(put.every((said) => said.ok && said.value.sealed.length === 1 && said.value.result.length === 16), "the example module (Rust): `put` seals an amount and answers the record's id", put);
            const total = await run(sum, "sum", amounts, "");
            step(total.ok && total.value.result === u64(300) && total.value.sealed.length === 0, "the example module: `sum` of a list of three sealed amounts answers 300 and seals nothing", total);
            const merged = await run(sum, "merge", amounts, "");
            const ofMerged = merged.ok ? await run(sum, "sum", merged.value.sealed, "") : merged;
            step(ofMerged.ok && ofMerged.value.result === u64(300), "the example module: `merge` opens the list, seals one record of the sum, and that record opens again", [merged, ofMerged]);
            step(reasonOf(await run(sum, "take", [], "")) === "invalid-input/module-declined", "the example module: its own refusal is said as that");
            step(reasonOf(await run(test, "reveal", [amounts[0]], "")) === "invalid-input/not-sealed-here", "the example module's record opens for no other module");
            const many = [];
            for (let i = 0; i < 4; i++) many.push(...(await Promise.all(Array.from({ length: 250 }, () => run(sum, "put", [], u64(3))))).map((said) => said.value?.sealed?.[0]));
            const began = Date.now();
            const ofMany = await ask({ op: "ks/sealed-run", account: "alice", app: "notes", hash: sha256(sum), method: "sum", records: many, args: "" });
            step(ofMany.ok && ofMany.value.result === u64(3000), `the example module: 1000 sealed records are opened and summed in one call (${Date.now() - began} ms)`, reasonOf(ofMany));
        } else {
            step(false, "the example module (examples/sealed-sum) is not built: its steps were not run");
        }

        step(refusedByPolicy.filter((line) => !line.includes("/common/chainid")).length === 0, "the pages asked for nothing their policies refuse (beside what the walls test asked)", refusedByPolicy);

        const endless = kit.sealedModule({ run: kit.RUN.neverEnds });
        const began = Date.now();
        const stuck = run(endless, "wrap", [], "");
        await new Promise((wait) => setTimeout(wait, 1500));
        const alive = await Promise.race([Promise.all([page.evaluate(() => 1 + 1), supervisor.evaluate(() => 1 + 1), vault().evaluate(() => 1 + 1)]).then(() => "answering"), new Promise((late) => setTimeout(() => late("frozen"), 3000))]);
        step(alive === "answering", "while a module never ends, the page and the vault's frame go on answering", alive);
        const gaveUp = await stuck;
        step(reasonOf(gaveUp) === "invalid-input/module-failed" && Date.now() - began >= 9000, `a module that never ends is stopped (after ${Math.round((Date.now() - began) / 1000)} s) and the call has failed`, gaveUp);
        const after = await ask({ op: "ks/sealed-run", account: "alice", app: "notes", hash: sha256(test), method: "reveal", records: [record], args: "" });
        step(reasonOf(after) === "invalid-input/module-needed", "the runner that was stopped is gone with what it held: the next call is asked for the module's bytes", after);
        const fresh = await run(test, "reveal", [record], "");
        step(fresh.ok && runners().length === 1, "and a new runner opens the record sealed before", [reasonOf(fresh), runners().length]);

        const left = await ask({ op: "ks/left", app: "home" });
        step(left.ok && runners().length === 0, "a log-out of the app at the top removes the runner's frame", [left, runners().length]);
        await run(test, "reveal", [record], "");
        step(runners().length === 1, "the next sealed run makes one again", runners().length);
        await supervisor.evaluate(() => window.seed("lock=alice"));
        const locked = await run(test, "reveal", [record], "");
        step(reasonOf(locked) === "locked" && runners().length === 0, "a locked vault runs nothing, and the runner's frame is removed", [reasonOf(locked), runners().length]);

        const app = await context.newPage();
        await app.goto(`http://notes.${root}/`);
        const handed = await app.evaluate(() => window.handRunnerAPort());
        step(handed === "silent", "the runner's page framed by an app's page takes no port from it", handed);
        const alone = await context.newPage();
        await alone.goto(`http://vault.${root}/runner.html`);
        const aloneOrigin = await alone.evaluate(() => self.origin);
        step(aloneOrigin === "null", "the runner's page opened by itself has no origin either: its own policy takes it, not only the frame it is put in", aloneOrigin);
    } finally {
        await browser.close();
    }
};

for (const name of engines) {
    try {
        await walk(name);
    } catch (e) {
        step(false, `${name}: the walk stopped`, String(e).slice(0, 600));
    }
}
server.close();
console.log(failed ? `\n${failed} FAILED` : "\nall ok");
process.exit(failed ? 1 : 0);
