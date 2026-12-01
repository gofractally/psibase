// The vault's own page: make, unlock, lock, back up or restore one
// account's vault; show a recovery phrase an app asked to have shown; take
// one in that an app asked for.
//
//   /?account=<name>&return=<url on this network>
//   /?account=<name>&export=<ticket>&return=<url>     (tickets are made through Supervisor)
//   /?account=<name>&import=<ticket>&return=<url>
//
// The account is named by whoever sent the visitor here. It does not have
// to be proven: a vault is a secret of this browser's own making, and
// making one under a name gives nothing of anyone else's.
import { accountNumber } from "./derive";
import { Cancelled } from "./passkey";
import {
    type State,
    backupFile,
    createVault,
    destroyErasable,
    importPhrase,
    lockVault,
    phraseByPasskey,
    replacePasskey,
    restoreVault,
    rootHost,
    stateOf,
    unlockVault,
} from "./session";
import { type Ticket, takeTicket } from "./store";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const query = new URLSearchParams(location.search);
const account = query.get("account") ?? "";

/** Only back into this network: never a way to send someone elsewhere. */
const returnTo = (() => {
    const to = query.get("return");
    if (!to) return undefined;
    try {
        const url = new URL(to);
        const root = rootHost();
        const inNetwork = url.host === root || url.host.endsWith("." + root);
        return url.protocol === location.protocol && inNetwork ? url.href : undefined;
    } catch {
        return undefined;
    }
})();

const say = (id: string, text: string) => {
    const el = $(id);
    el.textContent = text;
    el.hidden = !text;
};

const WORDS: Record<State, { state: string; lede: string; act: string }> = {
    none: {
        state: "No vault yet",
        lede: "Make a vault for this account. You will be asked to create a passkey; it is what unlocks the vault from now on.",
        act: "Create vault",
    },
    locked: {
        state: "Locked",
        lede: "Use this vault's passkey to unlock it. Apps you use can then ask it for signatures until it locks again.",
        act: "Unlock with passkey",
    },
    unlocked: {
        state: "Unlocked",
        lede: "Apps you use on this browser can ask this vault for signatures with their own keys. It locks by itself after 12 hours.",
        act: "",
    },
};

/** What the page is showing besides the vault's state. */
let panel: "none" | "backup" | "restore" | "phrase" = "none";
/** A request to show a phrase, or to take one in, read once from its ticket. */
let asked: Ticket | undefined;
const showing = () => asked?.kind === "export";
const taking = () => asked?.kind === "import";
const destroying = () => asked?.kind === "destroy";

const render = async () => {
    $("host").textContent = location.hostname;
    if (accountNumber(account) === 0n) {
        say("who", "");
        say("lede", "This page is opened by an app, for the account you are signed in as. Open it from the app.");
        return;
    }
    $("who").replaceChildren(
        "for the account ",
        Object.assign(document.createElement("b"), { textContent: account }),
    );
    const state = await stateOf(account);
    const words = WORDS[state];
    $("state").hidden = false;
    $("state").dataset.state = state;
    $("state-text").textContent = words.state;
    document.title = `Vault · ${words.state}`;

    $("backup").hidden = panel !== "backup";
    $("restore").hidden = panel !== "restore";
    $("phrase").hidden = panel !== "phrase";
    $("import").hidden = !(taking() && state !== "none");
    const plain = panel === "none";
    $("show-backup").hidden = !(plain && state !== "none" && !asked);
    $("show-restore").hidden = !(plain && state === "none");
    $("replace-passkey").hidden = !(plain && state !== "none" && !asked);
    $("lock").hidden = !(plain && state === "unlocked" && !asked);

    if (asked && destroying() && state !== "none") {
        $("title").textContent = "Destroy keys";
        say(
            "lede",
            `${asked.service} asks to destroy its keys "${asked.seed}". Everything they protect is lost for good in this vault. A backup file saved before now still holds them. You will be asked for your passkey.`,
        );
        say("act", "Destroy these keys");
    } else if (taking() && state !== "none") {
        $("title").textContent = "Bring in a recovery phrase";
        say(
            "lede",
            `${asked!.service} asks to use keys you already have. Enter their recovery phrase below. It is kept in this vault; ${asked!.service} does not receive it. You will be asked for your passkey.`,
        );
        say("act", "");
    } else if (asked && showing() && state !== "none" && panel !== "phrase") {
        // An app asked, through Supervisor, that one of its phrases be shown.
        $("title").textContent = "Show a recovery phrase";
        say(
            "lede",
            `${asked.service} asks to show you the recovery phrase of its keys "${asked.seed}". It is shown on this page only; ${asked.service} does not receive it. You will be asked for your passkey.`,
        );
        say("act", "Show the phrase");
    } else if (panel === "phrase") {
        $("title").textContent = "Recovery phrase";
        say("lede", `The 24 words of ${asked?.service ?? "the app"}'s keys "${asked?.seed ?? ""}", in order. They restore those keys anywhere a standard 24-word phrase is accepted.`);
        say("act", "");
    } else {
        $("title").textContent = "Vault";
        say("lede", plain ? words.lede : "");
        say("act", plain ? words.act : "");
    }

    const back = $<HTMLAnchorElement>("back");
    back.hidden = !returnTo || panel === "phrase";
    if (returnTo) {
        back.href = returnTo;
        back.textContent = state === "unlocked" && !asked ? `Continue to ${new URL(returnTo).hostname}` : "Back";
    }
};

