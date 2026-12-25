// The Profile page: what a person says of themself, and which apps may show it. See index.html.
//
// It draws what its hooks hand it (hooks.ts) and tells them what the person did. EVERYTHING SHOWN IS A WATCHED
// ANSWER: after Save, a picture chosen or removed, an app allowed or stopped, the page reads nothing; the hooks
// hand it the changed answer (marked `pending` while the network has not confirmed it), and that is drawn. A second
// open page of the same account is handed the same answers and shows the same.
import { type Asking, type Decisions, type Granted, type Live, type Mine, type ProfilesHooks, type Session, why } from "./hooks";
import { proposedWords } from "./proposed";
import { networkSaid, notEnough, wantOfResources } from "./refused";

const el = <K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, className?: string) => {
    const made = document.createElement(tag);
    if (text !== undefined) made.textContent = text;
    if (className) made.className = className;
    return made;
};
const when = (seconds: number) => (seconds ? new Date(seconds * 1000).toLocaleDateString() : "");

/** What the provider field holds as it would be stored: an origin (`https://host[:port]`), empty, or the text as typed where it is no address. */
export const providerOf = (typed: string) => {
    const text = typed.trim();
    try {
        const to = new URL(text);
        if ((to.protocol === "https:" || to.protocol === "http:") && !to.username && !to.password && to.pathname === "/" && !to.search && !to.hash) return to.origin;
    } catch {
        // As typed.
    }
    return text;
};

/** An address as it is typed is put in the form an address has: no spaces, small letters. The person is never asked to. */
export const tidyAddress = (typed: string) => typed.replace(/\s+/g, "").toLowerCase();

/**
 * WHAT ONE SAVE SENDS: the words where they differ from what is saved, the provider where it differs from what is
 * saved (an account that has named none is offered this node: its first Save publishes it). Null: unchanged.
 */
export const whatChanged = (was: Mine, now: { displayName: string; bio: string }, providerNow: string) => ({
    words: now.displayName !== was.displayName || now.bio !== was.bio ? now : null,
    provider: providerNow !== was.provider ? providerNow : null,
});

