// Profiles' page: a view of the profiles service's client plugin. See
// index.html. Every read and every command is a call of the plugin; what is
// shown changes when the plugin says it changed (its events come from
// blocks), never from a command's own return.
import { type ClientPluginState, account, clientPlugin, needsUser } from "@psibase/common-lib";

type Page = { first: number | null; after: string | null; last: number | null; before: string | null };
type Connection<T> = { edges: { node: T }[]; pageInfo: { hasNextPage: boolean }; block: number };
type Profile = { account: string; display_name: string; bio: string; avatar: string };
type Asking = { id: string; app: string; origin: string; what: string; account: string; asked_at: number };
type Granted = { app: string; what: string; since: number };

type Methods = {
    my_profile: { args: Record<string, never>; result: Profile };
    set_profile: { args: { display_name: string; bio: string }; result: string };
    set_picture: { args: { image: string }; result: null };
    remove_picture: { args: Record<string, never>; result: null };
    permissions: { args: { page: Page }; result: Connection<Granted> };
    revoke: { args: { app: string }; result: null };
    requests: { args: { page: Page }; result: Connection<Asking> };
    pending_request: { args: { id: string }; result: Asking | null };
    answer_request: { args: { id: string; allow: boolean }; result: null };
    grant: { args: { app: string }; result: null };
    declined: { args: { page: Page }; result: Connection<Granted> };
    ask_again: { args: { app: string }; result: null };
};
type Events = {
    permission_changed: { app: string };
    requests_changed: Record<string, never>;
    profile_changed: Record<string, never>;
};

const plugin = clientPlugin<Methods, Events>();
const PAGE: Page = { first: 100, after: null, last: null, before: null };

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const el = <K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, className?: string) => {
    const made = document.createElement(tag);
    if (text !== undefined) made.textContent = text;
    if (className) made.className = className;
    return made;
};
const when = (seconds: number) => (seconds ? new Date(seconds * 1000).toLocaleDateString() : "");
const why = (e: unknown) => (e as Error)?.message ?? String(e);

// ------------------------------------------------------------ the state

// The way back to the network's front page: the account module's address.
($("home-link") as HTMLAnchorElement).href = account.links.home();

let state: ClientPluginState = plugin.state();
const drawState = () => {
    $("who").textContent =
        state.status === "starting" ? "Connecting" : state.user ? `@${state.user}` : "Not signed in";
    const banner = $("banner");
    const behind = state.status === "stale" || state.status === "not live";
    banner.hidden = !behind;
    if (behind)
        banner.textContent =
            state.status === "stale"
                ? `What is shown may be behind: ${state.reason || "the connection is being made again"}.`
                : `What is shown is not being kept current: ${state.reason}.`;
    const signedIn = !!state.user && state.status !== "starting";
    for (const id of ["display-name", "bio"]) ($(id) as HTMLInputElement).disabled = !signedIn;
    drawSave();
    drawPicture();
};

// ---------------------------------------------------------- my profile

let saved: Profile | undefined;
let saving = false;
const name = $<HTMLInputElement>("display-name");
const bio = $<HTMLTextAreaElement>("bio");
const dirty = () => !!saved && (name.value !== saved.display_name || bio.value !== saved.bio);
const drawSave = () => {
    $<HTMLButtonElement>("save").disabled = !state.user || saving || !dirty();
};
const readProfile = async () => {
    if (!state.user) return;
    const before = saved;
    saved = await plugin.call("my_profile", {});
    // What the user is typing is theirs: only fields they have not changed are replaced.
    if (!before || name.value === before.display_name) name.value = saved.display_name;
    if (!before || bio.value === before.bio) bio.value = saved.bio;
    drawSave();
    drawPicture();
};
name.addEventListener("input", drawSave);
bio.addEventListener("input", drawSave);
$("profile-form").addEventListener("submit", (event) => {
    event.preventDefault();
    if (saving || !dirty()) return;
    saving = true;
    drawSave();
    const status = $("save-status");
    status.className = "note";
    status.textContent = "Sent, waiting for a block";
    plugin
        .call("set_profile", { display_name: name.value, bio: bio.value })
        // Resolved: the transaction was applied in a block.
        .then(readProfile)
        .then(
            () => (status.textContent = "Saved"),
            (e) => {
                status.className = "note bad";
                status.textContent = `Not saved: ${why(e)}`;
            },
        )
        .finally(() => {
            saving = false;
            drawSave();
        });
});

// ---------------------------------------------------------- the picture
//
// A file of the person's own files (gofractally/psibase#2524). The page hands the chosen file's bytes to the
// plugin, which says in plain words what is not a picture and asks the Files app's plugin to write what is.
// Where Files has to ask the person first (Profile has not been let keep files), the call ends with Files'
// sentence and the page shows it beside ONE button that goes to Files' own page; what was chosen waits in this
// tab meanwhile and is saved when the person comes back.

