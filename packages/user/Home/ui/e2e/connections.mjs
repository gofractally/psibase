// "CONNECTIONS" IN THE DOCK'S SETTINGS, END TO END on a running chain: the person's own STUN and TURN servers
// (ui/src/relays.ts), from an empty list to what an app's page is handed by `dock.peer.iceServers()`.
//
// NO OUTSIDE SERVER IS NAMED OR CONTACTED. The one server that is really asked is a STUN responder THIS WALK STARTS
// ON THIS MACHINE (a few lines of UDP below), and it is asked only by the press on "Test". It answers with an
// address out of the documentation range (203.0.113.7) so that the browser has something new to report. A second
// socket that never answers stands for a dead server. There is no TURN relay on this machine: a relay's test and
// a connection through one are NOT walked here (the words for them are unit-tested, relays.test.ts).
//
//   CHAT_LIB=<…/notes/e2e/chat-lib.mjs> node packages/user/Home/ui/e2e/connections.mjs [out-dir]
const libPath = process.env.CHAT_LIB;
if (!libPath) throw new Error("CHAT_LIB: the path of the scratch chain's e2e library (chat-lib.mjs)");
const { launch, newDevice, signUp, signIn, openApp, appFrame, testName, until, HOST } = await import(libPath);
const { mkdirSync } = await import("node:fs");
const dgram = await import("node:dgram");
const os = await import("node:os");
const out = process.argv[2];
if (out) mkdirSync(out, { recursive: true });

const ok = (what, more = "") => console.log(`ok   ${what}${more ? `  (${more})` : ""}`);
const must = (cond, what, more = "") => {
    if (!cond) {
        console.log(`FAIL ${what}  ${more}`);
        process.exit(1);
    }
    ok(what, more);
};

// ---- A STUN server of this machine: answers a Binding request with a fixed address. And one that says nothing.
const SEEN_AT = "203.0.113.7";
const asked = { stun: 0, silent: 0 };
const bind = (answer) =>
    new Promise((resolve) => {
        const socket = dgram.createSocket("udp4");
        socket.on("message", (message, from) => {
            if (!answer) return void asked.silent++;
            if (message.length < 20 || message.readUInt16BE(0) !== 0x0001) return;
            asked.stun++;
            const reply = Buffer.alloc(32);
            reply.writeUInt16BE(0x0101, 0);
            reply.writeUInt16BE(12, 2);
            message.copy(reply, 4, 4, 20);
            reply.writeUInt16BE(0x0020, 20);
            reply.writeUInt16BE(8, 22);
            reply.writeUInt8(0x01, 25);
            reply.writeUInt16BE(from.port ^ 0x2112, 26);
            reply.writeUInt32BE((SEEN_AT.split(".").reduce((n, part) => n * 256 + Number(part), 0) ^ 0x2112a442) >>> 0, 28);
            socket.send(reply, from.port, from.address);
        });
        socket.bind(0, "0.0.0.0", () => resolve(socket));
    });
const stunSocket = await bind(true);
const silentSocket = await bind(false);
/** This machine's own address on its network (a browser gathers from it, not from the loopback); the loopback where it has none. */
const here = Object.values(os.networkInterfaces()).flat().find((of) => of && of.family === "IPv4" && !of.internal)?.address ?? "127.0.0.1";
const STUN = `stun:${here}:${stunSocket.address().port}`;
const SILENT = `stun:${here}:${silentSocket.address().port}`;
const TURN = "turn:relay.example.com:3478";

