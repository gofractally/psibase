// The Invite app's page: a view of the invite service's client plugin.
// See index.html. Every read and every command is a call of the plugin.
// What is made here is the invite's key and its link (link.ts) and the
// link's QR code (qr.ts).
import { type ClientPluginState, account, clientPlugin, dock, needsUser, onlyInHome, ownsTab } from "@psibase/common-lib";

import { type Served, cardOf } from "./card";
import { type Made, linkOf, make } from "./link";
import { qrElement } from "./qr";
import { type Invite, cleanWhom, contactAddress, gives, rowOf } from "./rows";

type Quote = { available: boolean; label: string; precision: number; cost: string; cost_units: string; deposit: string; deposit_units: string };
type Done = { text: string; block: number };
type Methods = {
    quote: { args: Record<string, never>; result: Quote };
    invites: { args: Record<string, never>; result: Invite[] };
    create: { args: { id: number; fingerprint: string; sealed: string; secret: string; fuel: string; gift: string; back: string; whom: string }; result: Done };
    /** Who an invite is for, in the inviter's words: kept by the plugin on this device, sent nowhere. "": the label is removed. */
    label: { args: { id: number; whom: string }; result: null };
    /** The account an invite made, suggested to the Contacts app: the person adds it in Contacts' own page. */
    add_contact: { args: { id: number; back: string }; result: boolean };
    /** How the invite's link looks where it is pasted: what the link's own page says of itself. */
    link_card: { args: { id: number }; result: Served };
    cancel: { args: { id: number }; result: Done };
    reclaim: { args: { id: number }; result: Done };
};

