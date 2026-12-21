// Key notes: the page of each demonstration app. Everything it shows is what the app's client plugin answered.
import { account, clientPlugin, onlyInHome, ownsTab } from "/common/common-lib.js";

// KEY NOTES IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one
// hand-over every app makes): at the top of its tab this page hands the tab to Home, open at the same place, and
// does nothing else: no plugin is made, nothing is drawn, nobody is asked.
const start = () => {
    // (Inside the dock the page acts as the dock's account, through the dock's one supervisor.)
    if (!ownsTab()) void account.ready;
    const plugin = clientPlugin();
    const $ = (id) => document.getElementById(id);
    const say = (id, text) => void ($(id).textContent = text);
    const why = (e) => String(e?.message ?? e);
    const STATE = { 1: "has a key", 2: "has published no key: nothing can be sealed to it", 3: "is not an account", 4: "has a key that changed since you last wrote to them: open your account's panel to review it; nothing was sealed" };
    // What the host answered when this app asked for the key to be published (it rides your next transaction here).
    const PUBLISHED = { 0: "published", 1: "goes with the next note you send", 2: "another passkey's key is published: see your account's panel", 3: "published as another kind", 4: "your vault could not say it on this device", 5: "you removed it: see your account's panel", 255: "this client does not publish keys" };
    const KIND = { 0: "their first-contact key (they have not published a key in this app yet)", 1: "their own key in this app", 2: "their own extended key in this app" };
    // What rode in the note beside the text, for the key directory (this app does not read either).
    const CARRIED = { 0: "", 1: " With it: an ask for their own key in this app.", 2: " With it: your answer to their ask.", 3: " With it: an ask for their own key in this app, and your answer to theirs." };

    const showMine = async () => {
        try {
            const mine = await plugin.call("mine", {});
            say("title", `Key notes: ${mine.app}`);
            say("mine", mine.state === 1 ? `Your key in ${mine.app}: ${mine.key} (${PUBLISHED[mine.published] ?? "not known"})` : "Your vault did not say your key in this app on this device.");
            document.body.dataset.app = mine.app;
            document.body.dataset.key = mine.key ?? "";
            document.body.dataset.published = String(mine.published);
            document.body.dataset.state = String(mine.state);
        } catch (e) {
            say("mine", `Your key could not be read: ${why(e)}`);
        }
    };

    const seal = async (method) => {
        say("sent", "Sealing…");
        $("sealed").value = "";
        try {
            const to = $("to").value.trim();
            const out = await plugin.call(method, { to, text: $("text").value });
            if (out.state !== 1) return say("sent", `Not sealed: ${to} ${STATE[out.state] ?? "has no key"}.`);
            $("sealed").value = out.sealed;
            document.body.dataset.sealedKind = String(out.kind);
            document.body.dataset.carried = String(out.carried ?? 0);
            say("sent", (method === "send" ? `Sealed to ${KIND[out.kind] ?? "their key"}, and sent.` : `Sealed to ${KIND[out.kind] ?? "their key"}.`) + (CARRIED[out.carried] ?? ""));
        } catch (e) {
            say("sent", `Failed: ${why(e)}`);
        }
    };
    $("send").addEventListener("submit", (event) => (event.preventDefault(), void seal("send")));
    $("seal-button").addEventListener("click", () => void seal("seal_for"));

    $("read").addEventListener("click", async () => {
        say("inbox-status", "Reading…");
        $("inbox").replaceChildren();
        try {
            const notes = await plugin.call("inbox", {});
            for (const note of notes) {
                const item = document.createElement("li");
                item.dataset.n = String(note.n);
                item.dataset.from = note.from;
                item.dataset.sealed = note.sealed;
                item.className = note.opened ? "opened" : "problem";
                item.textContent = note.opened ? `${note.from}: ${note.text}` : `${note.from}: (not opened: ${note.problem})`;
                $("inbox").append(item);
            }
            say("inbox-status", `${notes.length} note${notes.length === 1 ? "" : "s"}.`);
        } catch (e) {
            say("inbox-status", `Failed: ${why(e)}`);
        }
    });

    $("open").addEventListener("submit", async (event) => {
        event.preventDefault();
        say("opened", "Opening…");
        try {
            const from = $("from").value.trim();
            const sealed = $("given").value.trim();
            say("opened", `Opened: ${from ? await plugin.call("open_from", { from, sealed }) : await plugin.call("open_given", { sealed })}`);
        } catch (e) {
            say("opened", `Not opened: ${why(e)}`);
        }
    });

    $("sign").addEventListener("submit", async (event) => {
        event.preventDefault();
        say("signed", "Signing…");
        try {
            $("signature").value = await plugin.call("sign", { text: $("sign-text").value });
            say("signed", "Signed with your key in this app.");
        } catch (e) {
            say("signed", `Not signed: ${why(e)}`);
        }
    });
    $("verify").addEventListener("click", async () => {
        say("signed", "Checking…");
        try {
            const ok = await plugin.call("verify", { account: $("by").value.trim(), text: $("sign-text").value, signature: $("signature").value.trim() });
            say("signed", ok ? `Yes: ${$("by").value.trim()} signed this in this app.` : "No: that is not their signature of this text in this app.");
        } catch (e) {
            say("signed", `Not checked: ${why(e)}`);
        }
    });

    plugin.onState((state) => {
        say("who", state.user ? `Signed in as ${state.user}.` : state.status === "starting" ? "Starting…" : "Nobody is signed in.");
        document.body.dataset.user = state.user ?? "";
        document.body.dataset.status = state.status ?? "";
        if (state.user && state.status === "live") void showMine();
    });
};

if (!onlyInHome()) start();
