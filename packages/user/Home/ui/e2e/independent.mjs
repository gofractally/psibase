// Run inside an isolated test network with an already signed-in Home and a visible
// app. The caller supplies one freshly signed, read-only getAccount transaction.
// No private key, cookie or transaction bytes are logged or saved by this walk.
import assert from "node:assert/strict";

export async function independent(page, frame, user, signed) {
    const home = new URL(page.url()).origin;
    const app = new URL(frame.url()).hostname.split(".")[0];
    const host = home.replace("://home.", "://supervisor.") + "/host.html";
    const node = home.replace("://home.", "://transact.");
    const posted = [];
    function record(request) {
        const url = new URL(request.url());
        if (request.method() === "POST" && url.pathname.endsWith("/push_transaction")) {
            posted.push({ direct: url.origin === node && url.pathname === "/push_transaction",
                supervisor: request.frame().url() === host && request.frame().parentFrame() === page.mainFrame() });
        }
    }
    const begin = bytes => frame.evaluate(({ bytes, home }) => {
        const signed = Uint8Array.from(bytes);
        const { port1, port2 } = new MessageChannel();
        window.independentResult = new Promise((resolve, reject) => {
            const timer = setTimeout(() => reject(Error("No response from Home")), 25000);
            port1.onmessage = ({data}) => {
                clearTimeout(timer);
                port1.close();
                resolve({ status: data.status, applied: data.applied === true });
            };
        });
        parent.postMessage({dock: 1, type: "submit-signed", signed}, home, [port2, signed.buffer]);
    }, {bytes: Array.from(bytes), home});
    const result = () => frame.evaluate(() => window.independentResult);
    async function decide(decision) {
        const dialog = page.locator("#proved-send");
        await dialog.waitFor({timeout: 5000});
        assert.ok((await dialog.textContent()).includes("@"+app));
        assert.match(await dialog.locator("h2").innerText(), /outside key/);
        const more = dialog.locator("details");
        assert.equal(await more.locator("p").first().isVisible(), false);
        await more.locator("summary").click();
        assert.match(await more.innerText(), /Supervisor.*Vault.*client plugins/);
        await more.locator("summary").click();
        assert.match(await dialog.locator("li").innerText(), /@accounts · getAccount/i);
        await dialog.locator('[data-proof="'+decision+'"]').click();
        return result();
    }
    page.context().on("request", record);
    try {
        await begin([0]);
        assert.equal((await result()).status, 0);
        assert.equal(posted.length, 0);
        await begin(signed);
        assert.deepEqual(await decide("once"), {status: 200, applied: true});
        assert.equal(posted.length, 1);
        const supervisor = page.frames().find(f => f.url() === host && f.parentFrame() === page.mainFrame());
        // Check the stored attribution and outcome, without returning any transaction payload.
        await supervisor.waitForFunction(async ({user, app}) =>
            (await globalThis.signedLog.rows(user)).some(row => row.app === app && row.account === user &&
                row.shell === "home" && row.path === "prepared" && row.proofs === 1 &&
                row.actions[0]?.method?.toLowerCase() === "getaccount" && row.answer?.outcome === "ok"), {user, app}, {timeout: 5000});
        // A repeated id can return its original receipt. Trust governs forwarding only.
        await begin(signed);
        assert.ok((await decide("allow")).status > 0);
        assert.equal(posted.length, 2);
        await begin(signed);
        assert.ok((await result()).status > 0);
        assert.deepEqual(posted, Array(3).fill({direct: true, supervisor: true}));
        await page.locator("#me").click();
        await page.locator('#panel-me [data-do="me-settings"]').click();
        await page.locator('[data-settings-go="apps"]').click();
        const revoke = page.locator('[data-do="proof-forget"][data-app="'+app+'"]');
        await revoke.click();
        await revoke.waitFor({state:"detached"});
        await page.goBack();
        if (await page.locator("#settings").isVisible()) await page.goBack();
        await frame.frameElement().then(el => el.waitForElementState("visible", {timeout: 5000}));
        await begin(signed);
        assert.equal((await decide("deny")).status, 0);
        await begin(signed);
        assert.equal((await result()).status, 0);
        assert.equal(posted.length, 3);
    } finally {
        page.context().off("request", record);
    }
}