// THE INVITE PAGE IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one hand-over every app
// makes): at the top of its tab this page hands the tab to Home with Invite open at the same place, and does nothing
// else. No plugin is made, nothing is drawn, nobody is asked. (The ACCEPT page, `/i/<id>`, is another document with
// a script of its own, accept.ts: it is for a person who has no account yet, and stays at this app's address.)
const start = () => {
    const plugin = clientPlugin<Methods, Record<string, never>>();

    const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
    const el = <K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, className?: string) => {
        const made = document.createElement(tag);
        if (text !== undefined) made.textContent = text;
        if (className) made.className = className;
        return made;
    };
    const why = (e: unknown) => ((e as Error)?.message ?? String(e)).replace(/^[a-z-]+: /, "");
    const day = (seconds: number) => new Date(seconds * 1000).toLocaleDateString(undefined, { day: "numeric", month: "long" });

    // (In the dock the dock's bar is the only bar: the style hides what is marked `data-dock-hide`.)
    if (!ownsTab()) document.documentElement.dataset.dock = "";
    ($("home-link") as HTMLAnchorElement).href = account.links.home();

    // --------------------------------------------------------------- amounts

    /** A decimal a person typed, in the token's smallest unit; undefined if it is not an amount of this token. */
    const units = (text: string, precision: number): bigint | undefined => {
        const match = /^(\d*)(?:\.(\d*))?$/.exec(text.trim());
        if (!match || (!match[1] && !match[2])) return undefined;
        const part = match[2] ?? "";
        if (part.length > precision) return undefined;
        return BigInt((match[1] || "0") + part.padEnd(precision, "0"));
    };
    const decimal = (value: bigint, precision: number): string => {
        const digits = value.toString().padStart(precision + 1, "0");
        const whole = digits.slice(0, digits.length - precision);
        const part = digits.slice(digits.length - precision).replace(/0+$/, "");
        return part ? `${whole}.${part}` : whole;
    };

    // ----------------------------------------------------------------- state

    let state: ClientPluginState = plugin.state();
    let quote: Quote | undefined;
    let invites: Invite[] = [];
    let busy = false;
    /** The invite shown on the "ready" screen. */
    let shown: { id: number; secret: string; expires?: number; gives?: string; whom?: string } | undefined;
    /** The invite whose label is being typed, if any. */
    let labelling: number | undefined;

    /** What a press was about, kept while the person decides in the wallet's own page (on this app's own host only). */
    type Draft = { user: string; made: Made; fuel: string; gift: string; here: boolean; whom: string };
    const DRAFT = "invite-draft";
    const keepDraft = (draft: Draft) => sessionStorage.setItem(DRAFT, JSON.stringify(draft));
    const takeDraft = (): Draft | undefined => {
        const text = sessionStorage.getItem(DRAFT);
        sessionStorage.removeItem(DRAFT);
        try {
            return text ? (JSON.parse(text) as Draft) : undefined;
        } catch {
            return undefined;
        }
    };

    const fuel = $<HTMLInputElement>("fuel");
    const gift = $<HTMLInputElement>("gift");
    const whom = $<HTMLInputElement>("whom");

    /** "Add to contacts" was pressed and the person went to decide in Contacts' own page (on this app's own host only): asked again on the way back. */
    const ASKED = "invite-contact";

    const show = (id: "signed-out" | "new" | "ready") => {
        for (const each of ["signed-out", "new", "ready"]) $(each).hidden = each !== id;
        // (The address says which of the two it is, so that the dock's "Create a new account" (this app at "/") leads
        // from a finished invite back to the first page. Loaded at either address, the page starts at the first.)
        const at = id === "ready" ? "/?made" : "/";
        if (`${location.pathname}${location.search}` !== at) history.replaceState(null, "", `${at}${location.hash}`);
    };

    const problem = (text: string) => {
        $("problem").textContent = text;
        $("problem").hidden = !text;
    };

    /** The sums of screen 1, from what is typed and the quote. Returns whether an invite can be made of them. */
    const drawSums = (): boolean => {
        const ready = !!quote?.available;
        for (const label of document.querySelectorAll(".label")) label.textContent = quote?.label ?? "";
        $("me").textContent = state.user ? `@${state.user}` : "you";
        let ok = ready && !busy;
        let says = "";
        if (quote && !quote.available) says = "This network has no token for fuel yet, so there is nothing an invite could give.";
        if (quote?.available) {
            const [f, g] = [units(fuel.value, quote.precision), units(gift.value, quote.precision)];
            const cost = BigInt(quote.cost_units);
            const deposit = BigInt(quote.deposit_units);
            $("cost").textContent = `${quote.cost} ${quote.label}`;
            if (f === undefined || g === undefined) {
                ok = false;
                says = `An amount is digits, with at most ${quote.precision} decimal places.`;
                $("favor").textContent = "";
                $("total").textContent = "";
                $("from").textContent = "";
            } else {
                if (f === 0n && g === 0n) {
                    ok = false;
                    says = "An invite gives fuel, a gift, or both.";
                }
                const total = f + g + cost;
                // The favor is what they are given: the fuel and the gift. Shown as what leaves you, as the fee is.
                $("favor").textContent = `−${decimal(f + g, quote.precision)} ${quote.label}`;
                $("total").textContent = `${decimal(total, quote.precision)} ${quote.label}`;
                const fromDeposit = deposit < total ? deposit : total;
                $("from").textContent =
                    fromDeposit === 0n
                        ? "From your wallet, in one approval"
                        : fromDeposit === total
                          ? "From your invite deposit"
                          : `${decimal(fromDeposit, quote.precision)} ${quote.label} from your invite deposit, ${decimal(total - fromDeposit, quote.precision)} ${quote.label} from your wallet`;
            }
            const note = $("deposit-note");
            note.hidden = deposit === 0n;
            note.textContent = `Your invite deposit holds ${quote.deposit} ${quote.label}: what invites you cancelled or took back returned. The next invite uses it first, and your wallet lists it under what is held for you.`;
        }
        problem(says);
        $<HTMLButtonElement>("create-invite").disabled = !ok;
        $<HTMLButtonElement>("create-here").disabled = !ok;
        return ok;
    };

    /**
     * "Add to contacts": the plugin suggests the account to the Contacts app, and THE PERSON ADDS IT THERE, in Contacts'
     * own page, where the label is offered as the nickname and can be changed. In the dock that page comes up over this
     * one and this call is answered afterwards; on this app's own host Contacts' refusal names where they decide, and on
     * the way back the page asks again.
     */
    const addContact = async (id: number, says: HTMLElement) => {
        try {
            await plugin.call("add_contact", { id, back: "/" });
            sessionStorage.removeItem(ASKED);
            await read();
        } catch (e) {
            const need = needsUser(e);
            if (!need) {
                sessionStorage.removeItem(ASKED);
                throw e;
            }
            sessionStorage.setItem(ASKED, JSON.stringify({ user: state.user, id }));
            const go = el("button", "Continue", "small");
            go.addEventListener("click", () => plugin.proceed(need));
            says.replaceChildren(el("span", need.sentence), go);
            says.hidden = false;
        }
    };

    /** The label's own two lines under a row: a field, Save, and (where there is one) Remove. */
    const labelEditor = (invite: Invite) => {
        const box = el("div", undefined, "labelling");
        const line = el("div", undefined, "line");
        const field = el("input");
        field.type = "text";
        field.value = invite.whom;
        field.maxLength = 40;
        field.autocomplete = "off";
        field.placeholder = "Mom, Sam from work…";
        field.setAttribute("aria-label", "Who is this invite for?");
        const note = el("small", "Kept on this device. Never sent with the invite.");
        const keep = async (text: string) => {
            const clean = cleanWhom(text);
            if (clean === undefined) {
                note.textContent = "A label is one line, at most 40 characters.";
                note.className = "bad";
                return;
            }
            try {
                await plugin.call("label", { id: invite.id, whom: clean });
                labelling = undefined;
                await read();
            } catch (e) {
                note.textContent = why(e);
                note.className = "bad";
            }
        };
        const save = el("button", "Save", "small");
        save.addEventListener("click", () => void keep(field.value));
        field.addEventListener("keydown", (event) => {
            if (event.key === "Enter") void keep(field.value);
            if (event.key === "Escape") {
                labelling = undefined;
                drawList();
            }
        });
        line.append(field, save);
        if (invite.whom) {
            const remove = el("button", "Remove", "small");
            remove.addEventListener("click", () => void keep(""));
            line.append(remove);
        }
        box.append(line, note);
        // (Only when the person just asked for it: a list drawn again for another reason does not take the keyboard.)
        queueMicrotask(() => document.hasFocus() && field.focus());
        return box;
    };

    const drawList = () => {
        const list = $("list");
        list.replaceChildren();
        if (!invites.length) return void list.append(el("div", "No invites yet.", "empty"));
        for (const invite of invites) {
            const says = rowOf(invite, day);
            const row = el("div", undefined, "invite");
            row.dataset.invite = invite.address;
            row.dataset.state = invite.state;
            const what = el("div", undefined, "what");
            const line = el("div");
            line.append(el("span", says.badge, `badge ${says.badge}`), el("span", says.title, "title"));
            what.append(line, el("small", says.about));
            row.append(what);
            const acts = el("div", undefined, "acts");
            const need = el("div", undefined, "need");
            need.hidden = true;
            const act = (label: string, run: () => Promise<unknown>, name: string) => {
                const button = el("button", label, "small");
                button.dataset.act = name;
                button.addEventListener("click", () => {
                    button.disabled = true;
                    run()
                        .catch((e) => banner(why(e), !/^declined: /.test((e as Error)?.message ?? "")))
                        .finally(() => (button.disabled = false));
                });
                acts.append(button);
            };
            if (says.contact === "add") act("Add to contacts", () => addContact(invite.id, need), "add-contact");
            if (says.contact === "known") {
                // A PLAIN LINK to that contact: in the dock the library hands it to the dock, which shows Contacts in its frame.
                const link = el("a", "In contacts ›", "button small");
                link.href = contactAddress(invite.account, location);
                link.dataset.act = "in-contacts";
                acts.append(link);
            }
            if (says.labels)
                act(
                    says.labels,
                    async () => {
                        labelling = labelling === invite.id ? undefined : invite.id;
                        drawList();
                    },
                    "label",
                );
            if (says.link) act("Link", async () => ready({ id: invite.id, secret: invite.secret, expires: invite.expires, gives: gives(invite), whom: invite.whom }), "link");
            if (says.cancel) act("Cancel", () => cancel(invite.id), "cancel");
            if (says.takeBack) act("Take back", async () => said(await plugin.call("reclaim", { id: invite.id })), "take-back");
            if (acts.childElementCount) row.append(acts);
            row.append(need);
            if (labelling === invite.id && says.labels) row.append(labelEditor(invite));
            list.append(row);
        }
    };

    const banner = (text: string, bad = false) => {
        const node = $("banner");
        node.textContent = text;
        node.className = bad ? "status bad" : "status ok";
        node.hidden = !text;
    };

    const read = async () => {
        if (!state.user) return;
        const [q, list] = await Promise.all([plugin.call("quote", {}), plugin.call("invites", {})]);
        quote = q;
        invites = list;
        drawSums();
        drawList();
    };
    const said = async (done: Done) => {
        banner(done.text);
        await read();
    };

    const draw = () => {
        $("who").textContent = state.status === "starting" ? "Connecting" : state.user ? `@${state.user}` : "";
        if (state.status === "starting") return;
        if (!state.user) return show("signed-out");
        if ($("ready").hidden) show("new");
        drawSums();
    };

    // --------------------------------------------------------------- screen 2

    const linkNow = () => (shown ? linkOf(location.origin, shown.id, shown.secret) : "");

    /**
     * How the link looks where it is pasted, under the screen's presses: the words and the picture the link's own page
     * gives (card.ts). Not there until the answer is; a picture that does not load leaves the words.
     */
    const drawCard = async (id: number, link: string) => {
        $("preview").hidden = true;
        const picture = $<HTMLImageElement>("card-picture");
        picture.hidden = true;
        picture.removeAttribute("src");
        const card = cardOf(await plugin.call("link_card", { id }), link);
        // (Another invite is shown by now, or none.)
        if (shown?.id !== id || $("ready").hidden) return;
        $("card-title").textContent = card.title;
        $("card-description").textContent = card.description;
        $("card-host").textContent = card.host;
        if (card.picture) {
            picture.style.aspectRatio = card.shape;
            picture.onerror = () => (picture.hidden = true);
            picture.hidden = false;
            picture.src = card.picture;
        }
        $("preview").hidden = false;
    };

    const ready = (invite: NonNullable<typeof shown>) => {
        shown = invite;
        const link = linkNow();
        banner("");
        $("ready-says").hidden = true;
        // Shown without the scheme, as a person reads an address; copied and shared whole.
        $("link").textContent = link.replace(/^https?:\/\//, "");
        const code = qrElement(link);
        $("qr").replaceChildren(...(code ? [code] : []));
        $("qr").hidden = !code;
        ($("open-here") as HTMLAnchorElement).href = link;
        // (Who it is for is the inviter's own note, on this screen of theirs only: it is not in the link or the QR code.)
        $("until").textContent = `${invite.whom ? `For ${invite.whom}. ` : ""}${invite.gives ? `${invite.gives}. ` : ""}${invite.expires ? `Good until ${day(invite.expires)}. ` : "Good for 7 days. "}Cancelling returns its fuel and gift to your invite deposit.`;
        $<HTMLButtonElement>("cancel").disabled = false;
        show("ready");
        void drawCard(invite.id, link).catch(() => undefined);
    };

    const readySays = (text: string) => {
        $("ready-says").textContent = text;
        $("ready-says").hidden = !text;
    };

    const copy = async () => {
        try {
            await navigator.clipboard.writeText(linkNow());
            readySays("Link copied.");
        } catch {
            // (No clipboard here: the link is selected, for the person to copy.)
            getSelection()?.selectAllChildren($("link"));
            readySays("Select the link and copy it.");
        }
    };
    $("copy").addEventListener("click", () => void copy());
    $("share").addEventListener("click", () => {
        const link = linkNow();
        if (typeof navigator.share !== "function") return void copy();
        navigator.share({ title: "An invitation", url: link }).catch((e) => {
            // (Closing the sheet is not a failure; anything else falls back to copying.)
            if ((e as Error)?.name !== "AbortError") void copy();
        });
    });

    const cancel = async (id: number) => {
        const done = await plugin.call("cancel", { id });
        shown = undefined;
        show("new");
        await said(done);
    };
    $("cancel").addEventListener("click", () => {
        if (!shown) return;
        $<HTMLButtonElement>("cancel").disabled = true;
        cancel(shown.id).catch((e) => {
            $<HTMLButtonElement>("cancel").disabled = false;
            readySays(why(e));
        });
    });
    $("back").addEventListener("click", () => {
        shown = undefined;
        show("new");
        void read().catch((e) => banner(why(e), true));
    });

    // ---------------------------------------------------------------- making

    /**
     * One press makes one invite: its key is made here, and the plugin is
     * asked once. Where the deposit is short the plugin asks the wallet for
     * the rest in the same transaction: in the dock the person decides in the
     * wallet's frame and this call is answered afterwards; on this app's own
     * host the wallet's refusal names where they decide, the draft is kept,
     * and on the way back the page asks again, the same.
     */
    const create = async (draft: Draft) => {
        if (busy) return;
        busy = true;
        $("need").hidden = true;
        $("make").hidden = false;
        banner("");
        drawSums();
        try {
            await plugin.call("create", { id: draft.made.id, fingerprint: draft.made.fingerprint, sealed: draft.made.sealed, secret: draft.made.secret, fuel: draft.fuel, gift: draft.gift, back: "/", whom: draft.whom });
            whom.value = "";
            const invite = { id: draft.made.id, secret: draft.made.secret, whom: draft.whom, gives: quote ? [`${draft.fuel} ${quote.label} fuel`, `${draft.gift} ${quote.label} gift`].join(" · ") : "" };
            ready(invite);
            void read().catch(() => undefined);
            if (draft.here) {
                // STRAIGHT TO THE ACCEPT PAGE, in this browser: the page of this app that is outside the dock. A
                // frame may not move its tab: in the dock the dock is asked to (`dock.leave`). Should the tab still
                // be here after a moment (a dock that does not know the word), the screen's own link is offered.
                if (ownsTab()) window.location.assign(linkNow());
                else {
                    dock.leave(linkNow());
                    setTimeout(() => readySays("Press \u201cUse it on this device\u201d to make the account here."), 4000);
                }
            }
        } catch (e) {
            const need = needsUser(e);
            if (need) {
                keepDraft(draft);
                $("need-says").textContent = need.sentence;
                $("need").hidden = false;
                $("make").hidden = true;
                $("need-go").onclick = () => plugin.proceed(need);
            } else problem(why(e));
        } finally {
            busy = false;
            const kept = $("problem").textContent ?? "";
            const ok = drawSums();
            if (kept && ok) problem(kept);
        }
    };

    const press = (here: boolean) => async () => {
        if (!state.user || !drawSums()) return;
        const label = cleanWhom(whom.value);
        if (label === undefined) return problem("A label is one line, at most 40 characters.");
        await create({ user: state.user, made: await make(), fuel: fuel.value.trim(), gift: gift.value.trim(), here, whom: label });
    };
    $("create-invite").addEventListener("click", () => void press(false)());
    $("create-here").addEventListener("click", () => void press(true)());
    for (const input of [fuel, gift]) input.addEventListener("input", () => drawSums());
    $("sign-in").addEventListener("click", () => void account.signIn());

    // ---------------------------------------------------------------- start

    let readFor = "";
    plugin.onState((now) => {
        state = now;
        draw();
        if (now.status === "starting" || !now.user || readFor === now.user) return;
        readFor = now.user;
        void read()
            .then(() => {
                // Back from the wallet's page: the same press, asked again.
                const draft = takeDraft();
                if (draft && draft.user === now.user) {
                    fuel.value = draft.fuel;
                    gift.value = draft.gift;
                    whom.value = draft.whom ?? "";
                    void create({ ...draft, whom: draft.whom ?? "" });
                }
                // Back from Contacts' page: the same press, asked again (the answer waits there, once).
                try {
                    const asked = JSON.parse(sessionStorage.getItem(ASKED) ?? "null") as { user?: string; id?: number } | null;
                    sessionStorage.removeItem(ASKED);
                    if (asked?.user === now.user && typeof asked.id === "number") {
                        const id = asked.id;
                        void plugin.call("add_contact", { id, back: "/" }).then(read, (e) => needsUser(e) || banner(why(e), !/^declined: /.test((e as Error)?.message ?? "")));
                    }
                } catch {
                    // Nothing was asked.
                }
            })
            .catch((e) => banner(why(e), true));
    });
};

if (!onlyInHome()) start();
