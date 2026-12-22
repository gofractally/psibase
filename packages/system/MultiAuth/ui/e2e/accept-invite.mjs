// A PERSON ACCEPTS AN INVITATION TO A SHARED ACCOUNT, AS THE PAGE OFFERS IT: for a walk of another app whose person
// must be a member of a shared account before its own steps begin (Home's settings.mjs, roles.mjs, roles-x.mjs).
//
// WHY THE PERSON MUST: nobody is made a member of a shared account by somebody else (service/src/lib.rs, MEMBERS ARE
// INVITED AND ACCEPT). The account's maker is its only member; everybody else is invited and is no member until they
// accept, by a transaction of their own. A walk can push that for an account of its own. For its PERSON, whose key is
// their passkey's, only the person can, and they do it where a person does: Home's account menu, "＋ New account"
// (the page Home frames for it, ui/new, at its making form), the form's "‹ Your accounts" (the list of the person's
// accounts, on the same page: their invitations are on it), and the invitation's "Accept". That is what this
// presses, by the rules of a press (./press.mjs): each thing in the window, at rest, with nothing drawn over it. What
// that page says and offers is held by this package's own walk (./shared-account.mjs, steps 2 and 4); this holds what
// a walk that goes on from it stands on:
//
//   - the way to the invitation pushes nothing;
//   - ONE press of "Accept" is ONE transaction of the person's browser, which the node applied: exactly one push
//     between the menu and the page listing the account;
//   - the page then lists the account among the person's accounts, as one that is made (a row that leads to the
//     account's own page), and the invitation is gone from it;
//   - (where the walk can count them: `prompts`) the passkey is not asked.
//
// HOME'S OWN WRITE OF THE PERSON'S SETTINGS IS WAITED FOR FIRST (2026-12-20: 1 acceptance in about 45 heard two pushes
// after one press). Home writes a changed setting to the person's files by itself, one transaction of the account's, a
// moment later or at the next load (common-lib settings.ts): not the press's. The count begins once none is unwritten.
//
// It needs no chain of its own and no walk library: the walk gives its window. The window is at Home, signed in, the
// person acting as themselves. Where the page is in front already nothing of Home's is pressed on the way: at its
// list (a second invitation, accepted right after the first) nothing at all; at its making form, "‹ Your accounts".
//
//   import { acceptInvitation } from "<this folder>/accept-invite.mjs";
//   const got = await acceptInvitation(p, page, account, { prompts });
//
//   p         the person as ./press.mjs takes one: { tag, presses } (a red is said with the tag; presses are counted)
//   page      Home's window: a Playwright Page, or what stands for one (Home's e2e/lib.mjs `p.page`)
//   account   the shared account the person was invited to
//   prompts   async () => how many times the person's passkey was asked so far, as the walk's own passkey device
//             counts them; left out: not counted here
//
// It throws, in a sentence, where any of that does not hold. It returns { pressed, reds, said }:
//   pressed   each thing pressed, in order: { what, label, width, height } (its words and its size as drawn: a walk
//             with a rule of sizes applies it)
//   reds      what ./press.mjs called a RED at these presses (said there already; a walk that counts reds counts these)
//   said      one line for the walk's own
import { T, atRest, check, menuDrawnForGood, press, reds, words } from "./press.mjs";

/** The shared accounts' service: Home's account menu offers its first page (/new.html) by the row "＋ New account". */
const APP = "auth-multi";
/** Home's one row that makes an account. It opens the first page at its making form. */
const ROW = "#me-make";
/** The first page's places (./shared-account.mjs): the list of the person's accounts has no fragment, the making form is at "#new". */
const LIST = "", FORM = "#new"; // prettier-ignore
const placeOf = (frame) => new URL(frame.url()).hash;
const until = async (what, fn, ms = T) => {
    for (const end = Date.now() + ms; ; ) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        await new Promise((next) => setTimeout(next, 100));
    }
};
/** How the node answered a push: "ok" (applied), its word for a refusal, or the status that was no 200 (as ./walk-lib.mjs `outcomeOf` reads it). */
const outcome = (push) => {
    if (push.status !== 200) return `status ${push.status}`;
    try {
        return String(JSON.parse(push.text).outcome);
    } catch {
        return "an answer that is not the node's";
    }
};
/** The node's reply to a push (Transact PUSH-LEVELS.md, `PushReply`), or nothing of it where the answer is not one. */
const replyOf = (push) => {
    try {
        return JSON.parse(push.text) ?? {};
    } catch {
        return {};
    }
};
/**
 * THE TRANSACTION'S OWN ACTIONS, in order ("service::method", as the node's trace spells them): what its first trace
 * calls that the transaction's service did not send itself. None where the reply has no trace of that shape.
 */