const MOST = 100 * 1024;
const SIDE = 256;
/** The picture chosen that waits for the person's decision in Files: its bytes as base64, for this tab only. */
const WAITING = "profiles.picture-waiting";
/** The address of a picture that did not load: the letter stands in for that one. */
let broken = "";
let picturing = false;
const pictureSays = (text: string, bad = false) => {
    const status = $("picture-status");
    status.className = bad ? "note bad" : "note";
    status.textContent = text;
};
function drawPicture() {
    const signedIn = !!state.user && state.status !== "starting";
    const shown = saved?.avatar && saved.avatar !== broken ? saved.avatar : "";
    const face = $("picture");
    const image = face.querySelector("img");
    if (!shown) {
        const letter = el("span", (state.user ?? "").charAt(0).toUpperCase());
        letter.id = "picture-letter";
        face.replaceChildren(letter);
    } else if (image?.dataset.of !== shown) {
        const made = el("img");
        made.alt = "";
        made.dataset.of = shown;
        made.addEventListener("error", () => {
            broken = shown;
            drawPicture();
        });
        // (Asked about each time it is drawn anew: the address is one, whatever the picture is.)
        made.src = `${shown}?${Date.now()}`;
        face.replaceChildren(made);
    }
    $<HTMLButtonElement>("choose-picture").disabled = !signedIn || picturing;
    const remove = $<HTMLButtonElement>("remove-picture");
    remove.hidden = !shown;
    remove.disabled = !signedIn || picturing;
}
const toBase64 = (bytes: Uint8Array) => {
    let text = "";
    for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    return btoa(text);
};
/** A picture too large to keep as it is, drawn small and square (the middle of it) as a JPEG. */
const shrink = async (file: Blob): Promise<string> => {
    const picture = await createImageBitmap(file);
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = SIDE;
    const side = Math.min(picture.width, picture.height);
    canvas.getContext("2d")!.drawImage(picture, (picture.width - side) / 2, (picture.height - side) / 2, side, side, 0, 0, SIDE, SIDE);
    for (const quality of [0.86, 0.7, 0.5, 0.3]) {
        const url = canvas.toDataURL("image/jpeg", quality);
        const base64 = url.slice(url.indexOf(",") + 1);
        if ((base64.length * 3) / 4 <= MOST) return base64;
    }
    throw new Error("That picture is too large. A picture is at most 100 KiB.");
};
const savePicture = async (image: string) => {
    picturing = true;
    $("picture-decide").hidden = true;
    pictureSays("Saving");
    drawPicture();
    try {
        await plugin.call("set_picture", { image });
        sessionStorage.removeItem(WAITING);
        broken = "";
        await readProfile();
        // (A picture is said only with a profile. An account that has said nothing of itself yet has none: it is
        // made, with what the form says now, and then carries the picture.)
        if (saved && !saved.avatar) {
            await plugin.call("set_profile", { display_name: saved.display_name, bio: saved.bio });
            await readProfile();
        }
        $("picture").querySelector("img")?.remove();
        pictureSays("Saved");
    } catch (e) {
        const need = needsUser(e);
        if (need) {
            // Files decides, on its own page: its sentence, and the one button that goes there.
            sessionStorage.setItem(WAITING, image);
            pictureSays(need.sentence);
            const decide = $<HTMLButtonElement>("picture-decide");
            decide.hidden = false;
            decide.onclick = () => plugin.proceed(need);
        } else {
            sessionStorage.removeItem(WAITING);
            pictureSays(`Not saved: ${why(e)}`, true);
        }
    } finally {
        picturing = false;
        drawPicture();
    }
};
$<HTMLInputElement>("picture-file").addEventListener("change", (event) => {
    const input = event.target as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file || picturing) return;
    void (async () => {
        try {
            // As it is where it fits (the plugin says what is not a picture); drawn smaller where it does not.
            const image = file.size <= MOST ? toBase64(new Uint8Array(await file.arrayBuffer())) : await shrink(file).catch((e) => Promise.reject(e instanceof Error && /too large/.test(e.message) ? e : new Error("That file is not a picture. A picture is a PNG, JPEG or WebP image.")));
            await savePicture(image);
        } catch (e) {
            pictureSays(`Not saved: ${why(e)}`, true);
        }
    })();
});
$("choose-picture").addEventListener("click", () => $<HTMLInputElement>("picture-file").click());
$("remove-picture").addEventListener("click", () => {
    if (picturing) return;
    picturing = true;
    pictureSays("Removing");
    drawPicture();
    plugin
        .call("remove_picture", {})
        .then(readProfile)
        .then(
            () => pictureSays("Removed"),
            (e) => pictureSays(`Not removed: ${why(e)}`, true),
        )
        .finally(() => {
            picturing = false;
            drawPicture();
        });
});
/** The person is back from Files' page: what they chose before going is saved now (asked once; a second refusal is shown). */
const resumePicture = () => {
    const waiting = sessionStorage.getItem(WAITING);
    if (!waiting || !state.user || picturing) return;
    sessionStorage.removeItem(WAITING);
    void savePicture(waiting);
};

// ------------------------------------------------- requests and grants

