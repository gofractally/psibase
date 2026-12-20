// Nifty: the signed-in account's NFTs. See index.html.
//
// It draws what its hooks hand it (hooks.ts) and tells them what the person did. EVERYTHING SHOWN IS A WATCHED
// ANSWER: after a new NFT, a Give, an Accept, a Take back, a Burn, an issuer added or stopped, the page reads
// nothing; the hooks hand it the changed answer (marked `pending` while the network has not confirmed it), and that
// is drawn. A second open page of the same account is handed the same answers and shows the same.
//
// What the page keeps is its own: which row's form is open and what is typed in it, which row asks "Burn?", which
// control waits for its answer, and the plugin's words for the last thing it refused. It keeps nothing of an NFT.
import { account, closeInfo, h, info } from "./dom";
import { type Held, type Live, type Mine, type NftHooks, type Offered, type Session, why } from "./hooks";

/** A memo is at most this many bytes (not letters): what the service takes. */
export const MEMO_MAX_BYTES = 80;
/** How many bytes a text is when it is sent. */
export const bytesOf = (text: string) => new TextEncoder().encode(text).length;

export const AUTO_WORDS = "NFTs from these issuers become yours as soon as they are sent. From anyone else they wait under “Offered to you” until you accept.";
export const NOT_LIVE_WORDS = "Not updating by itself right now. It refreshes when you open this page or make a change.";
export const SIGN_IN = "Sign in to see your NFTs.";
const NONE = "None";

// A SEND MADE WHILE A SHARED ACCOUNT IS IN USE IS NOT APPLIED: it becomes a proposal that waits for the account's
// approval, and the call is answered as a failure whose message begins with the kind "proposed: " and goes on with
// words fit to show. That is not an error to the person: the words are said calmly (as Profiles' page does).
const PROPOSED = "proposed: ";
const proposedWords = (e: unknown): string | undefined => {
    const message = why(e);
    return message.startsWith(PROPOSED) && message.length > PROPOSED.length ? message.slice(PROPOSED.length) : undefined;
};

/** Whether the row a control's key names (`take:9`, `stop:carol`, `burn:3`) is in the answer. A control of the frame (`mint`, `add`) has no row. */
const rowOf = (key: string, mine: Mine) => {
    const at = key.indexOf(":");
    if (at < 0) return true;
    const [kind, of] = [key.slice(0, at), key.slice(at + 1)];
    if (kind === "stop") return mine.autoAccept.includes(of);
    return (kind === "take" ? mine.incoming : mine.owned).some((row) => String(row.id) === of);
};