const actionsOf = (reply) => {
    const top = reply.trace?.actionTraces?.[0];
    const called = Array.isArray(top?.innerTraces) ? top.innerTraces.map((one) => one?.inner?.ActionTrace?.action) : [];
    return called.filter((action) => action && typeof action.service === "string" && typeof action.method === "string" && action.sender !== top.action?.service).map((action) => `${action.service}::${action.method}`);
};
/**
 * A push in words, for the line somebody reads when the count is not what it should be: the node's word (and the
 * level it speaks of, where that is not a block), the block, THE TRANSACTION'S ID as the node names it (two pushes
 * with one id are one transaction sent twice; two ids are two transactions), ITS OWN ACTIONS (whose it is: the
 * press's, or something the dock sent by itself), how many bytes were sent and when the answer was heard, and a
 * refusal's own words.
 */
const toldOf = (push) => {
    const word = outcome(push);
    const reply = replyOf(push);
    const actions = actionsOf(reply).join(", ") || "its actions are not in the answer";
    const level = typeof reply.level === "string" && reply.level !== "block" ? ` at the level ${reply.level}` : "";
    const block = reply.block?.number ? ` in block ${reply.block.number}` : "";
    const id = typeof reply.id === "string" && reply.id ? `transaction ${reply.id.slice(0, 12)}…` : "no transaction id said";
    const why = word === "ok" ? "" : `: ${words(typeof reply.error === "string" && reply.error ? reply.error : push.text).slice(0, 160)}`;
    return `${word}${level}${block}, ${id} (${actions}), ${push.sent} bytes sent, answered at ${push.at} UTC${why}`;
};

