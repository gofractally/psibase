// Profiles' welcome page: a view of the profiles service's client plugin.
// See welcome.html. A new account says who it is (a picture, a display
// name, a few words) or skips it. Either way the step is over: the page
// asks the dock for Home, and the dock, which leads the welcome, goes on
// (packages/user/Home/README.md, decision 21). At this app's own address
// it goes to the Profile page instead.
import { type ClientPluginState, clientPlugin, dock, needsUser } from "@psibase/common-lib";

import { invitedBy } from "./invited";

type Profile = { account: string; display_name: string; bio: string; avatar: string };
type Methods = {
    my_profile: { args: Record<string, never>; result: Profile };
    set_profile: { args: { display_name: string; bio: string }; result: string };
    set_picture: { args: { image: string }; result: null };
};

const plugin = clientPlugin<Methods, Record<string, never>>();
const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const why = (e: unknown) => (e as Error)?.message ?? String(e);
/** Who invited this account and by which invite, as the address says: a claim, said only once the invite's record bears it out (`drawGift`). */
const asked = new URLSearchParams(window.location.search);

/** THE STEP IS OVER, whatever was chosen. In the dock: Home, please (the dock goes on). On a page of its own: the Profile page. */
const done = async () => {
    if (await dock.ready) dock.open(dock.app, "/");
    else window.location.replace("/");
};

// ------------------------------------------------------------ who it is

const name = $<HTMLInputElement>("display-name");
const bio = $<HTMLTextAreaElement>("bio");
const status = $("status");
const save = $<HTMLButtonElement>("save");
let user = "";
let saved: Profile | undefined;
let saving = false;

const say = (text: string, bad = false) => {
    status.className = bad ? "fine bad" : "fine";
    status.textContent = text;
};

const drawWho = (state: ClientPluginState) => {
    user = state.status === "starting" ? "" : state.user;
    $("title").textContent = user ? `Welcome, ${user}` : "Welcome";
    if (!chosen && !$("face").querySelector("img")) $("letter").textContent = user.charAt(0).toUpperCase();
    for (const control of [name, bio, save, $<HTMLButtonElement>("choose"), $<HTMLButtonElement>("face")]) control.disabled = !user || saving;
    if (state.status !== "starting" && !user) say("Sign in to set up your profile.");
};

const showPicture = (src: string) => {
    const image = document.createElement("img");
    image.alt = "";
    image.src = src;
    $("face").replaceChildren(image);
};

const read = async () => {
    saved = await plugin.call("my_profile", {});
    // (What the person already typed is theirs.)
    if (!name.value) name.value = saved.display_name;
    if (!bio.value) bio.value = saved.bio;
    if (saved.avatar && !chosen) showPicture(saved.avatar);
};

// ----------------------------------------------------------- the picture
//
// What the person chose is drawn small and square here (256 x 256, the
// middle of the picture) and written as a JPEG of at most 100 KiB, which
// is what a picture may be. Nothing is sent until Save.

const SIDE = 256;
const MOST = 100 * 1024;
/** The picture chosen and not yet saved: its bytes as base64. */
let chosen: string | undefined;

const shrink = async (file: File): Promise<string> => {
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
    throw new Error("the picture is too large");
};

$<HTMLInputElement>("file").addEventListener("change", (event) => {
    const file = (event.target as HTMLInputElement).files?.[0];
    if (!file) return;
    shrink(file).then(
        (base64) => {
            chosen = base64;
            showPicture(`data:image/jpeg;base64,${base64}`);
            say("");
        },
        () => say("That file could not be read as a picture.", true),
    );
});
for (const id of ["face", "choose"]) $(id).addEventListener("click", () => $<HTMLInputElement>("file").click());

// ------------------------------------------------------------- the press

$("form").addEventListener("submit", (event) => {
    event.preventDefault();
    if (saving || !user) return;
    const words = { display_name: name.value.trim(), bio: bio.value.trim() };
    const changed = !saved || words.display_name !== saved.display_name || words.bio !== saved.bio;
    // (Nothing entered: Save is Not now.)
    if (!chosen && (!changed || (!words.display_name && !words.bio && !saved?.display_name && !saved?.bio))) return void done();
    saving = true;
    drawWho(plugin.state());
    say("Saving…");
    void (async () => {
        try {
            // (A picture is said only with a profile: the profile is set first, whatever it says.)
            if (changed || chosen) await plugin.call("set_profile", words);
            saved = { account: user, avatar: saved?.avatar ?? "", ...words };
            if (chosen) {
                // The picture is a file of the person's own files, which the Files app's plugin writes
                // (gofractally/psibase#2524).
                await plugin.call("set_picture", { image: chosen });
                chosen = undefined;
            }
            await done();
        } catch (e) {
            saving = false;
            drawWho(plugin.state());
            // Files asks first whether Profile may keep files, on its own page (never inside the dock, where its
            // question is shown and this call waits): the name is saved; the picture is set from the Profile page.
            const need = needsUser(e);
            if (need) say(`Your name is saved. Your picture is not yet: ${need.sentence}. Choose it again on your Profile page.`);
            else say(`Not saved: ${why(e)}`, true);
        }
    })();
});
$("skip").addEventListener("click", () => void done());

// ------------------------------------------------- what the inviter gave
//
// THE INVITE'S OWN RECORD. The line "From @inviter: 100 PSI fuel · 100 PSI
// gift · a 200 PSI favor" is what the invite that made this account gave
// it: figures of the chain, read from the invite service's record of that
// invite (invited.ts), which also says whether the address's claim holds
// (the invite was used, made this account, and that inviter paid for it).
// Where it does not, or the record cannot be read, the line is not shown.
// No figure is written here.

const drawGift = async (account: string) => {
    const given = await invitedBy(asked.get("inviter"), asked.get("invite"), account);
    $("from").hidden = !given;
    if (!given) return;
    $("from-who").textContent = `From @${given.inviter}`;
    $("from-what").textContent = [given.fuel && `${given.fuel} fuel`, given.gift && `${given.gift} gift`, given.favor && `a ${given.favor} favor`].filter(Boolean).join(" · ");
};

// --------------------------------------------------------------- wiring

let started = false;
plugin.onState((state) => {
    drawWho(state);
    if (!started && state.status !== "starting") {
        started = true;
        if (state.user) void read().catch((e) => console.error("profiles:", why(e)));
        void drawGift(state.user ?? "");
    }
});
