// AN ADDED APP'S FIRST USE OF A PERSON'S FILES (gofractally/psibase#2624), in a real browser on a running
// chain, in Home's frame, as a person who signs up:
//
//   the person adds an app whose listing states no need (in the App Store: at once, nothing sent);
//   the app's FIRST WRITE through the Files plugin, within the default, ASKS NOTHING: no approval page is
//     shown, the write succeeds, and the file is there; Files' Apps list shows the app with 256 KB;
//   the person presses Stop for the app in Files; THE SAME WRITE THEN ASKS: Files' approval page is shown
//     ("@<app> wants to keep files in your files."), and nothing is written until it is answered.
//
// The write is made by the app's own page calling its own client plugin, as the app does: APP must have a
// method of its plugin that writes one small file through `ipfs.apps` `app_write` and one that reads it back,
// each taking and answering the bytes as hex. What is read back is compared with what was written AS BYTES
// (`sameBytes`): the letters' case is the writer's of the answer (psio's JSON writer says upper case), and is
// nothing of the file's. Default: chat, `settings_write` / `settings_read`
// (packages/user/Chat/client-plugin: the sealed seed file; at most 4096 bytes).
//
//   node added-app.mjs <port>
//   env: PSIBASE_HOST, PSIBASE_CA, NODE_EXTRA_CA_CERTS, SHOTS,
//        APP (default chat: listed, not pre-added, no `minQuota`, on nobody's dock yet),
//        WRITE, READ (the two methods; default settings_write, settings_read)
//
// NOT RUN ON A CHAIN when it was written (2026-12-21): it must be run, and may need mending, before it counts.
// Beside it: packages/user/Home/ui/e2e/lib.mjs, and playwright-core. Every step prints "ok" or "FAIL"; the
// first failure ends the run.
import { HOME, T, carryOn, check, done, frameOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const APP = process.env.APP ?? "chat";
const WRITE = process.env.WRITE ?? "settings_write";
const READ = process.env.READ ?? "settings_read";
const alice = `fa${rand()}`;

const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        if (Date.now() > end) throw new Error(`waited for ${what}`);
        await new Promise((r) => setTimeout(r, 200));
    }
};
const words = async (locator) => ((await locator.first().innerText()) ?? "").replace(/\s+/g, " ").trim();
/** Home shows `app` at `path`: its frame in the dock, once the person is the one signed in. */
const openIn = async (p, app, path = "/") => {
    await p.page.goto(`${HOME}/@${app}${path}`);
    await carryOn(p, alice, async () => new URL(p.page.url()).host === `home.${root}` && (await p.page.evaluate(() => window.__home?.account)) === alice, 90000);
    return until(`${app} in Home's frame`, async () => frameOf(p.page, app));
};
/** Files' approval page, where the dock shows one. */
const approval = (p) => p.page.frames().find((f) => /\/approve\.html/.test(f.url()) && new URL(f.url()).host === `ipfs.${root}`);
/** The app's own page calls its own plugin: what it answered, or the failure's words. */
const call = (frame, method, args) =>
    frame.evaluate(
        async ([method, args]) => {
            const lib = await import("/common/common-lib.js");
            try {
                return { ok: await lib.clientPlugin().call(method, args) };
            } catch (error) {
                return { failed: String(error?.message ?? error) };
            }
        },
        [method, args],
    );
/** The bytes an answer or an argument stands for: hex in either case, or the numbers themselves; undefined: neither. */
const bytesOf = (value) => {
    if (typeof value === "string") return /^(?:[0-9a-fA-F]{2})*$/.test(value) ? Uint8Array.from(Buffer.from(value, "hex")) : undefined;
    if (value instanceof Uint8Array) return value;
    return Array.isArray(value) && value.every((n) => Number.isInteger(n) && n >= 0 && n <= 255) ? Uint8Array.from(value) : undefined;
};
/** Whether two of those are the same bytes. */
const sameBytes = (one, other) => {
    const a = bytesOf(one);
    const b = bytesOf(other);
    return a !== undefined && b !== undefined && a.length === b.length && a.every((n, i) => n === b[i]);
};
const FIRST = "0badc0de".repeat(8);
const SECOND = "feedface".repeat(8);

const a = await person({ width: 1280, height: 900 });
let app;

await step(a, `${alice} signs up and adds ${APP} in the App Store: it states no need, so it is in her apps at once and nobody is asked`, async () => {
    await signUpAtWww(a, alice);
    const store = await openIn(a, "appstore", `/app/${APP}`);
    await store.waitForSelector('[data-testid="add-app"]', { timeout: T });
    const says = await words(store.locator('[data-testid="storage-says"]'));
    check(/may keep up to 256 KB in your files once you use it\.$/.test(says), `the store says "${says}": ${APP} states a need, or the words changed`);
    await store.click('[data-testid="add-app"]');
    await store.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    check(!approval(a), "an approval page was shown at Add");
});

await step(a, `${APP}'s first write through Files, within the default: no approval page, the write succeeds, and the file reads back`, async () => {
    app = await openIn(a, APP);
    const wrote = await call(app, WRITE, { bytes: FIRST });
    check(!("failed" in wrote), `the write failed: ${wrote.failed}`);
    check(!approval(a), "Files asked about an added app's first write within the default");
    const read = await call(app, READ, {});
    check(sameBytes(read.ok, FIRST), `the file reads back ${JSON.stringify(read).slice(0, 120)}`);
    await a.page.screenshot({ path: `${shots}/added-app-1-first-write.png` });
});

await step(a, `Files' Apps list shows ${APP} with the default, 256 KB, and offers Stop`, async () => {
    const files = await openIn(a, "ipfs", `/@${alice}`);
    await files.waitForSelector(`[data-testid="app-row-${APP}"]`, { timeout: T });
    const usage = await words(files.locator(`[data-testid="app-usage-${APP}"]`));
    check(/ of 256 KB used$/.test(usage), `the Apps list says "${usage}"`);
    await files.click(`[data-testid="app-stop-${APP}"]`);
    // (Stopped: Allow again is offered in place of Stop, and the note says who stopped it.)
    await files.waitForSelector(`[data-testid="app-allow-${APP}"]`, { timeout: T });
    check(/^Stopped by you/.test(await words(files.locator(`[data-testid="app-note-${APP}"]`))), "the Apps list does not say the person stopped it");
    await a.page.screenshot({ path: `${shots}/added-app-2-stopped.png` });
});

await step(a, `after Stop the same write ASKS: Files' approval page is shown for ${APP}, and nothing is written until it is answered`, async () => {
    app = await openIn(a, APP);
    // (The call is held while the question stands: it is not awaited here.)
    const writing = call(app, WRITE, { bytes: SECOND });
    const sheet = await until("Files' approval page in the dock", async () => approval(a));
    await sheet.waitForSelector('[data-testid="approve-asks"]', { timeout: T });
    const asks = await words(sheet.locator('[data-testid="approve-asks"]'));
    check(asks === `@${APP} wants to keep files in your files.`, `Files asks "${asks}"`);
    await a.page.screenshot({ path: `${shots}/added-app-3-asked-after-stop.png` });
    await sheet.click('[data-testid="approve-no"]');
    const wrote = await writing;
    check("failed" in wrote, "the write went through after Stop and a no");
    const read = await call(app, READ, {});
    check(sameBytes(read.ok, FIRST), `the file is not what it was before the refused write: ${JSON.stringify(read).slice(0, 120)}`);
    return wrote.failed;
});

await done();