const settingsOf = (device) => device.page.evaluate(() => window.__home.settings);
const openConnections = async (device) => {
    if (!(await device.page.$("#panel-me.open"))) await device.page.click("#me");
    await device.page.waitForSelector("#panel-me.open");
    if (!(await device.page.$("#me-connections"))) await device.page.evaluate(() => document.querySelector('#panel-me [data-do="me-settings"]').click());
    await device.page.waitForSelector("#me-connections");
    const line = await device.page.textContent("#me-connections small");
    await device.page.evaluate(() => document.querySelector("#me-connections").click());
    await device.page.waitForSelector("#relay-form");
    return line;
};
const add = async (device, url, username = "", credential = "") => {
    await device.page.fill("#relay-url", url);
    await device.page.fill("#relay-user", username);
    await device.page.fill("#relay-pass", credential);
    await device.page.press("#relay-pass", "Enter");
    await device.page.waitForTimeout(150);
    return device.page.textContent("#relay-error");
};
const rows = (device) => device.page.$$eval(".relay-row", (all) => all.map((row) => ({ url: row.dataset.url, on: row.querySelector('[role="switch"]').getAttribute("aria-checked") === "true", says: row.querySelector("small").textContent })));
const press = (device, what, url) => device.page.evaluate(([what, url]) => [...document.querySelectorAll(`#panel-me [data-do="${what}"]`)].find((b) => !url || b.dataset.url === url).click(), [what, url]);
const iceOfApp = (device, app) => appFrame(device, app).evaluate(async () => (await import("/common/common-lib.js")).dock.peer.iceServers());

/**
 * A TURN RELAY OF THIS MACHINE, where the walk is given one: RELAY='{"url":"turn:127.0.0.1:<port>","username":"…",
 * "credential":"…"}' (a coturn on the loopback, started for the walk; forum-build/chat/relay). Then "Test" of a
 * relay is walked too: the right password, and a wrong one. Without it that part is left out and said so.
 */