export const mount = (root: ParentNode, hooks: ProfilesHooks) => {
    const $ = <T extends HTMLElement>(id: string) => root.querySelector(`#${id}`) as T;
    const name = $<HTMLInputElement>("display-name");
    const bio = $<HTMLTextAreaElement>("bio");
    const provider = $<HTMLInputElement>("provider");
    const thisNode = hooks.thisNode();

    // The way back to the network's front page: the account module's address.
    $<HTMLAnchorElement>("home-link").href = hooks.links.home();

    let session: Session = hooks.session();
    /** Whose what is read and typed here is; undefined: nobody's yet. */
    let owner: string | undefined = session.ready ? session.user : undefined;
    /** The profile as the network has it: the last answer that was not pending. What the form is compared with. */
    let saved: Mine | undefined;
    /** The profile as last answered, pending or not: what the card shows. */
    let shown: Mine | undefined;
    let pending = false;
    /** Whether changes to the profile made elsewhere arrive by themselves, as its last answer said. */
    let followed = true;
    /** How many things this page asked for and has not heard back about. */
    let busy = 0;
    /** The last answer of the profile, and of the apps, could not be read. */
    let unreadMine = false;
    let unreadDecisions = false;
    /** The form's status line holds the reason the profile could not be read (and not what a Save came to). */
    let saidUnread = false;
    /** The fields the person typed in before the profile was first read: what they typed stays when it is. */
    const typedBefore = new Set<HTMLElement>();
    /** The address the unsaved picture is shown from, made of its bytes: released when another takes its place. */
    let bytesUrl = "";
    /** The picture's address that did not load (the file is no longer the one the profile names): not drawn again. Another address is tried. */
    let unloaded = "";
    /** The chain's own sentence behind each status line that says a refusal in plain words: shown under Details, for as long as the line says it. */
    const behind = new Map<HTMLElement, string>();
    const drawBehind = () => {
        const said = $("network-said");
        said.hidden = !behind.size;
        said.replaceChildren(...[...behind.values()].map((sentence) => el("div", networkSaid(sentence))));
    };

    // ------------------------------------------------------------ who

    const drawSession = () => {
        $("who").textContent = !session.ready ? "Connecting" : session.user ? `@${session.user}` : "Not signed in";
        const banner = $("banner");
        banner.hidden = !session.notice;
        banner.textContent = session.notice;
        const signedIn = session.ready && !!session.user;
        // THE FIELDS ARE THE PERSON'S TO TYPE IN as soon as it is known who they are, read or not: what they type before
        // the profile is read is kept when it is. SAVE WAITS FOR THE READ (`dirty`): nothing is saved over a profile
        // that was never read.
        for (const field of [name, bio, provider]) field.disabled = !signedIn;
        // An answer could not be read: one control asks again (the reason is said where the answer would be).
        $("retry").hidden = !signedIn || !(unreadMine || unreadDecisions);
        drawSave();
        drawCard();
    };

    // ---------------------------------------------------------- my profile

    const typedProvider = () => providerOf(provider.value);
    const drawProvider = () => {
        const note = $("provider-note");
        const typed = typedProvider();
        const was = saved?.provider;
        note.textContent =
            was === undefined
                ? ""
                : typed === was
                  ? typed === ""
                      ? "None published."
                      : typed === thisNode
                        ? "This node. Others reach you here."
                        : "Another node than this one. Others reach you there."
                  : was === ""
                    ? typed === thisNode
                        ? "Not published yet. Save publishes this node as where others reach you."
                        : "Not published yet."
                    : typed === ""
                      ? "Save takes your provider off your profile."
                      : "Not saved yet.";
        $("provider-here").hidden = was === undefined || typed === thisNode || !session.user;
    };
    const dirty = () => !!saved && (name.value !== saved.displayName || bio.value !== saved.bio || typedProvider() !== saved.provider);
    const drawSave = () => {
        $<HTMLButtonElement>("save").disabled = !session.user || busy > 0 || pending || !dirty();
        drawProvider();
    };

    /** The card: the profile as last answered, also while the network has not confirmed it. */
    const drawCard = () => {
        const signedIn = session.ready && !!session.user;
        const account = shown?.account ?? session.user;
        $("shown-name").textContent = shown?.displayName || (account ? `@${account}` : "");
        $("shown-account").textContent = shown?.displayName && account ? `@${account}` : "";
        $("shown-bio").textContent = shown?.bio ?? "";
        $("pending").hidden = !pending;
        $("not-followed").hidden = followed;
        const face = $("face");
        const address = shown?.unsavedPicture ? bytesUrl : shown?.picture ? hooks.pictureSrc(shown.picture, shown.pictureBlock) : "";
        // (An address that did not load is drawn as no picture is: the letter. The profile still names a picture, so the buttons stay.)
        const src = address === unloaded ? "" : address;
        const drawn = face.querySelector("img");
        if (src) {
            if (drawn?.getAttribute("src") !== src) {
                const image = el("img");
                image.alt = "";
                image.addEventListener("error", () => {
                    unloaded = src;
                    drawCard();
                });
                image.src = src;
                face.replaceChildren(image);
            }
        } else if (drawn || !face.querySelector("#letter")) {
            const letter = el("span");
            letter.id = "letter";
            face.replaceChildren(letter);
        }
        const letter = face.querySelector("#letter");
        if (letter) letter.textContent = (shown?.displayName || account || "").charAt(0).toUpperCase();
        const has = !!shown && (!!shown.picture || !!shown.unsavedPicture);
        const choose = $<HTMLButtonElement>("choose-picture");
        choose.textContent = has ? "Change picture" : "Add a picture";
        choose.disabled = !signedIn || !shown || busy > 0 || pending;
        const remove = $<HTMLButtonElement>("remove-picture");
        remove.hidden = !has;
        remove.disabled = busy > 0 || pending;
    };

    const onMine = (item: Live<Mine>) => {
        const status = $("save-status");
        unreadMine = !item.data;
        if (!item.data) {
            status.className = "note bad";
            status.textContent = item.error ?? "";
            saidUnread = true;
            return drawSession();
        }
        // (Read: the reason it could not be is no longer said.)
        if (saidUnread) status.textContent = "";
        saidUnread = false;
        const before = saved;
        shown = item.data;
        pending = item.pending;
        followed = item.followed;
        // (The picture not yet confirmed is shown from its bytes.)
        if (bytesUrl) URL.revokeObjectURL(bytesUrl);
        const unsaved = shown.unsavedPicture;
        bytesUrl = unsaved ? URL.createObjectURL(new Blob([unsaved.image as BlobPart], { type: unsaved.contentType })) : "";
        if (!item.pending) {
            saved = item.data;
            // What the person is typing is theirs: only fields they have not changed are replaced.
            if (before ? name.value === before.displayName : !typedBefore.has(name)) name.value = saved.displayName;
            if (before ? bio.value === before.bio : !typedBefore.has(bio)) bio.value = saved.bio;
            // (None said: this node is shown, and is what the first Save publishes.)
            if (before ? typedProvider() === before.provider || typedProvider() === (before.provider || thisNode) : !typedBefore.has(provider)) provider.value = saved.provider || thisNode;
            typedBefore.clear();
        }
        drawSession();
    };

    /**
     * Something the person asked for: the controls wait for it, and what it changed shows when the watched answer does.
     * `what`: what it is to the person ("this picture"), for the words of a refusal.
     */
    const doing = (run: () => Promise<void>, status: HTMLElement, done: string, what: string) => {
        busy++;
        status.className = "note";
        status.textContent = "";
        behind.delete(status);
        drawBehind();
        if (status === $("save-status")) saidUnread = false;
        drawSession();
        run()
            .then(
                () => (status.textContent = done),
                (e) => {
                    // (In a shared account the change is a proposal: said calmly, and the form stays as typed. proposed.ts.)
                    const proposed = proposedWords(e);
                    // (For want of resources: said in plain words, and the chain's own under Details. refused.ts.)
                    const wanting = proposed === undefined ? wantOfResources(e) : undefined;
                    status.className = proposed ? "note" : "note bad";
                    status.textContent = proposed ?? (wanting === undefined ? `Not saved: ${why(e)}` : notEnough(what));
                    if (wanting !== undefined) behind.set(status, wanting);
                    drawBehind();
                },
            )
            .finally(() => {
                busy--;
                drawSession();
            });
    };

    for (const field of [name, bio, provider]) field.addEventListener("input", () => void (saved || typedBefore.add(field)));
    $("retry").addEventListener("click", () => hooks.retry());
    name.addEventListener("input", drawSave);
    bio.addEventListener("input", drawSave);
    provider.addEventListener("input", () => {
        const tidy = tidyAddress(provider.value);
        if (tidy !== provider.value) provider.value = tidy;
        drawSave();
    });
    $("provider-here").addEventListener("click", () => {
        provider.value = thisNode;
        drawSave();
    });
    $("profile-form").addEventListener("submit", (event) => {
        event.preventDefault();
        if (!saved || busy > 0 || pending || !dirty()) return;
        // ONE PRESS IS ONE CALL, with only what changed.
        const change = whatChanged(saved, { displayName: name.value, bio: bio.value }, typedProvider());
        doing(() => hooks.save(change), $("save-status"), "Saved", "this change");
    });
    $("choose-picture").addEventListener("click", () => {
        const status = $("picture-status");
        doing(
            async () => {
                let picture;
                try {
                    picture = await hooks.choosePicture();
                } catch {
                    throw new Error("that file could not be read as a picture");
                }
                if (picture) await hooks.setPicture(picture);
            },
            status,
            "",
            "this picture",
        );
    });
    $("remove-picture").addEventListener("click", () => doing(() => hooks.removePicture(), $("picture-status"), "", "this change"));

    // ------------------------------------------------- requests and grants

    const act = (button: HTMLButtonElement, run: () => Promise<void>, note: HTMLElement) => {
        button.disabled = true;
        run().catch((e) => {
            button.disabled = false;
            note.className = "note bad";
            note.textContent = why(e);
        });
    };
    /** An account name as the page shows one: the `@` mark and the one style, whole. Only for names the program writes. */
    const accountName = (account: string) => {
        const made = el("span", `@${account}`, "account-name");
        made.dataset.account = account;
        return made;
    };
    /** What an app asks, in words, with its name as a name. */
    const asks = (r: Asking) => {
        const text = el("div");
        const elsewhere = !!r.origin && r.origin !== r.app;
        text.append(
            accountName(r.app),
            " asks to read profiles: the display name, the few words and the picture that every account shows." + (elsewhere ? " It asked while you were in " : ""),
            ...(elsewhere ? [accountName(r.origin), "."] : []),
        );
        // (The app's own reason, in its words: said as the app's.)
        if (r.why) text.append(el("div", `It says: “${r.why}”`, "note"));
        return text;
    };

    // EACH REQUEST IS ANSWERED WHERE IT IS LISTED, IN ONE PRESS. The row goes when the watched answer no longer has
    // it; the section with it when nothing waits.
    const drawRequests = (requests: Asking[]) => {
        $("waiting").hidden = !requests.length;
        $("requests").replaceChildren(
            ...requests.map((node) => {
                const row = el("div", undefined, "row");
                const text = el("div");
                const note = el("small", `asked ${when(node.askedAt)}. Either answer is kept, and you can change it below.`);
                text.append(asks(node), note);
                const answers = el("div", undefined, "answers");
                const allow = el("button", "Allow", "primary");
                const decline = el("button", "Don't allow");
                allow.dataset.testid = "request-allow";
                decline.dataset.testid = "request-decline";
                const answer = (yes: boolean) => {
                    allow.disabled = decline.disabled = true;
                    hooks.answerRequest(node.id, yes).catch((e) => {
                        allow.disabled = decline.disabled = false;
                        note.className = "note bad";
                        note.textContent = why(e);
                    });
                };
                allow.addEventListener("click", () => answer(true));
                decline.addEventListener("click", () => answer(false));
                answers.append(allow, decline);
                row.append(text, answers);
                return row;
            }),
        );
    };

    const drawGranted = (permissions: Granted[]) => {
        const box = $("granted");
        if (!permissions.length) return box.replaceChildren(el("p", "No app reads profiles for you.", "empty"));
        box.replaceChildren(
            ...permissions.map((node) => {
                const row = el("div", undefined, "row");
                const text = el("div");
                const note = el("small", `since ${when(node.since)}`);
                const app = el("div");
                app.append(accountName(node.app));
                text.append(app, note);
                const revoke = el("button", "Stop");
                revoke.dataset.testid = "granted-stop";
                revoke.addEventListener("click", () => act(revoke, () => hooks.revoke(node.app), note));
                row.append(text, revoke);
                return row;
            }),
        );
    };

    /** The apps the person said no to: a no is kept as a yes is, and is changed here. */
    const drawDeclined = (declined: Granted[]) => {
        $("refused").hidden = !declined.length;
        $("declined").replaceChildren(
            ...declined.map((node) => {
                const row = el("div", undefined, "row");
                const text = el("div");
                const note = el("small", `since ${when(node.since)}`);
                const app = el("div");
                app.append(accountName(node.app));
                text.append(app, note);
                const answers = el("div", undefined, "answers");
                const allow = el("button", "Allow");
                const again = el("button", "Ask me again");
                allow.dataset.testid = "declined-allow";
                again.dataset.testid = "declined-again";
                allow.addEventListener("click", () => act(allow, () => hooks.grant(node.app), note));
                again.addEventListener("click", () => act(again, () => hooks.askAgain(node.app), note));
                answers.append(allow, again);
                row.append(text, answers);
                return row;
            }),
        );
    };

    const onDecisions = (item: Live<Decisions>) => {
        unreadDecisions = !item.data;
        drawSession();
        if (!item.data) return $("granted").replaceChildren(el("p", item.error ?? "", "note bad"));
        drawRequests(item.data.requests);
        drawGranted(item.data.permissions);
        drawDeclined(item.data.declined);
    };

    // --------------------------------------------------------------- wiring

    /** Nobody, or another account: nothing read is theirs. */
    const forget = () => {
        saved = shown = undefined;
        unreadMine = unreadDecisions = false;
        typedBefore.clear();
        pending = false;
        followed = true;
        name.value = bio.value = provider.value = "";
        $("save-status").textContent = $("picture-status").textContent = "";
        behind.clear();
        drawBehind();
        $("waiting").hidden = $("refused").hidden = true;
        $("granted").replaceChildren(el("p", session.ready && !session.user ? "Sign in to see them." : "Loading", "empty"));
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
            drawSession();
        }),
        hooks.watchMine(onMine),
        hooks.watchDecisions(onDecisions),
        // Another app's plugin needs a decision only this page can explain: it is in the list, with its two answers.
        hooks.onPresent(() => $("waiting").scrollIntoView?.({ block: "start" })),
    ];
    drawSession();
    return { stop: () => stops.forEach((stop) => stop()) };
};
