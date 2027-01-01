// The vault's own page on the way into an app (gofractally/psibase#2334,
// "keys in each app's partition": sections 2, 2a and 2c).
//
//   /grant.html?account=<name>&app=<app>&return=<the sign-in page>
//              [&enter=<the entering frame's request>] [&pk=<handle>] [&owner=<seq>&active=<seq>]
//              [&signer=<the request of the vault's frame under the sign-in pages>]
//
// Supervisor's sign-in page sends the visitor here as its last step, in a
// browser where the vault's frame under the sign-in page does not see the
// vault's own storage. Three things happen here, in this order:
//
// 1. THE VAULT'S OWN COPY. The account's vault and its signing key are in
//    the vault's own storage (this page's) or they are put there now, from
//    what the account's passkey unlocked a moment ago on the vault's
//    passkey page (`pk`, kept in this same storage: passkey/held.ts). If
//    that is gone, the passkey is asked for (on the passkey page, which
//    comes back here). So the passkey is asked for when an account is first
//    signed in to the vault on a browser, and not after. THE PAGE ASKS
//    BEFORE IT SENDS ANYONE TO THEIR PASSKEY, unless the visitor chose this
//    account for this app on the sign-in page a moment ago: see `beforePasskey`.
//    A VAULT THAT IS NOT KEPT HERE IS MADE, and the signing key kept, ONLY
//    WITH A PASSKEY THAT MAKES THE KEY THE CHAIN NAMES FOR THE ACCOUNT, as
//    this page reads it through this host. Where the node refuses that read
//    the page says so before the visitor is sent to a passkey; where the
//    record is not read, or names no key or another key, nothing is made.
//
// 2. THE GRANT, when `enter` carries a request of the vault's frame in the
//    entering page of the app (enter/frame.ts) that does not say storage is
//    shared: the account's signing key, the app's own secret and settings
//    key, the app's entries of the vault's state, and a partition secret,
//    sealed to that frame's one-time key (enter/transport.ts). The sealed
//    grant goes back to the sign-in page in the address fragment; the
//    sealed one-time key is left with the node for the frame (transit.ts).
//    This is the vault giving to itself: it takes no passkey.
//
// 3. THE SIGN-IN PAGES' OWN COPY, when `signer` carries a request of the
//    vault's frame under the sign-in pages (gofractally/psibase#3252). That
//    frame signs the account's sign-in to an app, and keeps no key for an
//    account that was made on the vault's own page: a sign-up never passes
//    it. IN THE VISIT IN WHICH THE APP'S GRANT IS MADE, AND ONLY THEN, the
//    account's active key is sealed to that request too (passkey/ops.ts
//    `sealKeyForSignIn`) and goes back in the fragment beside the grant
//    (`vk`); its one-time key is left with the node in a slot of its own.
//    So the sign-in is made after this page's question was answered, and a
//    visit that ends with no grant (declined, a round nobody pressed for
//    that would have had to ask, stopped) seals nothing for anyone.
//    A LIMIT: that frame keeps ONE waiting request, and the node keeps ONE
//    sealed one-time key for it, whichever tab the round is in. Two tabs
//    of one browser on their way into apps at the same moment replace each
//    other's: what comes back to the earlier one then opens nothing, and
//    that tab asks for the account's passkey, as every such visit did
//    before this step. Nobody is given anything by it. A request and a
//    one-time key per round need the node to keep more than one value in
//    transit under a name, which it does not.
//
// WHETHER IT ASKS. A grant is made without a question only when
// - the app is of a group this browser's vault trusts (enter/groups.ts:
//   today no app is in a group), or
// - the visitor pressed this account for this app on the sign-in page a
//   moment ago, which vault code noted (enter/chosen.ts). The note is taken
//   (so it is used once) BEFORE anything is granted.
// Then the page shows for a moment which app can now use which account on
// this device, and goes on. In every other case (no note, a note for
// another app or account, one taken before, one too old: a page that sent
// the browser here by itself) it STOPS AND ASKS, with a control that is not
// active for the first second after the page is shown or comes back into
// view, against a press that was meant for something else.
//
// AFTER THE ANSWER, THE LOOK AGAIN. What step 1 found is as old as the
// question let it get: the account may have been signed out of this browser
// in another tab while the page waited, and of that only the account's
// raised epoch reaches this storage. So once nothing is left to wait for,
// and before anything is made or sealed, the epochs are read again. Where
// the key no longer stands it goes, and the visitor goes on by the passkey,
// as where step 1 finds no key. What makes the grant reads the key out only
// while it stands and makes the grant at the epoch the key was kept at
// (make-grant.ts, keystore.ts `signingKeyForGrant`): a sign-out that lands
// later than this look still leaves a grant that is behind as it is made.
//
// The app is named from `app`, which is Supervisor's word (the trust the
// vault places in it for every signature), never from text an app
// supplied. And a grant is bound to its app twice: the name is inside it,
// and the seal is over it; the frame that opens it refuses one that is not
// for the page it is under.
//
// THE SAME GRANT AGAIN is the one case with no question and nothing shown
// to wait on (gofractally/psibase#3208, again.ts): this page's own copy
// was whole, its record says this app was given this account at the epoch
// that still stands, and the sign-in page said for this visit that its own
// record has the app entered as the account. It is what the frame under the
// app's pages would still hold, had the browser kept a frame's storage.
import { accountNamePattern, appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { bytesToHex } from "@noble/hashes/utils";

import { keyId, readEnded, readRecord } from "../cli-login/chain-record";
import { accountKeyPublicId, forgetAccountKey, forgetStaleKeys, keepsAccountKey } from "../keystore";
import { didNotWorkTitle, enterNotOpened, enterNotRead, notOpenedTitle, notThisPasskeysKeyWords, unlockWords } from "../opened-with-words";
import { ownPageStarts } from "../own-page";
import { take as takeHeld } from "../passkey/held";
import { noteIntent } from "../passkey/intent";
import { type WayOn, toVaultPage, wayOn } from "../passkey/way-on";
import { passkeyVisit } from "./passkey-visit";
import { whoseIs } from "../passkey/whose";
import { adopt, sealKeyForSignIn, unlockBegins } from "../passkey/ops";
import { chainId, idOf, rootHost } from "../session";
import * as store from "../store";
import { givenAgain, markOf } from "./again";
import { noteAnswered, takeAnswered } from "./answered";
import { chosenFor } from "./chosen";
import { epochs } from "./epoch";
import { enteredByGroup } from "./groups";
import { grantFor } from "./make-grant";
import { decodeRequest } from "./transport";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const query = new URLSearchParams(location.search);
const NAME = accountNamePattern;
const account = query.get("account") ?? "";
const app = query.get("app") ?? "";
const root = rootHost();
const rootName = root.replace(/:\d+$/, "");

/** Where to go back to: Supervisor's sign-in page, and nowhere else. */
const back = ((): URL | undefined => {
    try {
        const url = new URL(query.get("return") ?? "");
        return url.protocol === location.protocol && url.host === `supervisor.${root}` && url.pathname === "/sign-in.html" ? url : undefined;
    } catch {
        return undefined;
    }
})();

const screen = (title: string, lede: string, busy = false) => {
    $("title").textContent = title;
    $("lede").textContent = lede;
    const wait = $("wait");
    if (busy && !wait.textContent) wait.textContent = app === "home" ? "Opening Home…" : `Opening ${app}…`;
    wait.hidden = !busy;
    $("notice").hidden = true;
    $("act").hidden = true;
    $("cancel").hidden = true;
};

/**
 * Back to the sign-in page: `vg=1` says this page was here; the sealed grant, if one was made, is in the fragment,
 * and beside it (`vk`) the account's key sealed for the vault's frame under the sign-in pages, where one was asked
 * for and made. Never the second without the first.
 */
const leave = (extra: Record<string, string> = {}, sealed?: string, carried?: string) => {
    if (!back) return;
    back.searchParams.set("vg", "1");
    for (const [name, value] of Object.entries(extra)) back.searchParams.set(name, value);
    back.hash = sealed ? `vg=${sealed}${carried ? `&vk=${carried}` : ""}` : "";
    location.replace(back.href);
};

/** How long the approve control is not active after the page is shown or comes back into view. */
const SETTLE_MS = 1000;
/** How long the page says who may now use what, when it does not ask. */
const SHOWN_MS = 1500;

/** One control that decides, and a way out. Resolves true when it was pressed while active. */
const ask = (label: string, decline: string): Promise<boolean> =>
    new Promise((resolve) => {
        const act = $<HTMLButtonElement>("act");
        const cancel = $<HTMLButtonElement>("cancel");
        act.textContent = label;
        cancel.textContent = decline;
        let timer: number | undefined;
        const settle = () => {
            act.disabled = true;
            window.clearTimeout(timer);
            timer = window.setTimeout(() => {
                if (document.visibilityState === "visible" && document.hasFocus()) act.disabled = false;
            }, SETTLE_MS);
        };
        const done = (answer: boolean) => {
            window.clearTimeout(timer);
            window.removeEventListener("focus", settle);
            window.removeEventListener("blur", settle);
            document.removeEventListener("visibilitychange", settle);
            window.removeEventListener("pageshow", settle);
            resolve(answer);
        };
        window.addEventListener("focus", settle);
        window.addEventListener("blur", settle);
        window.addEventListener("pageshow", settle);
        document.addEventListener("visibilitychange", settle);
        act.onclick = () => {
            if (!act.disabled) done(true);
        };
        cancel.onclick = () => done(false);
        act.hidden = false;
        cancel.hidden = false;
        settle();
    });

/** To the vault's passkey page, which uses the passkey and comes back here with what it unlocked. */
const toPasskey = async () => {
    const here = new URL(location.href);
    here.searchParams.delete("pk");
    here.searchParams.set("tried", "1");
    const record = await store.load(await idOf(account));
    // The passkey this vault was made with is asked for by name the first
    // time. If that did not lead anywhere (the account's passkey was
    // replaced since: it was recovered with a new one), any passkey of
    // this site is offered the next time.
    // (AND THE ACCOUNT'S SECRET KEY, with no passkey named, where the sign-in page said the account signs in with
    // that (`other=1` in this page's address) or, where it said nothing, where this vault's own record says the key
    // opened it last. passkey-visit.ts.)
    const to = new URLSearchParams(passkeyVisit(here.href, { record, tried: query.get("tried") === "1", other: query.get("other") }));
    // (This page's word that it is sending the visitor, for this very address: the passkey page uses a passkey on
    // no address alone. passkey/intent.ts.)
    await noteIntent(Object.fromEntries(to)).catch((e) => console.warn("The passkey page was not told what is asked:", e));
    location.replace(`/passkey.html?${to}`);
    await new Promise(() => undefined);
};

/** Says why nothing can be done, with one way on. Never returns. */
const stop = async (title: string, detail: string, retry?: { label: string; run: () => unknown } | WayOn): Promise<never> => {
    screen(title, detail);
    const act = $<HTMLButtonElement>("act");
    if (retry) {
        act.textContent = retry.label;
        act.disabled = false;
        act.onclick = () => void ("run" in retry ? retry.run() : location.replace(retry.href));
        act.hidden = false;
    }
    if (back) {
        const cancel = $<HTMLButtonElement>("cancel");
        cancel.textContent = "Back";
        cancel.onclick = () => leave({ vg_error: "stopped" });
        cancel.hidden = false;
    }
    return new Promise<never>(() => undefined);
};

/**
 * Whether the account's signing key kept here stands AT THIS MOMENT, by the account's epoch as it reads now. One that
 * does not is forgotten and its vault locked, as every page of the vault does as it starts (keystore.ts `forgetStaleKeys`).
 */
const stillStands = async (): Promise<boolean> => !(await forgetStaleKeys(epochs())).includes(account) && (await keepsAccountKey(account, epochs()));

const safeKeyId = (key: string): string | undefined => {
    try {
        return keyId(key);
    } catch {
        return undefined;
    }
};

const seqOf = (name: string): bigint | undefined => {
    const text = query.get(name) ?? "";
    return /^\d{1,20}$/.test(text) ? BigInt(text) : undefined;
};

/**
 * Step 1: the account's vault, unlocked, and its signing key, in this
 * page's storage. Returns V (the caller wipes it), and whether it was all
 * HERE ALREADY: the vault, its kept unlock and a signing key that still
 * stands, so that nothing of a passkey was needed in this visit.
 */
const ownCopy = async (beforePasskey: () => Promise<void>): Promise<{ v: Uint8Array | undefined; whole: boolean }> => {
    const id = await idOf(account);
    let record = await store.load(id);
    let v = record ? await store.recall(id) : undefined;
    // A signing key kept before the account was signed out of this browser
    // (its epoch has moved since, or cannot be read, or the key was kept
    // with none) is not handed on: it goes, the vault is locked, and the
    // passkey is what brings both back. The rule is the one every page of
    // the vault applies as it starts (keystore.ts `forgetStaleKeys`), made
    // again here, at the moment the keys would be handed on: the account
    // may have been signed out in another tab since this page was opened.
    if ((await forgetStaleKeys(epochs())).includes(account)) {
        record = await store.load(id);
        v?.fill(0);
        v = undefined;
    }
    // THE KEY THE CHAIN NAMES. Where this browser is known to the node
    // (anyone who is signed in to something here), the account's record is
    // read through this host, as the terminal hand-off reads it: a signing
    // key kept here that is not the account's present one (it was replaced
    // on another device) is not handed on. It goes, and the passkey makes
    // the present one. Where the record cannot be read, what is kept is
    // taken as it is, and the numbers the sign-in page passed are used.
    // (`failed`: the read failed, and which way: the node refused it, not knowing this browser, or it could not be
    // asked. Where the page cannot go on without the record it says which, and offers its retry only for the second.)
    const { chain, failed } = await readEnded(readRecord(account));
    const keptId = await accountKeyPublicId(account);
    if (chain && keptId !== undefined && keptId !== safeKeyId(chain.active.key)) await forgetAccountKey(account);
    // A VAULT THAT CARRIES THE MARK OF A NEW ACCOUNT'S MAKING IS NOBODY'S YET (store.ts `VaultRecord.provisional`):
    // its secret is taken in hand here only together with the mark going, and the mark goes only by the chain's
    // word. WHERE THE CHAIN'S RECORD COULD NOT BE READ THE PAGE SAYS SO AT ONCE and asks for no passkey: none can
    // take the mark off while the chain is not read (passkey/ops.ts `adopt` is then told that nobody found the
    // passkey to be the account's, and such an opening opens no marked vault: session.ts `openWith`).
    // (WHERE THE NODE REFUSED THE READ the page says that, and offers no retry: opened-with-words.ts `enterNotRead`.)
    if (record?.provisional && failed) {
        v?.fill(0);
        const said = enterNotRead(account, failed, rootName);
        return stop(said.title, said.detail, said.again ? { label: "Try again", run: () => location.reload() } : undefined);
    }
    // AN ACCOUNT SIGNED IN FROM A KEY FILE IS ENTERED WITHOUT A PASSKEY BEING JUDGED: nothing of a passkey is judged,
    // adopted or kept for it on this page, whatever the address carries beside the word. (So this stands before the
    // stop for a refused read of its record, and before what a passkey unlocked is read from where it is held.)
    // An account that is signed in from a KEY FILE has no passkey and
    // no vault (Supervisor's sign-in page says so: `keyfile`). There is
    // nothing of it to place: its key was handed to the vault's frame
    // where the file was read, and is kept there. (Where that frame
    // shares this page's storage, the mark this page has just left is
    // all that was wanted. Where it does not, the key is under the
    // sign-in page only and an app's pages have none: such an account
    // cannot sign under an app there. That is not built.)
    if (!record && query.get("keyfile") === "1") return { v: undefined, whole: false };
    // WHERE NO VAULT OF THE ACCOUNT IS KEPT HERE, ONE IS MADE ONLY WITH A PASSKEY THAT MAKES THE KEY THE CHAIN NAMES
    // (passkey/ops.ts `adopt`; session.ts `openWith`). So where the node refused the read, not knowing this browser,
    // no passkey can make anything here, and nothing on this page mends that: THE PAGE SAYS SO AT ONCE, before the
    // visitor is asked for a passkey and also where what one unlocked is at hand, with no retry (`enterNotRead`). Its
    // way back is the way on. (A read that could not be made is no refusal: the visit goes on as before, and the read
    // may be answered by the time it is back from the passkey. An account that signs in from a key file never comes
    // here: it left just above.)
    if (!record && failed === "refused") {
        const said = enterNotRead(account, failed, rootName);
        return stop(said.title, said.detail);
    }
    if (record && v && (await keepsAccountKey(account, epochs()))) {
        if (!record.provisional) return { v, whole: true };
        // A vault made with a new account's passkey, whose keys went to the
        // app the account was made for in that same visit (passkey/page.ts):
        // this page was not come by then. The chain names the key kept
        // beside it, so the account exists and the vault is its own.
        // (Said of the record as it was read above, and held to its count: where that moved since, nothing is
        // marked here and nothing of the vault is taken in hand, and the page goes on by the passkey.)
        // WHERE THE CHAIN DOES NOT NAME THAT KEY (it was read and has no such account), the vault stays marked and
        // the page goes on as where no key of the account stands here.
        if (chain && keptId !== undefined && keptId === safeKeyId(chain.active.key)) {
            const own = await store.confirm(id, store.locksOf(record)).then(
                () => true,
                (e: unknown) => {
                    if (!(e instanceof store.LockedMeanwhile)) throw e;
                    return false;
                },
            );
            if (own) return { v, whole: true };
        }
    }
    v?.fill(0);
    // Not here, or not whole: from what the account's passkey unlocked.
    const handle = query.get("pk");
    // WHAT THE OPENING BELOW HOLDS ITSELF TO, READ BEFORE WHAT THE PASSKEY UNLOCKED IS READ FROM WHERE IT IS HELD
    // (passkey/ops.ts `unlockBegins`), and after this page's own tidying above, which locks and forgets by itself: a
    // sign-out in another tab that lands once the hold was read moves what is read here, and the opening gives up.
    const begun = await unlockBegins(account);
    let kept = handle ? await takeHeld(handle) : undefined;
    // A vault its holder locked is opened by the passkey used SINCE: what
    // a passkey unlocked before the lock (it is kept for some minutes)
    // does not undo it.
    if (kept && record?.lockedAt !== undefined && !(kept.heldSince > record.lockedAt)) {
        kept.wipe();
        kept = undefined;
    }
    if (!kept) {
        if (query.get("tried") === "1")
            return stop("Your passkey is needed", `This browser's vault has no key for ${account} yet. Its passkey puts it there.`, {
                label: "Use your passkey",
                run: toPasskey,
            });
        // ASKED FIRST, THEN THE PASSKEY (`beforePasskey`): nobody is sent to their passkey by this page's address alone.
        await beforePasskey();
        await toPasskey();
        throw new Error("unreachable");
    }
    try {
        // WHOSE THE PASSKEY IS (passkey/whose.ts), before anything of it is kept here. Where the chain's record was
        // read, the key decides: the passkey is the account's if it makes the signing key the chain names, whatever
        // name it was made for. WHERE IT WAS NOT READ, NOTHING IS KNOWN OF WHOSE THE PASSKEY IS, AND NOTHING IS SAID
        // OF IT: what the passkey says of itself decides nothing on this page. (A vault kept here: its own passkey
        // opens it, and one that opens none of its wrappers is given nothing. None kept here: none is made. `adopt`
        // is told below what was found, and the screen then goes by what the chain said: `notTaken`.)
        const whose = chain ? whoseIs(kept, account, chain) : undefined;
        if (whose && !whose.its) {
            // (The chain names a signing key that this passkey does not make. Only that is said: the page cannot
            // tell another account's passkey from an account whose keys no passkey makes. opened-with-words.ts.)
            await forgetAccountKey(account);
            const said = notThisPasskeysKeyWords(account);
            return await stop(said.title, said.detail, { label: "Use another passkey", run: toPasskey });
        }
        // Which of the account's keys: the sign-in page says the numbers
        // the chain has (it read them a moment ago); else the chain is
        // asked through this host, where this browser is known to the node.
        let ownerSeq = chain?.owner.seq ?? seqOf("owner");
        let activeSeq = chain?.active.seq ?? seqOf("active");
        const tryAgain = { label: "Try again", run: () => location.reload() };
        /**
         * THE SCREEN WHERE NOTHING OF THE PASSKEY IS TAKEN HERE (opened-with-words.ts `enterNotOpened`), by what the
         * chain said of the account (its record unread; the read refused; read, with its keys; read, and no key
         * record for the name) and by this page's look at the vault NOW: whether one is kept here, and whether it is
         * open. The vault's backup file is the way on where that says so (`file`: to the vault's own page, where the
         * file is given, with this page's way back); else this page's retry where that says so (`again`); else
         * nothing but the way back. Never returns.
         */
        const notTaken = async (): Promise<never> => {
            const still = await store.recall(id);
            still?.fill(0);
            const now = await store.load(id);
            const said = enterNotOpened(account, chain ? "keys" : (failed ?? "none"), still !== undefined, store.hasCheck(now), rootName, now !== undefined);
            const withFile = () => toVaultPage(unlockWords(false).openWithFile, account, back, location.origin);
            return stop(said.title, said.detail, said.file ? withFile() : said.again ? tryAgain : undefined);
        };
        if (ownerSeq === undefined || activeSeq === undefined) {
            if (!chain) {
                // (READ, AND NO KEY RECORD FOR THE NAME: the network was asked, and answered. The page does not say
                // that it could not be asked; it says what it says of that answer wherever it meets it.)
                if (!failed) return await notTaken();
                // (NOT READ: which way, and the retry only where the network could not be asked. `enterNotRead`.)
                const said = enterNotRead(account, failed, rootName);
                return await stop(said.title, said.detail, said.again ? tryAgain : undefined);
            }
            ownerSeq = chain.owner.seq;
            activeSeq = chain.active.seq;
        }
        // (FOUND TO BE THE ACCOUNT'S BY THE KEY: the test above passed it against the record read from the chain. Only
        // then does an open vault give a passkey that opens none of its wrappers one, AND ONLY THEN IS A VAULT MADE
        // WHERE NONE IS KEPT HERE. Where the chain was not read, or names no key, nobody found it: passkey/ops.ts
        // `adopt`.)
        const adopted = await adopt(kept, account, ownerSeq, activeSeq, begun, whose?.its === true && whose.by === "key");
        // (What is said: opened-with-words.ts `enterNotOpened`, by this page's look AFTER the answer. An open vault
        // that took nothing, or no vault kept and none made: the account could not be checked where the chain is
        // unread (where the node refused the read: that this browser is not signed in, and no retry), and where it
        // is read with its keys the screen is the one this page gives a failure it does not know; no file either
        // way. A locked vault that the passkey does not open: its backup file is offered where the record has what a
        // file is checked against. And where the chain was read and has no key record for the name: that no key
        // controls the name, at each.)
        if (adopted.vault === "wrong-passkey") return await notTaken();
    } finally {
        kept.wipe();
    }
    const opened = await store.recall(id);
    if (!opened) return stop(notOpenedTitle, `${account}'s vault could not be opened in this browser.`, { label: "Use your passkey", run: toPasskey });
    return { v: opened, whole: false };
};

const start = async () => {
    $("brand-host").textContent = location.hostname;
    document.title = `Vault · ${rootName}`;
    // (The mark, and no key of an account that left since it was kept: own-page.ts.)
    await ownPageStarts();
    if (!back || !NAME.test(account) || !appNamePattern.test(app) || app === "vault" || app === "supervisor")
        // (Never words alone: back where the address says the visitor came from, if this page accepts that, and
        // otherwise on to the network's own address. passkey/way-on.ts.)
        return stop("Nothing to do here", "This page is reached on the way into an app, from signing in.", back ? undefined : wayOn(undefined, null, root, location.protocol));
    $("who").textContent = `${account} on ${rootName}`;
    screen("One moment", "Checking this browser's vault.", true);
    const appHost = `${app}.${rootName}`;
    // The note that the visitor chose this account for this app, TAKEN
    // FIRST: whatever happens next, it is used.
    const request = decodeRequest(query.get("enter"));
    const wanted = request !== undefined && !request.shared;
    // (And the request of the vault's frame under the sign-in pages, if that frame keeps no key of the account's:
    // step 3 above. Read here, used only once the app's grant is made.)
    const signer = decodeRequest(query.get("signer"));
    // (Taken whether or not there is anything to hand over: it also says the passkey may be used with no question.
    // Not asked for in a round nobody pressed for, which has no press behind it: chosen.ts `chosenFor`.)
    const noted = await chosenFor(app, account, query.get("quiet") === "1");
    // (The sign-in page's OTHER note, that its own record has this app entered as this account, is not asked for
    // here: only where it decides, and last. `givenAgain`, below.)
    // And this page's own note that the visitor answered its question, or had chosen, before it sent them to their
    // passkey: they are back from there (answered.ts).
    const answered = takeAnswered(window.sessionStorage, app, account);
    const chosen = noted || answered;
    const question = () =>
        screen(
            `Let ${appHost} use ${account}?`,
            `Pages of ${appHost} will be able to sign as ${account} on this device, until you sign out.` + (first ? ` ${appHost} has not been given this on this device before.` : ""),
        );
    let first = false;
    let approved = false;
    /**
     * THE QUESTION COMES BEFORE THE PASSKEY. This page's address is anybody's to write, and where the account's
     * vault is not open in this browser the page would send the visitor straight to their passkey: the browser's
     * dialog would be the first thing they saw, with nothing said of which app it is for. So, unless the visitor
     * chose this account for this app on the sign-in page a moment ago (or the app is of a trusted group), the
     * page asks here, before anything is used: a visitor sent here by a link is out a question they can decline,
     * and nothing else. What they answer is noted for this tab, and not asked again when they are back.
     */
    const beforePasskey = async (): Promise<void> => {
        // (`approved`: they said yes to this page's question in this visit already. It is not put to them twice.)
        const trusted = chosen || approved || (wanted && (await enteredByGroup(bytesToHex(await chainId()), app).catch(() => false)));
        if (!trusted) {
            // (Nobody asked to be signed in to this app: nothing is asked, and nothing is used or handed over.)
            if (query.get("quiet") === "1") {
                leave({ vg_error: "quiet" });
                return new Promise<void>(() => undefined);
            }
            let yes: boolean;
            if (wanted) {
                question();
                $("lede").textContent += " Your passkey is asked for next.";
                yes = await ask(`Let ${appHost} use ${account}`, "Not now");
            } else {
                screen(`Use ${account}'s passkey?`, `This browser's vault has no key for ${account} yet. Its passkey puts it there, on the way into ${appHost}.`);
                yes = await ask("Use your passkey", "Not now");
            }
            if (!yes) {
                leave({ vg_error: "declined" });
                return new Promise<void>(() => undefined);
            }
            approved = true;
            screen("One moment", "Checking this browser's vault.", true);
        }
        noteAnswered(window.sessionStorage, app, account);
    };
    const { v, whole } = await ownCopy(beforePasskey);
    try {
        // No request, or the frame said it sees this page's storage: there
        // is nothing to hand over. (If that was not true, the frame finds
        // no key, says so, and the visitor comes round once more with a
        // request that does not say it.) Nor for an account with no vault.
        if (!v || !request || !wanted) return leave();
        const chainHex = bytesToHex(await chainId());
        const given = await store.getRecord<{ epoch?: unknown }>(`partition:${chainHex}:${account}:${app}`);
        first = !given;
        if (await givenAgain({ withoutPasskey: whole, given, epoch: epochs()[account], mark: markOf(query.get("en")) }, app, account)) {
            // THE SAME GRANT AGAIN (again.ts): nothing is asked, and there is nothing new to say. (The sign-in
            // page's note was taken for it, last: the node is asked for it only where all the rest held and this
            // visit's address carries the note's mark.)
        } else if (chosen || approved || (await enteredByGroup(chainHex, app))) {
            screen(`${appHost} can now use ${account}`, `Pages of ${appHost} can sign as ${account} on this device, until you sign out.`);
            await new Promise((r) => setTimeout(r, SHOWN_MS));
        } else {
            question();
            // Nobody asked to be signed in to this app (a public page sent a signed-in browser
            // here by itself: `quiet`): nothing is asked, and nothing is handed over.
            if (query.get("quiet") === "1") return leave({ vg_error: "quiet" });
            if (!(await ask(`Let ${appHost} use ${account}`, "Not now"))) return leave({ vg_error: "declined" });
            approved = true;
        }
        // THE LOOK OF STEP 1, AGAIN, NOW THAT NOTHING IS LEFT TO WAIT FOR. This page's question stands for as long as
        // the visitor lets it: the account may have been signed out of this browser in another tab since the page
        // looked (its epoch is raised there, which is all of a sign-out that reaches this storage). The key found
        // at the start is then one from before the sign-out, and whoever presses yes now may be somebody else. So
        // the epochs are read again HERE, after the answer and before anything is made or sealed: a key that no
        // longer stands goes and its vault is locked (keystore.ts `forgetStaleKeys`), and the page goes on as it
        // does where it finds no key, by the account's passkey, which comes after the question and never in its
        // place (`beforePasskey`: asked where nobody has answered in this visit, not twice where somebody has).
        if (!(await stillStands())) {
            v.fill(0);
            await beforePasskey();
            await toPasskey();
        }
        screen("One moment", `Preparing ${account}'s keys for ${appHost}.`, true);
        let sealed: string | undefined;
        try {
            sealed = await grantFor(v, request, account, app);
        } catch (e) {
            // The keys could not be handed over (the node did not take the
            // sealed one-time key, or there is more than fits). Nothing is
            // handed over another way: the visitor goes on, and the app's
            // pages are without keys until this is done again.
            console.warn("The keys could not be handed to the app's pages:", e);
        }
        // THE SIGN-IN PAGES' OWN COPY (step 3 above), ONLY WHERE THE APP'S GRANT WAS MADE: everything that decides
        // whether this account's keys are handed on in this visit has been decided by now, and for the app. Where the
        // key cannot be sealed or its one-time key left, the grant goes back alone and the sign-in page asks for the
        // passkey, as it did before.
        let carried: string | undefined;
        if (sealed !== undefined && signer)
            carried = await sealKeyForSignIn(signer, account).catch((e) => {
                console.warn("The account's key could not be handed to the vault's frame under the sign-in pages:", e instanceof Error ? e.message : "it could not be sealed");
                return undefined;
            });
        leave({}, sealed, carried);
    } finally {
        v?.fill(0);
    }
};

void start().catch((e) => {
    console.error(e);
    void stop(didNotWorkTitle, e instanceof Error ? e.message : String(e), { label: "Try again", run: () => location.reload() });
});
