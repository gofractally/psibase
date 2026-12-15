// TEAMS ON A CHAIN, AS PEOPLE USE IT: a real browser (Chromium, a virtual
// passkey each) against a running chain where the app's folder was deployed
// to an account and listed in the App Store (build.sh says how).
// ENGINE=webkit walks it in WebKit (a software passkey stands in: see lib.mjs);
// PHONE=1 walks it on a 390x844 touch screen, tapping. Safari on a phone is a
// must: a walk gate is all of these, not Chromium at a desk alone.
//
//   PSIBASE_HOST=<network> PSIBASE_CA=<dir of the CA> NODE_EXTRA_CA_CERTS=<that CA's ca.pem> SHOTS=<dir> node walk.mjs <port>
//
// Run from a directory that holds node_modules/playwright-core and a copy of
// packages/user/Home/ui/e2e/lib.mjs. APP names the app's account ("teams").
import { HOME, PHONE, T, carryOn, check, done, frameOf, originOf, person, rand, root, shots, signUpAtWww, step as stepOf } from "./lib.mjs";

// GO_ON=1: a failed step does not end the walk (for seeing which steps a planted fault turns red, and that the
// others stay green).
const step = (p, label, fn) => stepOf(p, label, fn, !process.env.GO_ON);

const APP = process.env.APP ?? "teams";
const alice = `ta${rand()}`;
const bob = `tb${rand()}`;
const shot = (p, name) => p.page.screenshot({ path: `${shots}/${name}.png` });
const until = async (what, f, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        if (await f().catch(() => false)) return;
        if (Date.now() > end) throw new Error(`waited for ${what}`);
        await new Promise((r) => setTimeout(r, 200));
    }
};
const atHome = (p, who) => async () => new URL(p.page.url()).host === `home.${root}` && (await p.page.evaluate(() => window.__home?.account)) === who;