export const acceptInvitation = async (p, page, account, { prompts } = {}) => {
    const at = new URL(page.url());
    check(at.protocol === "https:" && at.hostname.startsWith("home."), `an invitation is answered from Home: the window is at ${at.host}${at.pathname}`);
    const root = at.host.slice("home.".length);
    const home = () => page.evaluate(() => ({ account: window.__home?.account ?? null, active: window.__home?.active ?? null, role: window.__home?.role?.path ?? null })).catch(() => ({}));
    const first = await home();
    check(first.account, "nobody is signed in in Home: an invitation is a person's");
    check(!first.role, `${first.account} is acting as ${JSON.stringify(first.role)}: an invitation is answered as oneself`);
    /** The app's first page, where Home shows it under the dock. */
    const framed = () =>
        page.frames().find((frame) => {
            if (frame.isDetached() || frame.parentFrame() !== page.mainFrame()) return false;
            try {
                const url = new URL(frame.url());
                return url.host === `${APP}.${root}` && url.pathname === "/new.html";
            } catch {
                return false;
            }
        });
    // HOME HAS NOTHING OF ITS OWN ON THE WAY: the header says why. What is asked is what the dock says of the account's
    // settings (`window.__home.settings`): they are open on this page, and they are the account's file's (`synced`: read,
    // and nothing here unwritten), or this account has no file to write to at all (`remote` false: nothing is ever sent).
    await until(
        'Home says the person\'s settings are written to their files (it writes a changed setting by itself, one transaction of the account\'s; Settings > General reads "Kept on this device" until that is through): no press\'s transactions can be counted while that one may still come',
        async () => page.evaluate(() => window.__home.settings.values !== null && (window.__home.settings.synced === true || window.__home.settings.remote === false)),
    );
    // (Every transaction the person's browser pushes from here on, and what the node answered.)
    const context = page.context();
    const pushes = [];
    const heard = (response) => {
        let url;
        try {
            url = new URL(response.url());
        } catch {
            return;
        }
        if (response.request().method() !== "POST" || !url.pathname.endsWith("/push_transaction")) return;
        const push = { status: response.status(), text: "", sent: response.request().postDataBuffer()?.length ?? 0, at: new Date().toISOString().slice(11, 23) };
        push.read = response.text().then((text) => void (push.text = text), () => undefined); // prettier-ignore
        pushes.push(push);
    };
    const answered = async () => {
        await Promise.all(pushes.map((push) => push.read));
        const ids = pushes.map((push) => replyOf(push).id).filter((id) => typeof id === "string" && id);
        const twice = new Set(ids).size < ids.length ? "ONE TRANSACTION SENT MORE THAN ONCE (the node names one id for them): " : "";
        return twice + (pushes.map(toldOf).join(" | ") || "none");
    };
    context.on("response", heard);
    try {
        const asked = prompts ? await prompts() : undefined;
        const redsBefore = reds.length;
        const pressed = [];
        const pressAt = async (scope, selector, what) => {
            const loc = typeof selector === "string" ? scope.locator(selector).first() : selector;
            await loc.waitFor({ state: "visible", timeout: T });
            const box = await atRest(page, loc);
            const label = await press(p, page, scope, loc, what);
            pressed.push({ what, label, width: box?.width ?? 0, height: box?.height ?? 0 });
        };

        // THE WAY THERE, as a person goes: the account's button, the menu's own row (once the menu is drawn for good),
        // which opens the making form, and the form's own way back to the list. (The page in front at its list or at
        // its form already: nothing of Home's is pressed.)
        let frame = first.active === APP ? framed() : undefined;
        if (frame && placeOf(frame) !== LIST && placeOf(frame) !== FORM) frame = undefined;
        if (!frame) {
            if (!(await page.locator("#panel-me.open").count())) await pressAt(page, "#me", "Home's bar: the account's button");
            await page.waitForSelector("#panel-me.open", { timeout: T });
            await menuDrawnForGood(page, "#panel-me.open", "Home's account menu");
            await pressAt(page, `#panel-me.open ${ROW}:visible`, 'the account menu: "＋ New account"');
            // (What Home puts in front at the press is the page itself, not the App Store's page of the app: ./shared-account.mjs, step 2.)
            const front = await until(`"New account" in front, or the App Store's page of ${APP}`, async () => {
                const { active } = await home();
                return active === APP || active === "appstore" ? active : undefined;
            });
            check(front === APP, `the press on the menu's row brought up the App Store's page of ${APP}, not "New account"`);
            frame = await until('"New account" under the dock, at its making form', async () => {
                const shown = framed();
                return shown && placeOf(shown) === FORM ? shown : undefined;
            });
        }
        // THE LIST, where the invitations are: from the form by "‹ Your accounts". THE SAME PAGE, NOTHING LOADED: a
        // page loaded again there (a new frame in place of this one) is said, and is not gone on from.
        if (placeOf(frame) === FORM) {
            await pressAt(frame, "#back", 'New account: "‹ Your accounts"');
            const came = await until(`the list of the person's accounts after "‹ Your accounts"`, async () => (frame.isDetached() ? "again" : placeOf(frame) === LIST ? "list" : undefined));
            check(came === "list", '"‹ Your accounts" loaded the page again: the list is a place on the same page');
        }

        // THE INVITATION, AND ITS "Accept".
        const invite = frame.locator(`#invites [data-invite="${account}"]`);
        if (!(await invite.waitFor({ state: "visible", timeout: T }).then(() => true, () => false))) {
            const shown = await frame.locator("#invites [data-invite]").evaluateAll((rows) => rows.map((row) => `@${row.getAttribute("data-invite")}`)).catch(() => []); // prettier-ignore
            throw new Error(`the list of the person's accounts shows no invitation to @${account} (${T / 1000} s): its invitations are ${shown.join(", ") || "none"}`);
        }
        const accept = invite.locator(`button[aria-label="Accept @${account}"]`);
        const offered = words(await accept.innerText().catch(() => ""));
        check(offered === "Accept", `the invitation to @${account} offers "${offered}" where "Accept" is looked for`);
        check(pushes.length === 0, `the way to the invitation pushed ${pushes.length} transaction(s): ${await answered()}`);
        await pressAt(frame, accept, `Invitations: Accept @${account}`);
        const listed = await frame.locator(`#accounts a.account-row[data-account="${account}"][data-state="made"]`).waitFor({ state: "visible", timeout: T }).then(() => true, () => false); // prettier-ignore
        check(listed, `after "Accept" the page does not list @${account} among the person's accounts (${T / 1000} s); the browser pushed: ${await answered()}`);
        await until(`the invitation to @${account} gone from the page`, async () => (await invite.count()) === 0);
        const said = await answered();
        check(pushes.length === 1, `ONE PRESS OF "Accept" WAS ${pushes.length} PUSHES, not 1: ${said}`);
        check(outcome(pushes[0]) === "ok", `the node did not apply the push of "Accept": ${said}`);
        let passkey = "";
        if (prompts) {
            const now = await prompts();
            check(now === asked, `the passkey was asked ${now - asked} time(s) between the menu and the page listing @${account}`);
            passkey = ", no passkey prompt";
        }
        const way = pressed.slice(0, -1).map((one) => `"${one.label}"`).join(", "); // prettier-ignore
        return { pressed, reds: reds.slice(redsBefore), said: `${way ? `by ${way}: no transaction; ` : "the list of the person's accounts was in front; "}"Accept" of @${account}: 1 transaction (applied${actionsOf(replyOf(pushes[0])).length ? `: ${actionsOf(replyOf(pushes[0])).join(", ")}` : ""})${passkey}; the page lists @${account}` };
    } finally {
        context.off("response", heard);
    }
};