const RELAY = process.env.RELAY ? JSON.parse(process.env.RELAY) : null;
// (A relay on the loopback is reached only by a browser told to gather there.)
const browser = await launch({ args: RELAY ? ["--allow-loopback-in-peer-connection"] : [] });
try {
    const a = await newDevice(browser, { width: 1280, height: 800, label: "A" });
    // EVERY REQUEST THE BROWSER MAKES, of any page or frame: none may leave this machine.
    const hosts = new Set();
    a.context.on("request", (request) => hosts.add(new URL(request.url()).hostname));
    const A = testName("conn");
    await signUp(a, A);
    await openApp(a, "chat");
    ok(`an account in its dock, Chat open: ${A}`);

    // ---- The default: empty, off, and an app is handed nothing.
    must((await settingsOf(a)).values.relays === undefined, "the account's settings name no servers until it adds one");
    const first = await iceOfApp(a, "chat");
    must(JSON.stringify(first) === '{"stun":[],"turn":[],"relayOnly":false,"hostFailure":null}', "an app is handed empty lists, not relay only", JSON.stringify(first));
    const line = await openConnections(a);
    must(line === "No servers of your own", "Settings says so", line);
    must((await rows(a)).length === 0 && (await a.page.textContent("#relay-none")).startsWith("None. Nothing is preset"), "Connections: no server is preset or suggested");
    must((await a.page.getAttribute("#relay-url", "placeholder")) === "turn:relay.example.com:3478", "the format is shown with example.com");
    must((await a.page.textContent("#relay-means")).includes("A STUN server learns the address your device is seen at. A TURN relay sees the addresses of the people you call and how much is sent, never what is said"), "what a server learns is said in plain words");
    must((await a.page.getAttribute("#relay-pass", "type")) === "text" && (await a.page.getAttribute("#relay-pass", "autocomplete")) === "off", "the password's field is no password field: no password manager is invited");
    must((await a.page.$("#relay-first")) === null, "no order to choose while there is nothing to order");
    if (out) await a.page.screenshot({ path: `${out}/connections-empty.png` });

    // ---- What is not a server's address is not taken, and says why.
    for (const [typed, user, pass, why] of [
        ["https://relay.example.com", "", "", "The address must start with stun:, turn: or turns:."],
        ["turn:relay.example.com:70000", "u", "p", "The port is a number from 1 to 65535."],
        [TURN, "", "", "A relay (turn:) needs the username and the password its operator gave you."],
        ["stun:stun.example.com", "u", "p", "A stun: server takes no username or password: leave them empty."],
    ]) {
        const said = await add(a, typed, user, pass);
        must(said === why && (await rows(a)).length === 0, `refused: ${typed}`, said);
    }
    must((await a.page.inputValue("#relay-url")) === "stun:stun.example.com", "what was typed stays for the correction");
    must(asked.stun === 0 && asked.silent === 0, "nothing has been sent to any server so far");

    // ---- Added: on, kept in the account's sealed file, handed to an app. Still nothing sent to it.
    must((await add(a, STUN)) === "" && (await rows(a)).length === 1, `added: ${STUN}`);
    must((await add(a, STUN.toUpperCase().replace("STUN", "stun"))) === "That server is in your list already.", "the same server is not taken twice");
    must((await add(a, TURN, "walker", "s3cret-of-the-walk")) === "", `added: ${TURN} with a username and a password`);
    must((await add(a, SILENT)) === "", `added: ${SILENT} (a server that never answers)`);
    const listed = await rows(a);
    must(listed.length === 3 && listed.every((row) => row.on) && listed[1].says.startsWith("Relay, as walker."), "three rows, each switched on", JSON.stringify(listed.map((row) => row.says)));
    must(!(await a.page.content()).includes("s3cret-of-the-walk") || (await a.page.inputValue("#relay-pass")) === "", "the password is not shown in the list");
    await until("the settings are written to the account's file", async () => {
        const now = await settingsOf(a);
        return now.synced && !now.unwritten;
    });
    const file = await a.page.evaluate(() => window.__home.settingsFile());
    const hex = (text) => Buffer.from(text).toString("hex");
    must(typeof file === "string" && file.length > 0 && !file.includes(hex("relay.example.com")) && !file.includes(hex("s3cret-of-the-walk")) && !file.includes(hex("walker")), "the file in the account's files is sealed: neither the server nor the password can be read in it", `${file.length / 2} bytes`);
    // THE DEVICE'S COPY of the settings (for the first picture) holds none of it: the servers are in the sealed file and in the page's memory only.
    const kept = await a.page.evaluate(() => Object.keys(localStorage).map((key) => `${key}=${localStorage.getItem(key)}`).join("\n") + "\n" + Object.keys(sessionStorage).map((key) => `${key}=${sessionStorage.getItem(key)}`).join("\n"));
    must(kept.includes("home.settings.v1.") && !["relay.example.com", "walker", "s3cret-of-the-walk", here, "relays"].some((word) => kept.includes(word)), "the device's storage holds no server's name, no username and no password", `${kept.length} characters looked through`);
    const handed = await iceOfApp(a, "chat");
    must(JSON.stringify(handed.stun) === JSON.stringify([STUN, SILENT]) && handed.turn.length === 1 && handed.turn[0].urls === TURN && handed.turn[0].username === "walker" && handed.turn[0].credential === "s3cret-of-the-walk" && handed.turn[0].expires === 0 && handed.turn[0].refreshAt === 0 && handed.turn[0].from === "own" && handed.relayOnly === false && handed.hostFailure === null, "an app's page is handed the person's servers, the relay marked as their own", JSON.stringify({ ...handed, turn: handed.turn.map((turn) => ({ ...turn, credential: "…" })) }));
    must(asked.stun === 0 && asked.silent === 0, "adding sent nothing to any server");
    must((await a.page.$("#relay-first")) !== null && (await a.page.getAttribute('[data-do="relay-first-host"]', "aria-checked")) === "true", "the order is offered now: the host's relay first until the person says otherwise");

    // ---- "Test": the one press that contacts a server, and only that server.
    await press(a, "relay-test", STUN);
    await until("the test of the server that answers", async () => (await rows(a))[0].says.includes("It answered"), 15000);
    must((await rows(a))[0].says === `STUN. It answered: it sees you at ${SEEN_AT}.`, "Test of a server that answers says the address it sees", (await rows(a))[0].says);
    must(asked.stun > 0 && asked.silent === 0, "the test asked that server and no other", JSON.stringify(asked));
    await press(a, "relay-test", SILENT);
    must((await rows(a))[2].says === "STUN. Testing…", "a test under way says so");
    await until("the test of the silent server", async () => !(await rows(a))[2].says.includes("Testing"), 20000);
    const silent = (await rows(a))[2].says;
    must(silent.startsWith("STUN. No answer") || silent.startsWith("STUN. Nothing new was learned"), "Test of a server that never answers does not say it answered", silent);
    must(asked.silent > 0, "it was asked", JSON.stringify(asked));
    if (out) await a.page.screenshot({ path: `${out}/connections-tested.png` });

    // ---- "Test" of a relay, against the relay of this machine: the right password, and a wrong one.
    if (RELAY) {
        const wrong = RELAY.url.replace("turn:", "turn:").replace(/$/, "?transport=tcp");
        must((await add(a, RELAY.url, RELAY.username, RELAY.credential)) === "", `added: ${RELAY.url} (the relay of this machine)`);
        must((await add(a, wrong, RELAY.username, "not-the-password")) === "", `added: ${wrong} with a wrong password`);
        await press(a, "relay-test", RELAY.url);
        await until("the test of the relay", async () => !(await rows(a))[3].says.includes("Testing") && !(await rows(a))[3].says.endsWith(". On"), 20000);
        must((await rows(a))[3].says === `Relay, as ${RELAY.username}. It answered and will relay for you.`, "Test of a relay that answers says it will relay", (await rows(a))[3].says);
        await press(a, "relay-test", wrong);
        await until("the test of the relay with a wrong password", async () => !(await rows(a))[4].says.includes("Testing") && !(await rows(a))[4].says.endsWith(". On"), 20000);
        must((await rows(a))[4].says === `Relay, as ${RELAY.username}. It answered, and refused the username or password.`, "Test with a wrong password says it was refused", (await rows(a))[4].says);
        if (out) await a.page.screenshot({ path: `${out}/connections-relay-tested.png` });
        await press(a, "relay-remove", RELAY.url);
        await press(a, "relay-remove", wrong);
        must((await rows(a)).length === 3, "the two are removed again");
    } else console.log("     (no relay given: Test of a relay is not walked)");

    // ---- A switch off: kept, and handed to nobody. Own first. Relay only.
    await press(a, "relay-on", SILENT);
    must((await rows(a))[2].on === false, "a server switched off stays in the list");
    await press(a, "relay-first-own");
    // WHAT IS BEING TYPED STAYS when the panel is drawn anew under it (here: by the press on the switch; the same
    // happens when the settings file is read or written while the person types).
    await a.page.fill("#relay-url", "turn:half-typed.example.com");
    await a.page.fill("#relay-user", "half");
    await press(a, "relay-only");
    must((await a.page.inputValue("#relay-url")) === "turn:half-typed.example.com" && (await a.page.inputValue("#relay-user")) === "half", "what was typed in the form is still there after the panel was drawn again", `${await a.page.inputValue("#relay-url")} / ${await a.page.inputValue("#relay-user")}`);
    await a.page.fill("#relay-url", "");
    await a.page.fill("#relay-user", "");
    must((await a.page.getAttribute("#relay-only", "aria-checked")) === "true" && (await a.page.textContent("#relay-only small")).startsWith("Your address is never shown to the other side"), "relay only: on, and what it means is said");
    const after = await iceOfApp(a, "chat");
    must(JSON.stringify(after.stun) === JSON.stringify([STUN]) && after.turn.length === 1 && after.relayOnly === true, "an app is handed only what is switched on, and relay only", JSON.stringify({ stun: after.stun, relayOnly: after.relayOnly }));
    must((await settingsOf(a)).values.relays.first === "own", "the person's own servers first: kept");
    await a.page.evaluate(() => document.querySelector('#panel-me [data-do="me-settings"]').click());
    await a.page.waitForSelector("#me-connections");
    must((await a.page.textContent("#me-connections small")) === "2 servers of your own. Relay only", "Settings sums it up", await a.page.textContent("#me-connections small"));
    await until("the settings are written again", async () => {
        const now = await settingsOf(a);
        return now.synced && !now.unwritten;
    });

    // ---- The page loaded again: the servers come back from the sealed file, not from the device.
    await a.page.reload();
    await until("the servers are read from the file again", async () => (await settingsOf(a)).values?.relays?.servers?.length === 3, 60000);
    const again = await a.page.evaluate(() => Object.keys(localStorage).map((key) => localStorage.getItem(key)).join("\n"));
    must(!["relay.example.com", "walker", "s3cret-of-the-walk"].some((word) => again.includes(word)), "after a reload the servers are there again, from the file, and still not in the device's storage");
    await openApp(a, "chat");

    // ---- Another device of the account: the same list, from the sealed file.
    const b = await newDevice(browser, { width: 393, height: 852, label: "A2" });
    b.context.on("request", (request) => hosts.add(new URL(request.url()).hostname));
    await signIn(b, A);
    await until("the second device has read the account's settings", async () => (await settingsOf(b)).values?.relays?.servers?.length === 3, 60000);
    const there = (await settingsOf(b)).values.relays;
    must(there.relayOnly === true && there.first === "own" && there.servers[1].credential === "s3cret-of-the-walk" && there.servers[2].on === false, "a second device of the account has the same servers and choices");
    await openConnections(b);
    must((await rows(b)).length === 3, "and shows them, 393 wide");
    const box = await b.page.evaluate(() => ({ wide: document.documentElement.scrollWidth, view: innerWidth, input: document.querySelector("#relay-url").getBoundingClientRect().height, add: document.querySelector(".relay-add").getBoundingClientRect().height }));
    must(box.wide <= box.view && box.input >= 44 && box.add >= 44, "a phone's width: nothing wider than the screen, fields and the button 44 high", JSON.stringify(box));
    // (A page that is not in front draws no frames, and the sheet's slide stands still: this one is brought in front.)
    await b.page.bringToFront();
    await b.page.waitForTimeout(500);
    const sheet = await b.page.evaluate(() => {
        const panel = document.querySelector("#panel-me");
        const box = panel.getBoundingClientRect();
        return { top: Math.round(box.top), height: Math.round(box.height), scrolls: panel.scrollHeight > panel.clientHeight, screen: innerHeight, is: panel.className, body: document.body.dataset.panel ?? null, inert: panel.inert };
    });
    must(sheet.top >= 0 && sheet.top + sheet.height <= sheet.screen, "the sheet is on the screen from its top to its bottom, and scrolls inside itself", JSON.stringify(sheet));
    if (out) {
        await b.page.waitForTimeout(400);
        await b.page.screenshot({ path: `${out}/connections-phone.png` });
        await b.page.evaluate(() => document.querySelector("#panel-me").scrollTo(0, 100000));
        await b.page.screenshot({ path: `${out}/connections-phone-end.png` });
    }

    // ---- Removed: gone from the list and from what an app is handed.
    await openConnections(a);
    await press(a, "relay-remove", TURN);
    await press(a, "relay-only");
    const last = await iceOfApp(a, "chat");
    must(last.turn.length === 0 && last.relayOnly === false && (await rows(a)).length === 2, "a removed relay is handed to nobody");

    // ---- Nothing left this machine.
    // (A `data:` or `blob:` address has no host and goes nowhere.)
    const outside = [...hosts].filter((host) => host !== "" && host !== HOST && !host.endsWith(`.${HOST}`) && host !== "localhost" && host !== "127.0.0.1");
    must(outside.length === 0, "no request of any page or frame went to another host than this chain's", outside.length ? outside.join(" ") : `${hosts.size} hosts, all of this chain`);
    console.log(`\nall held. STUN requests answered on this machine: ${asked.stun}; packets to the silent one: ${asked.silent}`);
} finally {
    await browser.close();
    stunSocket.close();
    silentSocket.close();
}
