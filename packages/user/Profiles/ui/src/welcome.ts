// Profiles' welcome page: a view of the profiles service's client plugin.
// See welcome.html. A new account says who it is (a picture, a display
// name, a few words) or skips it. Either way the step is over: the page
// asks the dock for Home, and the dock, which leads the welcome, goes on
// (packages/user/Home/README.md, decision 21). At this app's own address
// it goes to the Profile page instead.
//
// THE PAGE IS FOR A NAME AND A PICTURE, and asks nothing else: the invite
// that made the account was accepted before this page, and what it gave is
// not this page's to say (it read the invite's record and drew a "From
// @inviter" box until 2026-12-14). Whatever the address carries is not read.
import { type ClientPluginState, dock, onlyInHome } from "@psibase/common-lib";

import type { Mine, PictureBytes } from "./hooks";
import { pictureAddress } from "./picture-address";
import { shrink } from "./picture-file";
import { livePlugin, watchMine } from "./plugin-live";
import { proposedWords } from "./proposed";

// THE WELCOME PAGE IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one hand-over every app
// makes): at the top of its tab this page hands the tab to Home with Profile open at the same place, and does nothing
// else. No plugin is made, nothing is drawn, nobody is asked.
const start = () => {
    const plugin = livePlugin();

    const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
    const why = (e: unknown) => (e as Error)?.message ?? String(e);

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
    let saved: Mine | undefined;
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

    // What the account already says of itself is WATCHED (plugin-live.ts): handed over now, and whenever it changes.
    watchMine((item) => {
        // (What the network has not confirmed is this page's own Save: it is leaving then.)
        if (!item.data || item.pending) return;
        saved = item.data;
        // (What the person already typed is theirs.)
        if (!name.value) name.value = saved.displayName;
        if (!bio.value) bio.value = saved.bio;
        if (saved.picture && !chosen) showPicture(pictureAddress(saved.picture, saved.pictureBlock));
    });

    // ----------------------------------------------------------- the picture
    //
    // What the person chose is drawn small and square here (picture-file.ts).
    // Nothing is sent until Save, and what is sent then is the picture's bytes.

    /** The picture chosen and not yet saved. */
    let chosen: PictureBytes | undefined;
    /** The address the chosen picture is shown from, made of its bytes. */
    let chosenUrl = "";

    $<HTMLInputElement>("file").addEventListener("change", (event) => {
        const file = (event.target as HTMLInputElement).files?.[0];
        if (!file) return;
        shrink(file).then(
            (picture) => {
                chosen = picture;
                if (chosenUrl) URL.revokeObjectURL(chosenUrl);
                chosenUrl = URL.createObjectURL(new Blob([picture.image as BlobPart], { type: picture.contentType }));
                showPicture(chosenUrl);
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
        const changed = !saved || words.display_name !== saved.displayName || words.bio !== saved.bio;
        // (Nothing entered: Save is Not now.)
        if (!chosen && (!changed || (!words.display_name && !words.bio && !saved?.displayName && !saved?.bio))) return void done();
        saving = true;
        drawWho(plugin.state());
        say("Saving…");
        void (async () => {
            try {
                if (chosen) {
                    await plugin.call("set_picture", { image: chosen.image, content_type: chosen.contentType });
                    chosen = undefined;
                }
                // (The service shows a picture only with a profile: the profile is set with it, whatever it says.)
                if (changed) await plugin.call("save", { profile: words, provider: null });
                await done();
            } catch (e) {
                saving = false;
                drawWho(plugin.state());
                const proposed = proposedWords(e);
                say(proposed ?? `Not saved: ${why(e)}`, !proposed);
            }
        })();
    });
    $("skip").addEventListener("click", () => void done());

    // --------------------------------------------------------------- wiring

    plugin.onState(drawWho);
};

if (!onlyInHome()) start();