export const mount = (root: ParentNode, hooks: NftHooks) => {
    const $ = <T extends HTMLElement>(id: string) => root.querySelector(`#${id}`) as T;
    const issuer = $<HTMLInputElement>("issuer");

    let session: Session = hooks.session();
    /** Whose what is read and typed here is; undefined: nobody's yet. */
    let owner: string | undefined = session.ready ? session.user : undefined;
    /** What the account has, as last answered (pending or not); undefined: no answer that can be drawn. */
    let mine: Mine | undefined;
    let pending = false;
    /** Whether changes made elsewhere arrive by themselves, as the last answer said. */
    let followed = true;
    /** Why the last answer could not be read; undefined: it could, or none has come. */
    let unread: string | undefined;

    // ---- the page's own
    /** The NFT whose Give form is open, and what is typed in it. */
    let giving: number | null = null;
    let giveTo = "";
    let giveMemo = "";
    /** The NFT whose row asks whether to burn it. */
    let burning: number | null = null;
    /** The controls that wait for their answer, by key (`give:3`, `stop:carol`, `mint`). */
    const busy = new Set<string>();
    /** What the plugin said of the last thing asked that it did not do, and of which control. */
    let said: { key: string; words: string; calm: boolean } | null = null;
    /** Goes up when what is here stops being this account's: an answer to something asked before is not shown. */
    let epoch = 0;

    /** Something the person asked for: its control waits, and what it changed shows when the watched answer does. */
    const doing = (key: string, run: () => Promise<void>, then?: () => void) => {
        if (busy.has(key)) return;
        const asked = epoch;
        busy.add(key);
        said = null;
        draw();
        run()
            .then(
                () => asked === epoch && then?.(),
                (e) => {
                    if (asked !== epoch) return;
                    // A REFUSAL IS SAID AS THE PLUGIN WORDED IT, beside the control that caused it.
                    const proposed = proposedWords(e);
                    said = { key, words: proposed ?? why(e), calm: proposed !== undefined };
                },
            )
            .finally(() => {
                if (asked !== epoch) return;
                busy.delete(key);
                draw();
            });
    };

    const saidClass = () => (said?.calm ? "said" : "said refused");
    /** The plugin's words about the control `key`, where they belong to a row. (Words, as text: never read for a name.) */
    const saidOf = (key: string) => said?.key === key && h("p", { class: saidClass(), "data-testid": "said", role: "status" }, said.words);
    /** The same for a control of the frame (New NFT, Add): its own line. */
    const sayIn = (line: HTMLElement, key: string) => {
        line.hidden = said?.key !== key;
        line.className = saidClass();
        line.textContent = said?.key === key ? said.words : "";
    };
    const button = (label: string, testid: string, key: string | null, press: () => void, kind = "") =>
        h("button", { type: "button", class: kind, "data-testid": testid, disabled: key !== null && busy.has(key), onclick: press }, label);
    const id = (nft: { id: number }) => h("span", { class: "id" }, `#${nft.id}`);
    const word = (text: string) => h("span", { class: "muted" }, text);
    const none = () => h("p", { class: "none" }, NONE);

    // ------------------------------------------------------------ yours

    const giveForm = (nft: Held) => {
        const key = `give:${nft.id}`;
        const to = h("input", { name: "to", "data-testid": "give-to", "aria-label": "Account", placeholder: "account", autocomplete: "off", autocapitalize: "none", spellcheck: "false" });
        const memo = h("input", { name: "memo", "data-testid": "give-memo", "aria-label": "Memo (optional)", placeholder: "memo (optional)", autocomplete: "off" });
        to.value = giveTo;
        memo.value = giveMemo;
        const count = h("span", { "data-testid": "memo-count" });
        const send = h("button", { class: "primary", "data-testid": "give-send" }, "Send");
        // (What is typed is the person's: it is kept as typed, and only the count and the button follow it.)
        const tell = () => {
            const bytes = bytesOf(giveMemo);
            count.textContent = `${bytes}/${MEMO_MAX_BYTES}`;
            count.className = bytes > MEMO_MAX_BYTES ? "count bad" : "count";
            send.disabled = busy.has(key) || !giveTo.trim() || bytes > MEMO_MAX_BYTES;
        };
        to.addEventListener("input", () => ((giveTo = to.value), tell()));
        memo.addEventListener("input", () => ((giveMemo = memo.value), tell()));
        tell();
        const cancel = button("Cancel", "give-cancel", null, () => {
            giving = null;
            if (said?.key === key) said = null;
            draw();
        });
        const form = h("form", { class: "give", "data-testid": "give-form" }, to, memo, count, send, cancel);
        form.addEventListener("submit", (event) => {
            event.preventDefault();
            if (send.disabled) return;
            // ONE PRESS IS ONE CALL: the NFT, the account as typed, the memo as typed.
            doing(
                key,
                () => hooks.give(nft.id, giveTo.trim(), giveMemo),
                () => giving === nft.id && (giving = null),
            );
        });
        return form;
    };

    const ownedRow = (nft: Held) => {
        const offered = !!nft.offeredTo;
        const what = h("div", { class: "what" }, id(nft), " ", word("by "), account(nft.issuer), offered && [" ", word("offered to "), account(nft.offeredTo)]);
        const does = h("div", { class: "do" });
        if (offered) does.append(button("Take back", "take-back", `back:${nft.id}`, () => doing(`back:${nft.id}`, () => hooks.takeBack(nft.id, ""))));
        else if (burning === nft.id)
            // BURNING CANNOT BE UNDONE: it is asked once, on the row itself.
            does.append(
                h("span", { class: "ask", "data-testid": "burn-ask" }, `Burn #${nft.id}? It cannot be undone.`),
                button(
                    "Burn",
                    "burn-yes",
                    `burn:${nft.id}`,
                    () => {
                        burning = null;
                        doing(`burn:${nft.id}`, () => hooks.burn(nft.id));
                    },
                    "danger",
                ),
                button("Cancel", "burn-no", null, () => {
                    burning = null;
                    draw();
                }),
            );
        else
            does.append(
                button("Give", "give", `give:${nft.id}`, () => {
                    // (One form at a time: another row's is closed, and what was typed there is gone.)
                    if (giving !== nft.id) giveTo = giveMemo = "";
                    giving = giving === nft.id ? null : nft.id;
                    burning = null;
                    draw();
                    root.querySelector<HTMLInputElement>('[data-testid="give-to"]')?.focus();
                }),
                button("Burn", "burn", `burn:${nft.id}`, () => {
                    burning = nft.id;
                    giving = null;
                    draw();
                }),
            );
        return h("div", { class: "row", "data-testid": "owned-row", "data-id": nft.id }, what, does, giving === nft.id && !offered && giveForm(nft), saidOf(`give:${nft.id}`), saidOf(`burn:${nft.id}`), saidOf(`back:${nft.id}`));
    };

    // ------------------------------------------------------------ offered to you

    const incomingRow = (nft: Offered) =>
        h(
            "div",
            { class: "row", "data-testid": "incoming-row", "data-id": nft.id },
            h("div", { class: "what" }, id(nft), " ", word("by "), account(nft.issuer), " ", word("from "), account(nft.from)),
            h("div", { class: "do" }, button("Accept", "accept", `take:${nft.id}`, () => doing(`take:${nft.id}`, () => hooks.take(nft.id, "")), "primary")),
            saidOf(`take:${nft.id}`),
        );

    // ------------------------------------------------------------ accept at once

    const issuerRow = (name: string) =>
        h(
            "div",
            { class: "row", "data-testid": "issuer-row", "data-issuer": name },
            h("div", { class: "what" }, account(name)),
            h("div", { class: "do" }, button("Stop", "stop", `stop:${name}`, () => doing(`stop:${name}`, () => hooks.setAutoAccept(name, false)))),
            saidOf(`stop:${name}`),
        );
    const drawAdd = () => void ($<HTMLButtonElement>("add").disabled = busy.has("add") || !issuer.value.trim());

    // ------------------------------------------------------------ the screen

    const count = (testid: string, rows: unknown[]) => void (root.querySelector(`[data-testid="${testid}"]`)!.textContent = String(rows.length));
    const rows = <T>(box: string, list: T[], row: (one: T) => HTMLElement) => $(box).replaceChildren(...(list.length ? list.map(row) : [none()]));

    function draw() {
        const signedIn = session.ready && !!session.user;
        $("who").replaceChildren(!session.ready ? "Connecting" : session.user ? account(session.user) : "Not signed in");
        const banner = $("banner");
        banner.hidden = !session.notice;
        banner.textContent = session.notice;

        const shown = signedIn ? mine : undefined;
        // While there is nothing to draw: why, in one line.
        const state = $("state");
        const words = !session.ready ? "…" : !session.user ? SIGN_IN : (unread ?? (shown ? "" : "…"));
        state.hidden = !words;
        state.textContent = words;
        state.className = signedIn && unread !== undefined ? "said refused" : "empty";
        // An answer could not be read: one control asks again.
        $("again").hidden = !(signedIn && unread !== undefined);

        // The plugin's marks of its answer.
        $("pending").hidden = !(shown && pending);
        $("not-live").hidden = !(shown && !followed);
        $("marks").hidden = $("pending").hidden && $("not-live").hidden;

        $("lists").hidden = !shown;
        if (!shown) return;
        // What the person is typing in a row's form stays theirs across a redraw.
        const active = document.activeElement;
        const typing = active instanceof HTMLInputElement && $("owned").contains(active) ? { name: active.name, start: active.selectionStart, end: active.selectionEnd } : undefined;

        count("yours-count", shown.owned);
        $<HTMLButtonElement>("mint").disabled = busy.has("mint");
        sayIn($("mint-said"), "mint");
        rows("owned", shown.owned, ownedRow);

        count("offered-count", shown.incoming);
        rows("incoming", shown.incoming, incomingRow);

        count("auto-count", shown.autoAccept);
        rows("issuers", shown.autoAccept, issuerRow);
        drawAdd();
        sayIn($("add-said"), "add");

        $("more").hidden = !shown.more;

        if (typing) {
            const again = $("owned").querySelector<HTMLInputElement>(`input[name="${typing.name}"]`);
            if (again) {
                again.focus({ preventScroll: true });
                if (typing.start !== null && typing.end !== null) again.setSelectionRange(typing.start, typing.end);
            }
        }
    }

    const onMine = (item: Live<Mine>) => {
        if (!item.data) {
            mine = undefined;
            unread = item.error ?? "";
            return draw();
        }
        unread = undefined;
        mine = item.data;
        pending = item.pending;
        followed = item.followed;
        // WHAT THE NETWORK HAS SAID: a row that is no longer there has no form, no question and no words left over.
        if (!item.pending) {
            const owned = (nft: number | null) => mine!.owned.find((row) => row.id === nft);
            if (giving !== null && (!owned(giving) || owned(giving)!.offeredTo)) giving = null;
            if (burning !== null && (!owned(burning) || owned(burning)!.offeredTo)) burning = null;
            if (said && !rowOf(said.key, mine)) said = null;
        }
        draw();
    };

    // ------------------------------------------------------------ wiring

    $("auto-info").replaceWith(info(AUTO_WORDS));
    $("not-live").append(info(NOT_LIVE_WORDS));
    $("retry").addEventListener("click", () => hooks.retry());
    $("mint").addEventListener("click", () => doing("mint", () => hooks.mint()));
    issuer.addEventListener("input", drawAdd);
    $("add-form").addEventListener("submit", (event) => {
        event.preventDefault();
        const typed = issuer.value.trim();
        if (!typed || busy.has("add")) return;
        doing(
            "add",
            () => hooks.setAutoAccept(typed, true),
            // (Added: the field is free for the next. Refused: it stays as typed.)
            () => issuer.value.trim() === typed && (issuer.value = ""),
        );
    });
    const onClick = (event: Event) => {
        if (!(event.target instanceof Element && event.target.closest(".info-wrap"))) closeInfo();
    };
    root.addEventListener("click", onClick);

    /** Nobody, or another account: nothing read, typed or said is theirs. */
    const forget = () => {
        epoch++;
        mine = undefined;
        unread = undefined;
        pending = false;
        followed = true;
        giving = burning = null;
        giveTo = giveMemo = issuer.value = "";
        busy.clear();
        said = null;
    };

    const stops = [
        hooks.onSession((next) => {
            // ANOTHER ACCOUNT (or nobody): nothing read, and nothing typed, is theirs. While it is not known who (the
            // plugin is being started again) nothing is thrown away: the same account back finds what it typed.
            const other = next.ready && next.user !== owner;
            session = next;
            if (other) {
                owner = next.user;
                forget();
            }
            draw();
        }),
        hooks.watchMine(onMine),
        () => root.removeEventListener("click", onClick),
    ];
    draw();
    return { stop: () => stops.forEach((stop) => stop()) };
};