/** The app's frame in the dock, once its page has drawn. */
const teamsFrame = async (p) => {
    let frame;
    await until("the app's page in the dock", async () => {
        if (await p.page.locator("#stray").isVisible().catch(() => false)) throw new Error(`the dock does not show this app: ${await p.page.locator("#lead").innerText()}`);
        frame = frameOf(p.page, APP);
        return !!frame && (await frame.locator("#app:not([aria-busy])").count()) === 1;
    }, 90000);
    return frame;
};
/** Another app's question, put on top by the dock (Profiles: may names be read; Files: room for the app): allowed. The answer: its words. */
const allow = async (p, app) => {
    let asked;
    await until(`${app}'s question`, async () => {
        asked = p.page.frames().find((f) => new URL(f.url() || "about:blank").host === `${app}.${root}` && f.url().includes("approve"));
        // (The button has its words once the page has read the request and can take the answer.)
        return !!asked && (await asked.locator("#allow").isVisible()) && (await asked.locator("#allow").innerText()).trim() !== "";
    }, 90000);
    const words = (await asked.locator("#asks").innerText()).replace(/\s+/g, " ");
    // (The dock gives the page on top no press for a moment after it appears, so that a press on its way to the
    // app beneath does not land on Allow.)
    await p.page.waitForTimeout(1500);
    await p.page.waitForSelector("#ask:not(.hold)", { timeout: T });
    await tap(asked.locator("#allow"));
    await until(`${app}'s question to be taken away`, async () => !p.page.frames().some((f) => new URL(f.url() || "about:blank").host === `${app}.${root}` && f.url().includes("approve")), 60000);
    return words;
};
/** Opens the app in the dock. The first time, Profiles asks whether the app may read names. */
const openTeams = async (p, who, first) => {
    await p.page.goto(`${HOME}/@${APP}/`);
    await carryOn(p, who, atHome(p, who), 60000);
    const asked = first ? await allow(p, "profiles") : "";
    p.teams = await teamsFrame(p);
    const cannot = await p.teams.locator("#cannot-start").innerText().catch(() => "");
    check(cannot === "", `the page could not start: "${cannot}"`);
    return asked;
};
const addFromStore = async (p, who) => {
    await p.page.goto(`${HOME}/@appstore/app/${APP}`);
    await carryOn(p, who, atHome(p, who), 60000);
    let store;
    await until("the store's page of the app", async () => {
        store = frameOf(p.page, "appstore");
        return !!store && (await store.locator('[data-testid="app-page"]').count()) === 1;
    });
    const page = (await store.locator('[data-testid="app-page"]').innerText()).replace(/\s+/g, " ");
    await store.click('[data-testid="add-app"]');
    await store.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    return page;
};
// THE HANDS. With a pointer: click, hover over a message for its buttons, Enter sends. On a phone (PHONE=1: 390x844,
// touch): everything is tapped; a message is tapped for its buttons; the arrow sends (Return is a new line there);
// and one pane is on screen at a time, so what is in the lists is reached by going Back to them first.
const tap = (locator) => (PHONE ? locator.tap() : locator.click());
const toLists = async (frame) => {
    for (let i = 0; i < 3; i++) {
        const pane = await frame.getAttribute("#app", "data-pane");
        if (pane === "side") return;
        await frame.tap(`#app > .${pane} .back`);
    }
};
const press = async (frame, selector) => {
    if (PHONE && /^(\.side|\[data-conversation)/.test(selector)) await toLists(frame);
    await tap(frame.locator(selector));
};
const reach = async (frame, line) => {
    if (!PHONE) return line.hover();
    if ((await frame.getAttribute("#app", "data-pane")) === "thread") await frame.tap("#app > .thread .back");
    await line.locator("p").first().tap();
};
const send = (frame, where) => (PHONE ? frame.tap(`${where} .send`) : frame.press(`${where} textarea`, "Enter"));
const texts = (frame, selector) => frame.locator(selector).allInnerTexts();
const say = async (frame, where, words) => {
    await frame.fill(`${where} textarea`, words);
    await send(frame, where);
};
// (What the page said meanwhile, if anything, is in the failure: a refusal is on screen for five seconds only.)
const has = async (frame, where, words) => {
    const saidMeanwhile = new Set();
    await until(`"${words}" in ${where}`, async () => {
        const notice = await frame.locator("#notice").innerText({ timeout: 100 }).catch(() => "");
        if (notice) saidMeanwhile.add(notice);
        return (await texts(frame, `${where} .line p`)).some((t) => t.includes(words));
    }, 90000).catch((error) => {
        throw new Error(`${error.message}${saidMeanwhile.size ? `; the page said: ${[...saidMeanwhile].join(" / ")}` : ""}`);
    });
};

const a = await person({ width: 1280, height: 860 });
const b = await person({ width: 1280, height: 860 });

// A CLOCK THE WALK CAN MOVE, for what depends on days passing (how long a conversation keeps its messages). The
// app's plugin gets its time from its host, a shared worker of the supervisor: that worker's script is given one
// line in front of it, which adds a number of milliseconds the walk sets (0 until it does). Nothing of the app, the
// supervisor's code or the node is changed, and the app is given no shorter limit than a person can choose.
const clocked = async (p) => {
    await p.page.context().route(/\/assets\/worker-[^/]*\.js(\?.*)?$/, async (route) => {
        const real = await route.fetch();
        await route.fulfill({ response: real, body: `(() => { const real = Date.now.bind(Date); let shift = 0; Date.now = () => real() + shift; new BroadcastChannel("walk-clock").onmessage = (e) => { shift = Number(e.data) || 0; }; })();\n${await real.text()}` });
    });
};
const moveClock = async (p, ms) => {
    const supervisor = p.page.frames().find((f) => { try { return new URL(f.url()).host.startsWith("supervisor."); } catch { return false; } });
    if (!supervisor) throw new Error("the supervisor's frame is not on the page: the clock could not be moved");
    await supervisor.evaluate((shift) => new BroadcastChannel("walk-clock").postMessage(shift), ms);
    await p.page.waitForTimeout(500);
};
await clocked(a);
await clocked(b);

await step(a, `${alice} makes an account`, async () => signUpAtWww(a, alice));

await step(a, "finds Teams in the App Store and adds it: it was listed by its own account, and nobody else did anything", async () => {
    const page = await addFromStore(a, alice);
    check(page.includes("Teams") && page.includes(`@${APP}`), `the store's page says "${page.slice(0, 200)}"`);
    await shot(a, "01-store-page-added");
    return page.slice(0, 100);
});

await step(a, "opens it from the dock: Profiles asks once whether Teams may read names; then, with no team yet, it offers to make one", async () => {
    const asked = await openTeams(a, alice, true);
    await a.teams.waitForSelector('.card input[name="name"]', { timeout: T });
    await shot(a, "02-first-open");
    return asked;
});

await step(a, "makes the team Fractally: Files asks once for room in her files; the team opens in # general", async () => {
    await a.teams.fill('.card input[name="name"]', "Fractally");
    await press(a.teams, ".card .primary");
    const asked = await allow(a, "ipfs");
    await until("the team", async () => (await a.teams.locator(".side h1").innerText()) === "Fractally", 120000);
    check((await a.teams.locator(".main h2").innerText()) === "# general", "the team did not open in # general");
    await shot(a, "03-team-made");
    return asked;
});

await step(a, "writes in # general, makes the channel dev and writes there with a picture", async () => {
    await say(a.teams, ".main", "Welcome to the team.");
    await has(a.teams, ".main", "Welcome to the team.");
    await press(a.teams, ".side .channels .add");
    await a.teams.fill('.card input[name="name"]', "dev");
    await press(a.teams, ".card .primary");
    await until("# dev", async () => (await a.teams.locator(".main h2").innerText()) === "# dev", 90000);
    await a.teams.setInputFiles('.main input[type="file"]', { name: "dot.png", mimeType: "image/png", buffer: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==", "base64") });
    await a.teams.waitForSelector(".main .chip", { timeout: T });
    await say(a.teams, ".main", "The build is green.");
    await has(a.teams, ".main", "The build is green.");
    await until("the picture, read back from her files", async () => (await a.teams.locator(".main .line figure img").count()) === 1 && (await a.teams.locator(".main .line figure img").evaluate((img) => img.complete && img.naturalWidth > 0)), 90000);
    await shot(a, "04-dev-with-picture");
});

await step(b, `${bob} makes an account and adds Teams from the store`, async () => {
    await signUpAtWww(b, bob);
    await addFromStore(b, bob);
});

await step(a, `invites ${bob}; a name that is no account, and an account that does not exist, are refused in words`, async () => {
    const invite = async (name) => {
        await press(a.teams, '.side header button[aria-label="Invite people"]');
        await a.teams.fill('.card input[name="account"]', name);
        await press(a.teams, ".card .primary");
    };
    await invite(`zz${rand()}`);
    await a.teams.waitForSelector(".card .problem:not(:empty)", { timeout: T });
    const refused = await a.teams.locator(".card .problem").innerText();
    check(/there is no account named|has not signed in/.test(refused), `inviting nobody says "${refused}"`);
    await press(a.teams, ".card .quiet");
    await invite(bob);
    await a.teams.waitForSelector("#notice", { timeout: 120000 });
    const said = await a.teams.locator("#notice").innerText();
    check(said.startsWith(`${bob} was invited to Fractally`), `the invitation says "${said}"`);
    return `${refused} / ${said}`;
});

await step(b, `${bob} opens Teams and joins from ${alice}: the team, its channels, and what ${alice} wrote, the picture too`, async () => {
    await openTeams(b, bob, true);
    await b.teams.waitForSelector("#have-invitation", { timeout: T });
    await press(b.teams, "#have-invitation");
    await b.teams.fill('.card input[name="inviter"]', alice);
    await press(b.teams, ".card .primary");
    await allow(b, "ipfs");
    await until("the team", async () => (await b.teams.locator(".side h1").innerText()) === "Fractally", 120000);
    check((await texts(b.teams, ".side .channels .name")).join() === "general,dev", `his channels are ${await texts(b.teams, ".side .channels .name")}`);
    await has(b.teams, ".main", "Welcome to the team.");
    await press(b.teams, '[data-conversation="dev"]');
    await has(b.teams, ".main", "The build is green.");
    await until("the picture, read from her files and opened with the team's secret", async () => b.teams.locator(".main .line figure img").evaluate((img) => img.complete && img.naturalWidth > 0), 90000);
    await shot(b, "05-bob-joined");
});

// The line in the conversation whose own words are these (an answer that names the line it replied to is another line).
const written = (frame, words) => frame.locator(".main .line:not(:has(.replied))", { hasText: words });

await step(b, `${bob} answers in a thread, also to the channel, with a mention; reacts; and writes one answer only in the thread`, async () => {
    const line = written(b.teams, "The build is green.");
    await reach(b.teams, line);
    await tap(line.locator('button[aria-label="Reply in a thread"]'));
    await b.teams.waitForSelector(".thread textarea", { timeout: T });
    await b.teams.fill(".thread textarea", `Thanks @${alice} for that`);
    await b.teams.check(".thread #also");
    await send(b.teams, ".thread");
    await has(b.teams, ".thread", "for that");
    await b.teams.fill(".thread textarea", "Only for the thread.");
    await b.teams.uncheck(".thread #also");
    await send(b.teams, ".thread");
    await has(b.teams, ".thread", "Only for the thread.");
    check(!(await texts(b.teams, ".main .line p")).some((t) => t.includes("Only for the thread.")), "an answer not sent to the channel is in the channel");
    await reach(b.teams, line);
    await tap(line.locator('button[aria-label="Add a reaction"]'));
    await tap(b.teams.locator(".emoji-picker button", { hasText: "🎉" }));
    await until("his reaction", async () => (await line.locator(".reaction.mine .count").innerText()) === "1", 90000);
    await shot(b, "06-bob-thread");
});

await step(a, `${alice} loads Teams again: ${bob}'s answer with her mention marked, the thread with both answers, his reaction`, async () => {
    await openTeams(a, alice, false);
    await until("the team", async () => (await a.teams.locator(".side h1").innerText()) === "Fractally", 90000);
    await press(a.teams, '[data-conversation="dev"]');
    await has(a.teams, ".main", "for that");
    check((await a.teams.locator(".main .mention.me").count()) === 1, "her mention is not marked");
    check((await a.teams.locator(".main .line.to-me .replied").count()) === 1, "the answer does not say what it replied to");
    const line = written(a.teams, "The build is green.");
    check((await line.locator(".reaction .count").innerText()) === "1" && (await line.locator(".reaction.mine").count()) === 0, "his reaction is not shown as his");
    check((await line.locator(".thread-summary b").innerText()) === "2 replies", `the thread says ${await line.locator(".thread-summary b").innerText()}`);
    await tap(line.locator(".thread-summary"));
    await has(a.teams, ".thread", "Only for the thread.");
    check(!(await texts(a.teams, ".main .line p")).some((t) => t.includes("Only for the thread.")), "an answer not sent to the channel is in the channel");
    await shot(a, "07-alice-sees-bob");
});

await step(a, `${alice} edits her message, and writes to ${bob} directly`, async () => {
    const mine = written(a.teams, "The build is green.");
    await reach(a.teams, mine);
    await tap(mine.locator('button[aria-label="Edit"]'));
    await a.teams.fill(".card textarea", "The build is green again.");
    await press(a.teams, ".card .primary");
    await has(a.teams, ".main", "The build is green again.");
    await press(a.teams, `[data-conversation="@${bob}"]`);
    await until("the direct conversation", async () => (await a.teams.locator(".main h2").innerText()) === bob, 90000);
    await say(a.teams, ".main", "Between the two of us.");
    await has(a.teams, ".main", "Between the two of us.");
    await shot(a, "07b-alice-direct");
});

await step(b, `${bob} loads Teams again: the edit, marked as edited, and ${alice}'s direct message`, async () => {
    await openTeams(b, bob, false);
    await until("the team", async () => (await b.teams.locator(".side h1").innerText()) === "Fractally", 90000);
    await press(b.teams, '[data-conversation="dev"]');
    await has(b.teams, ".main", "The build is green again.");
    check((await written(b.teams, "The build is green again.").locator(".edited").count()) === 1, "the edit is not marked");
    await press(b.teams, `[data-conversation="@${alice}"]`);
    await has(b.teams, ".main", "Between the two of us.");
    await shot(b, "08-bob-direct");
});

// ---- Who is here now, and what they write arriving at once. The dock says that a person is here only to those
// they have in their contacts, and passes a live note only from them: so each puts the other in their contacts.
const addContact = async (p, who, other) => {
    await p.page.goto(`${HOME}/@contacts/`);
    await carryOn(p, who, atHome(p, who), 60000);
    let contacts;
    await until("Contacts in the dock", async () => !!(contacts = frameOf(p.page, "contacts")) && (await contacts.evaluate(() => document.readyState)) === "complete", 90000);
    const added = await contacts.evaluate(async (other) => {
        const lib = await import("/common/common-lib.js");
        try {
            return JSON.stringify(await lib.clientPlugin().call("add", { account: other, nickname: "", note: "" }));
        } catch (e) {
            return `problem: ${e && e.message}`;
        }
    }, other);
    check(!added.startsWith("problem"), `${who} could not put ${other} in their contacts: ${added}`);
};
const hereDot = (frame, who) => frame.locator(`[data-conversation="@${who}"] .dot.here`).count();

await step(a, `before they are contacts, ${alice} is shown nothing about whether ${bob} is here: no dot, and not "away"`, async () => {
    check((await a.teams.locator(`[data-conversation="@${bob}"]`).count()) === 1, "his row is not in her list");
    check((await a.teams.locator(`[data-conversation="@${bob}"] .dot`).count()) === 0, "a dot is drawn for somebody of whom nothing is known");
});

await step(a, `each puts the other in their contacts; with both pages open, each sees the other is here`, async () => {
    await addContact(a, alice, bob);
    await addContact(b, bob, alice);
    await openTeams(a, alice, false);
    await openTeams(b, bob, false);
    await until(`${bob}'s dot on ${alice}'s page`, async () => (await hereDot(a.teams, bob)) === 1, 90000);
    await until(`${alice}'s dot on ${bob}'s page`, async () => (await hereDot(b.teams, alice)) === 1, 90000);
    await shot(a, "09-alice-sees-bob-here");
});

await step(b, `what ${bob} writes is on ${alice}'s open page within five seconds, three times running (her page looks by itself only every twenty)`, async () => {
    // (On a phone a page just loaded shows the lists: the conversation is opened from them.)
    for (const p of [a, b]) await press(p.teams, '[data-conversation="general"]');
    await until("# general on both", async () => (await a.teams.locator(".main h2").innerText()) === "# general" && (await b.teams.locator(".main h2").innerText()) === "# general", 90000);
    const took = [];
    for (const words of ["Are you there?", "One more.", "And a third."]) {
        await say(b.teams, ".main", words);
        await has(b.teams, ".main", words);
        const from = Date.now();
        await until(`"${words}" on ${alice}'s page`, async () => (await texts(a.teams, ".main .line p")).some((t) => t.includes(words)), 5000);
        took.push(Date.now() - from);
        await b.page.waitForTimeout(7000 - Math.min(7000, Date.now() - from));
    }
    return `${took.join(" ms, ")} ms after his own page showed each`;
});

await step(a, `${alice} is half way through a line when ${bob}'s arrives: her words, her caret and her focus stay, and what she types next goes where her caret was; on a page just loaded, what she types in its first moment is what is sent`, async () => {
    const field = a.teams.locator(".main textarea");
    await tap(field);
    await field.pressSequentially("Half a sentence");
    for (let i = 0; i < 8; i++) await field.press("ArrowLeft");
    await a.teams.evaluate(() => void (document.querySelector(".main textarea").__walk = true));
    await say(b.teams, ".main", "Written while she types.");
    await until(`his line on ${alice}'s page`, async () => (await texts(a.teams, ".main .line p")).some((t) => t.includes("Written while she types.")), 30000);
    const box = await a.teams.evaluate(() => {
        const field = document.querySelector(".main textarea");
        return { words: field.value, caret: field.selectionStart, focused: document.activeElement === field, same: field.__walk === true };
    });
    check(box.words === "Half a sentence" && box.caret === 7 && box.focused && box.same, `her box after his line arrived: ${JSON.stringify(box)}`);
    await field.pressSequentially("X");
    await send(a.teams, ".main");
    await has(a.teams, ".main", "Half a Xsentence");
    // A page just loaded, and no waiting: the conversation is pressed and written in at once, while its lines are still being read.
    await say(b.teams, ".main", "And one before she loads again.");
    await openTeams(a, alice, false);
    await press(a.teams, '[data-conversation="general"]');
    await say(a.teams, ".main", "Typed in the first moment.");
    await has(a.teams, ".main", "Typed in the first moment.");
    await has(b.teams, ".main", "Typed in the first moment.");
    await has(a.teams, ".main", "And one before she loads again.");
    return `her box: ${JSON.stringify(box)}`;
});

await step(a, `what is written where ${alice} is not looking is counted on that channel's row, and the count goes when she opens it`, async () => {
    await press(a.teams, '[data-conversation="dev"]');
    await until("# dev", async () => (await a.teams.locator(".main h2").innerText()) === "# dev", 90000);
    check((await a.teams.locator('[data-conversation="general"] .badge').count()) === 0, "a channel she has read has a count");
    await say(b.teams, ".main", "While you were elsewhere.");
    await until("the count on # general", async () => (await a.teams.locator('[data-conversation="general"] .badge').innerText()) === "1", 60000);
    check(!(await texts(a.teams, ".main .line p")).some((t) => t.includes("While you were elsewhere.")), "a line of # general is shown in # dev");
    await shot(a, "09b-alice-unread");
    await press(a.teams, '[data-conversation="general"]');
    await has(a.teams, ".main", "While you were elsewhere.");
    await until("the count to go", async () => (await a.teams.locator('[data-conversation="general"] .badge').count()) === 0, 30000);
});

await step(a, `${bob} closes his page: his dot goes from ${alice}'s page`, async () => {
    await b.page.goto("about:blank");
    await until(`${bob}'s dot to go`, async () => (await hereDot(a.teams, bob)) === 0, 90000);
    check((await a.teams.locator(`[data-conversation="@${bob}"] .dot`).count()) === 0, `he is drawn as away`);
    await shot(a, "10-alice-bob-gone");
});

await step(a, `${alice} types "My New Channel!" as a channel's name: the field shows my-new-channel as she types, and that is the channel made`, async () => {
    await press(a.teams, ".side .channels .add");
    const name = a.teams.locator('.card input[name="name"]');
    await name.pressSequentially("My New Channel!");
    check((await name.inputValue()) === "my-new-channel", `the field shows "${await name.inputValue()}"`);
    // In the middle of what is there: the caret stays where she types.
    for (let i = 0; i < 7; i++) await name.press("ArrowLeft");
    await name.pressSequentially(" X");
    check((await name.inputValue()) === "my-new-xchannel", `typed in the middle, the field shows "${await name.inputValue()}"`);
    await name.press("Backspace");
    check((await name.inputValue()) === "my-new-channel", `after a backspace there, the field shows "${await name.inputValue()}"`);
    check((await a.teams.locator(".card .problem").innerText()) === "", "she was told to fix something");
    await shot(a, "11-alice-channel-typed");
    await press(a.teams, ".card .primary");
    await until("# my-new-channel", async () => (await a.teams.locator(".main h2").innerText()) === "# my-new-channel", 90000);
    check((await texts(a.teams, ".side .channels .name")).includes("my-new-channel"), `her channels are ${await texts(a.teams, ".side .channels .name")}`);
});

// ---- how long a channel keeps its messages ----
const DAYS = 24 * 60 * 60 * 1000;
const openDetails = async (p) => {
    await press(p.teams, ".main .members");
    await until("the channel's details", async () => !["", "…"].includes(await p.teams.locator(".card .history .says").innerText()), 60000);
};
const closeDetails = (p) => press(p.teams, '.card button[aria-label="Close"]');
const lookAgain = async (p, conversation) => {
    await press(p.teams, '[data-conversation="general"]');
    await until("# general", async () => (await p.teams.locator(".main h2").innerText()) === "# general", 90000);
    await press(p.teams, `[data-conversation="${conversation}"]`);
    await until(`# ${conversation}`, async () => (await p.teams.locator(".main h2").innerText()) === `# ${conversation}`, 90000);    // (The title changes at once; the lines are the ones read after it.)
    await p.page.waitForTimeout(2000);
};
const said = (p) => texts(p.teams, ".main .lines > .line p");

await step(a, `${alice} sets # my-new-channel (hers) to keep messages for 1 day: she is asked once more, the change is a line, and ${bob} reads both`, async () => {
    await say(a.teams, ".main", "Kept for a day.");
    await has(a.teams, ".main", "Kept for a day.");
    await openDetails(a);
    check((await a.teams.locator(".card .history .says").innerText()) === "Messages are kept forever.", `the details say "${await a.teams.locator(".card .history .says").innerText()}"`);
    await a.teams.selectOption('.card select[name="keep"]', "1");
    await a.teams.waitForSelector(".card .warning", { timeout: T });
    check((await a.teams.locator(".card .warning").innerText()) === "Messages older than 1 day will be removed for everyone. This cannot be undone.", `the question is "${await a.teams.locator(".card .warning").innerText()}"`);
    await shot(a, "12-alice-history-confirm");
    await press(a.teams, "#remove-older");
    await until("what holds now, said", async () => (await a.teams.locator("#notice").innerText()) === "Messages older than 1 day are removed", 90000);
    await until("the change as a line", async () => /set history to 1 day$/.test(await a.teams.locator(".main .event").innerText()), 60000);
    check((await said(a)).some((t) => t.includes("Kept for a day.")), "a message a minute old is gone");
    await openTeams(b, bob, false);
    await until("the channel in his list", async () => (await b.teams.locator('[data-conversation="my-new-channel"]').count()) === 1, 90000);
    await press(b.teams, '[data-conversation="my-new-channel"]');
    await has(b.teams, ".main", "Kept for a day.");
    await until("the change on his page", async () => /set history to 1 day$/.test(await b.teams.locator(".main .event").innerText()), 60000);
    await openDetails(b);
    check((await b.teams.locator(".card .history .says").innerText()) === "Messages older than 1 day are removed." && (await b.teams.locator('.card select[name="keep"]').count()) === 0 && /can change this\.$/.test(await b.teams.locator(".card .history small").innerText()), `his details say "${await b.teams.locator(".card .history").innerText()}"`);
    await closeDetails(b);
});

await step(a, `two days later (both clocks moved, nothing else): the message is shown to neither, whoever wrote it, and ${alice}'s details offer to free its space`, async () => {
    await moveClock(a, 2 * DAYS);
    await moveClock(b, 2 * DAYS);
    await lookAgain(b, "my-new-channel");
    check((await said(b)).length === 0, `${bob} still reads ${JSON.stringify(await said(b))}`);
    await lookAgain(a, "my-new-channel");
    check((await said(a)).length === 0, `${alice} still reads ${JSON.stringify(await said(a))}`);
    await lookAgain(a, "dev");
    // (A channel with no limit keeps everything: its lines arrive a moment after its title.)
    await has(a.teams, ".main", "The build is green again");
    await lookAgain(a, "my-new-channel");
    await openDetails(a);
    check((await a.teams.locator("#free-space").innerText().catch(() => "")) === "Free up space: 1 message past the limit", `her details say "${await a.teams.locator(".card .history").innerText()}"`);
    await shot(a, "13-alice-history-free");
});

await step(a, `${alice} presses "Free up space": her stored copy goes (one transaction, on her press); a new message is read by both; a longer limit brings nothing back`, async () => {
    const before = await a.teams.locator(".card .storage").innerText();
    await press(a.teams, "#free-space");
    await until("what was freed, said", async () => (await a.teams.locator("#notice").innerText()).startsWith("Freed about"), 90000);
    await openDetails(a);
    const after = await a.teams.locator(".card .storage").innerText();
    check((await a.teams.locator("#free-space").count()) === 0 && after !== before, `after freeing her details say "${await a.teams.locator(".card .history").innerText()}" (before: "${before}")`);
    await a.teams.selectOption('.card select[name="keep"]', "0");
    await until("forever, said", async () => (await a.teams.locator("#notice").innerText()) === "Messages are kept forever from now on", 90000);
    await say(a.teams, ".main", "After the limit.");
    await has(a.teams, ".main", "After the limit.");
    check(!(await said(a)).some((t) => t.includes("Kept for a day.")), "a longer limit brought the old message back");
    await lookAgain(b, "my-new-channel");
    await has(b.teams, ".main", "After the limit.");
    check(!(await said(b)).some((t) => t.includes("Kept for a day.")), `a longer limit brought the old message back for ${bob}`);
    await shot(b, "14-bob-after-limit");
});

// A direct conversation's limit is either side's to set, and the last change holds. (Both clocks stand two days on:
// "Between the two of us." is two days old to both.)
const lookAtDirect = async (p, other) => {
    await press(p.teams, '[data-conversation="general"]');
    await until("# general", async () => (await p.teams.locator(".main h2").innerText()) === "# general", 90000);
    await press(p.teams, `[data-conversation="@${other}"]`);
    await until("the direct conversation", async () => (await p.teams.locator(".main h2").innerText()) === other, 90000);
    await p.page.waitForTimeout(2000);
};
await step(b, `the direct conversation: ${bob}, who did not start it, sets it to 1 day; the two-day-old message goes for both, today's stays, and ${alice} reads the change as a line`, async () => {
    await lookAtDirect(a, bob);
    await has(a.teams, ".main", "Between the two of us.");
    await say(a.teams, ".main", "Between us, today.");
    await has(a.teams, ".main", "Between us, today.");
    await lookAtDirect(b, alice);
    await has(b.teams, ".main", "Between us, today.");
    check((await said(b)).some((t) => t.includes("Between the two of us.")), `before any limit ${bob} reads ${JSON.stringify(await said(b))}`);
    await openDetails(b);
    check((await b.teams.locator(".card .history .says").innerText()) === "Messages are kept forever." && (await b.teams.locator('.card select[name="keep"]').count()) === 1, `his details say "${await b.teams.locator(".card .history").innerText()}"`);
    await b.teams.selectOption('.card select[name="keep"]', "1");
    await b.teams.waitForSelector(".card .warning", { timeout: T });
    await press(b.teams, "#remove-older");
    await until("what holds now, said", async () => (await b.teams.locator("#notice").innerText()) === "Messages older than 1 day are removed", 90000);
    await until(`the old message gone from ${bob}'s page`, async () => !(await said(b)).some((t) => t.includes("Between the two of us.")), 60000);
    check((await said(b)).some((t) => t.includes("Between us, today.")), `${bob} reads ${JSON.stringify(await said(b))}`);
    await lookAtDirect(a, bob);
    await until(`the change as a line on ${alice}'s page`, async () => /set history to 1 day$/.test(await a.teams.locator(".main .event").last().innerText().catch(() => "")), 60000);
    check(!(await said(a)).some((t) => t.includes("Between the two of us.")) && (await said(a)).some((t) => t.includes("Between us, today.")), `${alice} reads ${JSON.stringify(await said(a))}`);
    await shot(a, "15-alice-direct-history");
});

await step(a, `${alice} may change it too, and the last change holds: she sets 7 days (not asked again: nothing more goes), ${bob}'s details say 7 days, and nothing comes back`, async () => {
    await openDetails(a);
    check((await a.teams.locator(".card .history .says").innerText()) === "Messages older than 1 day are removed." && (await a.teams.locator('.card select[name="keep"]').count()) === 1, `her details say "${await a.teams.locator(".card .history").innerText()}"`);
    await a.teams.selectOption('.card select[name="keep"]', "7");
    // (A longer time is not asked about once more: it is set, the details close, and the page says what holds.)
    await until("what holds now, said", async () => (await a.teams.locator("#notice").innerText()) === "Messages older than 7 days are removed", 90000);
    await openDetails(a);
    check((await a.teams.locator(".card .history .says").innerText()) === "Messages older than 7 days are removed.", `her details say "${await a.teams.locator(".card .history .says").innerText()}"`);
    await closeDetails(a);
    await lookAtDirect(b, alice);
    await openDetails(b);
    check((await b.teams.locator(".card .history .says").innerText()) === "Messages older than 7 days are removed.", `his details say "${await b.teams.locator(".card .history .says").innerText()}"`);
    await closeDetails(b);
    check(!(await said(b)).some((t) => t.includes("Between the two of us.")) && (await said(b)).some((t) => t.includes("Between us, today.")), `${bob} reads ${JSON.stringify(await said(b))}`);
    check(!(await said(a)).some((t) => t.includes("Between the two of us.")), `a longer limit brought the old message back for ${alice}`);
});

console.log(`accounts: ${alice} ${bob}`);
await done();