const busy = (on: boolean) => {
    for (const el of document.querySelectorAll<HTMLButtonElement>("button")) el.disabled = on;
};

/** Runs one action, with its failure said in words and a cancelled passkey said in none. */
const run = async (action: () => Promise<void>) => {
    say("notice", "");
    busy(true);
    try {
        await action();
    } catch (e) {
        // A closed passkey dialog and a device that would not make or use
        // one look the same to a page; either way nothing was changed.
        say(
            "notice",
            e instanceof Cancelled
                ? "No passkey was used, so nothing was changed. If your device refused, it may be unable to hold another passkey."
                : e instanceof Error
                  ? e.message
                  : String(e),
        );
    } finally {
        busy(false);
    }
    await render();
};

$("act").addEventListener("click", () =>
    run(async () => {
        const state = await stateOf(account);
        if (asked && destroying() && state !== "none") {
            await destroyErasable(account, asked.service, asked.seed);
            asked = undefined;
            if (returnTo) location.replace(returnTo);
            return;
        }
        if (asked && showing() && state !== "none") {
            const phrase = await phraseByPasskey(account, asked.service, asked.seed);
            $("words").replaceChildren(
                ...phrase.split(" ").map((word) => Object.assign(document.createElement("li"), { textContent: word })),
            );
            panel = "phrase";
            return;
        }
        if (state === "none")
            await createVault(account, () => say("lede", "One more touch: confirm with the passkey you just made."));
        else await unlockVault(account);
        if (returnTo && !asked) location.replace(returnTo);
    }),
);

$("phrase-hide").addEventListener("click", () => {
    $("words").replaceChildren();
    asked = undefined;
    panel = "none";
    if (returnTo) location.replace(returnTo);
    else void render();
});

$("import").addEventListener("submit", (event) => {
    event.preventDefault();
    void run(async () => {
        const words = $<HTMLTextAreaElement>("import-words");
        await importPhrase(account, asked!.service, asked!.seed, words.value);
        words.value = "";
        asked = undefined;
        if (returnTo) location.replace(returnTo);
    });
});

$("lock").addEventListener("click", () => run(() => lockVault(account)));

$("replace-passkey").addEventListener("click", () =>
    run(async () => {
        await replacePasskey(account, (stage) => say("lede", stage));
        say("notice", "");
    }),
);

$("show-backup").addEventListener("click", () => {
    panel = "backup";
    void render();
});
$("backup-cancel").addEventListener("click", () => {
    panel = "none";
    $<HTMLFormElement>("backup").reset();
    void render();
});
$("backup").addEventListener("submit", (event) => {
    event.preventDefault();
    void run(async () => {
        const password = $<HTMLInputElement>("backup-pass").value;
        if (password !== $<HTMLInputElement>("backup-pass2").value)
            throw new Error("The two passwords are not the same.");
        const text = await backupFile(account, password);
        // Saved by the browser's own download; the page keeps nothing.
        const url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
        const link = Object.assign(document.createElement("a"), {
            href: url,
            download: `${account}-vault-backup.json`,
        });
        link.click();
        URL.revokeObjectURL(url);
        $<HTMLFormElement>("backup").reset();
        panel = "none";
    });
});

$("show-restore").addEventListener("click", () => {
    panel = "restore";
    void render();
});
$("restore-cancel").addEventListener("click", () => {
    panel = "none";
    $<HTMLFormElement>("restore").reset();
    void render();
});
$("restore").addEventListener("submit", (event) => {
    event.preventDefault();
    void run(async () => {
        const file = $<HTMLInputElement>("restore-file").files?.[0];
        if (!file) throw new Error("Choose the backup file.");
        if (file.size > 16384) throw new Error("That is not a vault backup file.");
        await restoreVault(account, await file.text(), $<HTMLInputElement>("restore-pass").value, () =>
            say("lede", "One more touch: confirm with the passkey you just made."),
        );
        $<HTMLFormElement>("restore").reset();
        panel = "none";
        if (returnTo) location.replace(returnTo);
    });
});

const start = async () => {
    const kind = query.has("import") ? "import" : query.has("destroy") ? "destroy" : "export";
    const ticket = query.get(kind);
    if (ticket) {
        const found = await takeTicket(ticket);
        // A ticket for another account or of the other kind, or one that
        // has run out, does nothing.
        if (found && found.account === account && found.kind === kind) asked = found;
        else say("notice", "That request has run out. Ask again from the app.");
    }
    await render();
};

void start().catch((e) => say("notice", e instanceof Error ? e.message : String(e)));