const act = (button: HTMLButtonElement, run: () => Promise<unknown>, note: HTMLElement) => {
    button.disabled = true;
    run().catch((e) => {
        button.disabled = false;
        note.className = "note bad";
        note.textContent = why(e);
    });
};
/** An account name as the page shows one: the `@` mark and the one style, whole. Only for names the program writes. */
const accountName = (name: string) => {
    const made = el("span", `@${name}`, "account-name");
    made.dataset.account = name;
    return made;
};
/** What an app asks, in words, with its name as a name. */
const asks = (r: Asking) => {
    const text = el("div");
    text.append(
        accountName(r.app),
        " asks to read profiles: the display name, the few words and the picture that every account shows." +
            (r.origin && r.origin !== r.app ? " It asked while you were in " : ""),
        ...(r.origin && r.origin !== r.app ? [accountName(r.origin), "."] : []),
    );
    return text;
};

// EACH REQUEST IS ANSWERED WHERE IT IS LISTED, IN ONE PRESS (the owner, 2026-12-10: no "Decide" and then
// "Allow"). The plugin says `requests_changed` when it is decided, and the row is gone; the section with it when
// nothing waits.
const readRequests = async () => {
    const box = $("requests");
    const section = $("waiting");
    if (!state.user) return void (section.hidden = true);
    const page = await plugin.call("requests", { page: PAGE });
    section.hidden = !page.edges.length;
    box.replaceChildren(
        ...page.edges.map(({ node }) => {
            const row = el("div", undefined, "row");
            const text = el("div");
            const note = el("small", `asked ${when(node.asked_at)}. Either answer is kept, and you can change it below.`);
            text.append(asks(node), note);
            const answers = el("div", undefined, "answers");
            const allow = el("button", "Allow", "primary");
            const decline = el("button", "Don't allow");
            allow.dataset.testid = "request-allow";
            decline.dataset.testid = "request-decline";
            const answer = (yes: boolean) => {
                allow.disabled = decline.disabled = true;
                plugin.call("answer_request", { id: node.id, allow: yes }).catch((e) => {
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
        ...(page.pageInfo.hasNextPage ? [el("p", "100 and more.", "note")] : []),
    );
};

const readGranted = async () => {
    const box = $("granted");
    if (!state.user) return box.replaceChildren(el("p", "Sign in to see them.", "empty"));
    const page = await plugin.call("permissions", { page: PAGE });
    if (!page.edges.length) return box.replaceChildren(el("p", "No app reads profiles for you.", "empty"));
    box.replaceChildren(
        ...page.edges.map(({ node }) => {
            const row = el("div", undefined, "row");
            const text = el("div");
            const note = el("small", `since ${when(node.since)}`);
            const name = el("div");
            name.append(accountName(node.app));
            text.append(name, note);
            const revoke = el("button", "Stop");
            revoke.addEventListener("click", () => act(revoke, () => plugin.call("revoke", { app: node.app }), note));
            row.append(text, revoke);
            return row;
        }),
        ...(page.pageInfo.hasNextPage ? [el("p", "100 and more.", "note")] : []),
    );
};

/** The apps the user said no to: a no is kept as a yes is, and is changed here. */
const readDeclined = async () => {
    const box = $("declined");
    const section = $("refused");
    if (!state.user) return void (section.hidden = true);
    const page = await plugin.call("declined", { page: PAGE });
    section.hidden = !page.edges.length;
    box.replaceChildren(
        ...page.edges.map(({ node }) => {
            const row = el("div", undefined, "row");
            const text = el("div");
            const note = el("small", `since ${when(node.since)}`);
            const name = el("div");
            name.append(accountName(node.app));
            text.append(name, note);
            const answers = el("div", undefined, "answers");
            const allow = el("button", "Allow");
            const again = el("button", "Ask me again");
            allow.addEventListener("click", () => act(allow, () => plugin.call("grant", { app: node.app }), note));
            again.addEventListener("click", () => act(again, () => plugin.call("ask_again", { app: node.app }), note));
            answers.append(allow, again);
            row.append(text, answers);
            return row;
        }),
    );
};

// --------------------------------------------------------------- wiring

const quietly = (run: () => Promise<unknown>) => void run().catch((e) => console.error("profiles:", why(e)));
const readAll = () => {
    quietly(readProfile);
    quietly(readRequests);
    quietly(readGranted);
    quietly(readDeclined);
};

// Subscribe first, then read.
plugin.on("profile_changed", () => quietly(readProfile));
plugin.on("requests_changed", () => quietly(readRequests));
plugin.on("permission_changed", () => {
    quietly(readGranted);
    quietly(readDeclined);
});
// Another app's plugin needs a decision only this page can explain: it is in the list, with its two answers.
plugin.onPresent(() => void readRequests().then(() => $("waiting").scrollIntoView({ block: "start" }), () => undefined));
// Another account, or the plugin was started again: everything read is void.
plugin.onSession(() => {
    saved = undefined;
    broken = "";
    readAll();
});
let started = false;
plugin.onState((next) => {
    state = next;
    drawState();
    if (!started && next.status !== "starting") {
        started = true;
        readAll();
        resumePicture();
    }
});
