// node test/home-device.mjs [chromium|webkit]. Local synthetic tickets and
// loopback XIntro. Browser contexts do not share storage, cookies or keys.
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { build } from "esbuild";
import { WebSocketServer } from "ws";
const engines = createRequire(import.meta.url)(process.env.PLAYWRIGHT_CORE || "playwright-core");
import { fileURLToPath } from "node:url";
import { readFileSync } from "node:fs";
const dir = fileURLToPath(new URL(".", import.meta.url));
const engine = process.argv[2] || "chromium";
const compile = async (opts) => (await build({ absWorkingDir: dir, bundle: true, write: false, ...opts })).outputFiles[0].text;
const local = createRequire(import.meta.url);
const js = await compile({
    plugins: [
        {
            name: "vault-deps",
            setup(builder) {
                builder.onResolve({ filter: /^@(noble|scure)\// }, ({ path }) => ({ path: local.resolve(path) }));
            },
        },
    ],
    entryPoints: ["home-device.browser.ts"],
    globalName: "fixture",
    platform: "browser",
});
const codec = await compile({
    stdin: {
        resolveDir: dir,
        contents:
            'export * from "../../../../../external/psio/js/src/types";export {accountNumber} from "../../../../shared-ui/lib/account-codec"',
    },
    platform: "node",
    format: "esm",
});
const { u8, u32, u64, record, list, optional, bytes, accountNumber } = await import(
    "data:text/javascript;base64," + Buffer.from(codec).toString("base64")
);
const send = record("IntroSend", { id: u32, to: u64, app: u64, kind: u8, data: bytes, instance: optional(u64) });
const req = record("IntroRequest", { present: optional(list(u64)), send: optional(send) });
const message = record("IntroMessage", {
    hello: optional(record("IntroHello", { account: u64, instance: u64 })),
    result: optional(record("IntroResult", { id: u32, status: u8 })),
    delivery: optional(record("IntroDelivery", { from: u64, app: u64, kind: u8, data: bytes, instance: u64 })),
});
const css = readFileSync(dir + "../../../Home/ui/src/dock.css", "utf8");
const tickets = new Map(),
    links = new Map(),
    deliveries = { alice: 0, carol: 0 };
const http = createServer((r, res) => {
    res.setHeader("Cache-Control", "no-store");
    if (r.url === "/common/chainid") return res.end(JSON.stringify("07".repeat(32)));
    if (r.url === "/ticket" && r.method === "POST") {
        const user = /^Bearer fixture-(alice|carol)$/.exec(r.headers.authorization)?.[1];
        if (!user) {
            res.statusCode = 403;
            return res.end();
        }
        const ticket = randomBytes(16).toString("hex");
        tickets.set(ticket, user);
        return res.end(JSON.stringify({ ticket }));
    }
    res.setHeader("Content-Type", "text/html");
    res.end("<!doctype html><style>" + css + '</style><div id="status"></div>');
});
await new Promise((done) => http.listen(0, "127.0.0.1", done));
const origin = "http://127.0.0.1:" + http.address().port;
const ws = new WebSocketServer({ server: http, path: "/socket" });
let last = 0n;
ws.on("connection", (socket, request) => {
    const ticket = new URL(request.url, origin).searchParams.get("ticket"),
        user = tickets.get(ticket);
    if (!user) return socket.close();
    tickets.delete(ticket);
    const instance = ++last,
        account = accountNumber(user);
    const tell = (m) => socket.send(message.encodeChecked({ hello: null, result: null, delivery: null, ...m }));
    const peer = { instance, user, tell, labels: [] };
    links.set(instance, peer);
    socket.on("close", () => links.delete(instance));
    socket.on("message", (raw) => {
        const { present, send } = req.decode(new Uint8Array(raw));
        if (present) peer.labels = present;
        if (!send) return;
        const { app, id, kind, data, to } = send;
        assert.equal(to, account);
        assert.equal(app, accountNumber("supervisor"));
        assert.ok(peer.labels.includes(app));
        assert.ok(data.length <= 4096);
        assert.ok(!Buffer.from(data).includes("Alice's private note"));
        for (const remote of links.values()) {
            if (
                remote === peer ||
                remote.user !== user ||
                !remote.labels.includes(app) ||
                (send.instance !== null && send.instance !== remote.instance)
            )
                continue;
            deliveries[remote.user]++;
            remote.tell({ delivery: { from: account, app, kind, data, instance } });
        }
        tell({ result: { id, status: 0 } });
    });
    tell({ hello: { instance, account } });
});
let browser;
const errors = [],
    sites = [];
try {
    browser = await engines[engine].launch({ headless: true, ...(engine === "chromium" ? { chromiumSandbox: true } : {}) });
    async function device(user, secret = 42, context) {
        const ctx = context || (await browser.newContext({ serviceWorkers: "block" }));
        const page = await ctx.newPage();
        sites.push(page);
        page.on("pageerror", (e) => errors.push(e.message));
        page.on("console", (m) => {
            if (m.type() === "error") console.error(m.text());
        });
        await page.route("**/*", (r) => (new URL(r.request().url()).origin === origin ? r.continue() : r.abort()));
        await page.goto(origin);
        await page.addScriptTag({ content: js });
        await page.evaluate(async ([user, secret]) => (window.dev = await fixture.start(user, secret)), [user, secret]);
        return page;
    }
    const wait = (page, phase) =>
        page.waitForFunction((phase) => document.querySelector("#status").dataset.phase === phase, phase, { timeout: 12000 });
    const mac = await device("alice"),
        carol = await device("carol");
    await Promise.all([wait(mac, "waiting"), wait(carol, "waiting")]);
    assert.equal(await mac.evaluate(() => dev.write(true)), true);
    assert.equal(await mac.evaluate(() => dev.write(true, "Setting")), true);
    assert.equal(await mac.evaluate(() => dev.archive()), true);
    const phone = await device("alice");
    await Promise.all([wait(mac, "synced"), wait(phone, "synced")]);
    assert.equal(await phone.evaluate(() => dev.read()), true);
    assert.equal(await phone.evaluate(() => dev.letter()), "616263");
    assert.equal(await phone.evaluate(() => dev.letter("chat")), null);
    assert.equal(await carol.evaluate(() => dev.letter()), null);
    assert.equal(await phone.evaluate(() => dev.read("Setting")), false);
    assert.equal(await carol.evaluate(() => dev.read()), false);
    assert.equal(await carol.getAttribute("#status", "data-peers"), "0");
    const text = await phone.locator("#status").innerText();
    assert.match(text, /1 other device connected/);
    assert.match(text, /Contacts up to date/);
    const tab = await device("alice", 42, mac.context());
    await wait(tab, "synced");
    assert.equal(links.size, 3);
    await tab.close();
    await phone.evaluate(() => dev.stop());
    await wait(mac, "waiting");

    const wrong = await device("alice", 33);
    await wait(wrong, "error");
    assert.equal(await wrong.getAttribute("#status", "data-peers"), "0");
    assert.equal(await wrong.evaluate(() => dev.read()), false);
    assert.equal(await wrong.evaluate(() => dev.letter()), null);
    await wrong.close();
    assert.equal(await mac.evaluate(() => dev.write(false)), true);
    const newPhone = await device("alice", 42, phone.context());
    await wait(newPhone, "synced");
    assert.equal(await newPhone.evaluate(() => dev.read()), false);
    assert.equal(await newPhone.evaluate(() => dev.letter()), "616263");
    await newPhone.evaluate(() => dev.lock());
    await wait(newPhone, "locked");
    await wait(mac, "waiting");
    assert.deepEqual(errors, []);
    assert.equal(deliveries.carol, 0);
    console.log(
        JSON.stringify({
            engine,
            version: browser.version(),
            deliveries,
            text,
            events: await mac.evaluate(() => dev.events),
            passed: true,
        }),
    );
} catch (e) {
    for (const p of sites)
        if (!p.isClosed())
            console.error(await p.evaluate(() => [document.body.innerText, window.dev?.events]).catch(() => null));
    console.error(errors);
    throw e;
} finally {
    await browser?.close();
    ws.close();
    http.close();
}
