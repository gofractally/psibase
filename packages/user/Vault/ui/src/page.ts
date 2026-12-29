// The vault's own page: see, lock, back up or restore one account's vault,
// or open a locked one with its backup file;
// show a recovery phrase, take one in, or destroy keys, when an app asked.
//
//   /?account=<name>&return=<url on this network>
//   /?account=<name>&export=<ticket>&return=<url>     (tickets are made through Supervisor)
//   /?account=<name>&import=<ticket>&return=<url>
//   /?account=<name>&destroy=<ticket>&return=<url>
//
// The vault has no passkey of its own: it is opened by the account's
// passkey, which is used on the vault's passkey page (passkey/page.ts).
// Where this page needs the passkey it sends the visitor there and is come
// back to
// (`go` names what to carry on with).
import { noteGo, takeGo } from "./go-mark";
import { accountNumber } from "./derive";
import {
    NeedsPasskey,
    type State,
    backupFile,
    destroyErasable,
    importPhrase,
    isProved,
    lockVault,
    ownStateOf,
    phraseByPasskey,
    restoreVault,
    rootHost,
} from "./session";
import { raiseEpoch } from "./enter/epoch";
import { checked, isSigned, peek } from "./enter/ticket";
import { idOf } from "./session";
import { ownPageStarts } from "./own-page";
import { backupFileWords, vaultPageWords } from "./opened-with-words";
import { type Ticket, dropTicket, getRecord, hasCheck, load, markOwnPage, opensByKey, readTicket } from "./store";

void markOwnPage();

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

/**
 * To the sign-in page for the account's passkey, and back. `fresh`: the
 * passkey is asked for whatever the vault's state, for one action here.
 */
const toPasskey = (back: string, fresh: boolean) => {
    const params = new URLSearchParams({ do: "vault", account, return: back });
    if (fresh) params.set("fresh", "1");
    location.assign(`/passkey.html?${params}`);
};

/** This page again, to carry on with `go` once the passkey has been used. */
const hereWith = (go: string) => {
    const url = new URL(location.href);
    url.searchParams.set("go", go);
    // (Noted where only this origin writes: the address alone carries nothing on, and by an address alone no use of
    // the passkey counts for what this page does next. The note says where the visitor comes back to. go-mark.ts.)
    noteGo(window.sessionStorage, go, account, ticketId, url.href);
    return url.href;
};

const WORDS: Record<State, { state: string; lede: string; act: string }> = {
    none: {
        state: "No vault yet",
        lede: "This account's vault is made with its passkey, the one you sign in with. It holds the keys apps use for you.",
        act: "Continue with your passkey",
    },
    // (Its lede and its button say what opens this vault, a passkey or the account's secret key: `said`, below.)
    locked: { state: "Locked", lede: "", act: "" },
    unlocked: {
        state: "Unlocked",
        lede: "Apps you use on this browser can ask this vault for signatures with their own keys. It stays unlocked until you lock it or sign out.",
        act: "",
    },
};

/** This account's vault as its record is kept here now; none where there is no vault. */
const recordHere = async () => load(await idOf(account));
/** The page's words for this account's vault, by what its record says opens it (store.ts `opensByKey`). */
const wordsHere = async () => vaultPageWords(opensByKey(await recordHere()));

/** What the page is showing besides the vault's state. */
let panel: "none" | "backup" | "restore" | "phrase" | "import" = "none";
/** A request to show a phrase, take one in or destroy keys, from its ticket. */
let asked: Ticket | undefined;
let ticketId = "";
const showing = () => asked?.kind === "export";
const taking = () => asked?.kind === "import";
const destroying = () => asked?.kind === "destroy";
const finished = async () => {
    if (ticketId && !isSigned(ticketId)) await dropTicket(ticketId);
    asked = undefined;
};

const render = async () => {
    $("host").textContent = location.hostname;
    $("brand-host").textContent = location.hostname;
    if (accountNumber(account) === 0n) {
        say("who", "");
        say("lede", "This page is opened by an app, for the account you are signed in as. Open it from the app.");
        return;
    }
    $("who").replaceChildren(
        "for the account ",
        Object.assign(document.createElement("b"), { textContent: account }),
    );
    // THE PAGE SAYS OF THE VAULT WHAT AN APP IS TOLD OF IT (session.ts `ownStateOf`): a vault that carries the mark of a
    // new account's making is nobody's yet, and is drawn, open or locked, as where the name has no vault.
    const state = await ownStateOf(account);
    const kept = await recordHere();
    // (And nothing is said from a record that carries the mark: the words below are those of the account's own vault,
    // or of none.)
    const record = state === "none" ? undefined : kept;
    // WHAT OPENS THIS VAULT, as its record keeps it: where the account's secret key opened it last, the page says
    // "secret key" wherever it would say "passkey" (opened-with-words.ts; gofractally/psibase#3314).
    const said = vaultPageWords(opensByKey(record));
    const words = state === "locked" ? { ...WORDS.locked, ...said.locked } : WORDS[state];
    // (The page's file has no words for this note: it is set here before its form is ever shown.)
    $("backup-note").textContent = said.backupNote;
    // THE FORM A BACKUP FILE IS GIVEN ON says what the file does here: it opens the vault that is kept in this
    // browser, or brings one back where there is none (opened-with-words.ts `fileForm`). The page's file has no words
    // for the note and the button: they are set here before the form is ever shown.
    const fileForm = said.fileForm(state !== "none");
    $("restore-note").textContent = fileForm.note;
    $("restore-act").textContent = fileForm.act;
    // (The page's file has these two too, as they are said of a passkey: the list is on the screen before this script
    // has run. A test holds each equal to the file's.)
    $("opened-with").textContent = said.openedWith;
    $("lost").textContent = said.lost;
    $("state").hidden = false;
    $("state").dataset.state = state;
    $("state-text").textContent = words.state;
    document.title = `Vault · ${words.state}`;

    $("backup").hidden = panel !== "backup";
    $("restore").hidden = panel !== "restore";
    $("phrase").hidden = panel !== "phrase";
    $("import").hidden = panel !== "import";
    const plain = panel === "none";
    $("show-backup").hidden = !(plain && state !== "none" && !asked);
    // A VAULT IS BROUGHT BACK FROM ITS BACKUP FILE ONLY WHERE NO RECORD IS KEPT under the name: where one is kept, with
    // the mark too, the form takes a file only as that record's own (session.ts `restoreVault`), and brings none back.
    $("show-restore").hidden = !(plain && state === "none" && !kept);
    // A LOCKED VAULT IS OPENED WITH ITS BACKUP FILE (gofractally/psibase#3461), where no passkey at hand opens it. The
    // button has words, and so is there, only where the record has what a file is checked against: what the form
    // would refuse is not offered (opened-with-words.ts `openWithFile`). Not while an app's request is on the page.
    say("show-open", plain && state === "locked" && !asked ? said.openWithFile(hasCheck(record)) : "");
    $("lock").hidden = !(plain && state === "unlocked" && !asked);

    if (asked && state !== "none" && plain) {
        const what = destroying()
            ? {
                  title: "Destroy keys",
                  lede: said.destroy(asked.service, asked.seed),
                  act: "Destroy these keys",
              }
            : taking()
              ? {
                    title: "Bring in a recovery phrase",
                    lede: said.take(asked.service),
                    act: said.takeAct,
                }
              : {
                    title: "Show a recovery phrase",
                    lede: said.show(asked.service, asked.seed),
                    act: "Show the phrase",
                };
        $("title").textContent = what.title;
        say("lede", what.lede);
        say("act", what.act);
    } else if (panel === "phrase") {
        $("title").textContent = "Recovery phrase";
        say("lede", `The 24 words of ${asked?.service ?? "the app"}'s keys "${asked?.seed ?? ""}", in order. They restore those keys anywhere a standard 24-word phrase is accepted.`);
        say("act", "");
    } else if (panel === "import") {
        $("title").textContent = "Bring in a recovery phrase";
        say("lede", `Enter the recovery phrase of the keys ${asked?.service ?? "the app"} is to use.`);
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

/**
 * Runs one action. If it needs the passkey first, the visitor goes to use
 * it and comes back to `go`; a failure is said in words.
 */
const run = async (go: string, action: () => Promise<void>) => {
    say("notice", "");
    busy(true);
    try {
        await action();
    } catch (e) {
        if (e instanceof NeedsPasskey) {
            toPasskey(hereWith(go), true);
            return;
        }
        say("notice", e instanceof Error ? e.message : String(e));
    } finally {
        busy(false);
    }
    await render();
};

/** Shows `panel` once the passkey has just been used; otherwise goes to use it. */
const openPanel = async (which: "backup" | "import") => {
    if (!(await isProved(account))) return toPasskey(hereWith(which), true);
    panel = which;
    await render();
};

const act = () =>
    run(showing() ? "show" : "destroy", async () => {
        // (As the page is drawn, `render`: a request is carried on only at the account's own vault.)
        const state = await ownStateOf(account);
        if (asked && destroying() && state !== "none") {
            await destroyErasable(account, asked.service, asked.seed);
            // (Destroying keys always raises the epoch: a copy of what was destroyed must stop standing wherever it is.)
            raiseEpoch(account);
            await finished();
            if (returnTo) location.replace(returnTo);
            return;
        }
        if (asked && taking() && state !== "none") return openPanel("import");
        if (asked && showing() && state !== "none") {
            const phrase = await phraseByPasskey(account, asked.service, asked.seed);
            $("words").replaceChildren(
                ...phrase.split(" ").map((word) => Object.assign(document.createElement("li"), { textContent: word })),
            );
            panel = "phrase";
            return;
        }
        // No vault, or a locked one: the account's passkey makes or opens
        // it, and the visitor goes on to where they were headed.
        toPasskey(returnTo && !asked ? returnTo : location.href, false);
    });

$("act").addEventListener("click", () => void act());

$("phrase-hide").addEventListener("click", async () => {
    $("words").replaceChildren();
    await finished();
    panel = "none";
    if (returnTo) location.replace(returnTo);
    else void render();
});

$("import").addEventListener("submit", (event) => {
    event.preventDefault();
    void run("import", async () => {
        const words = $<HTMLTextAreaElement>("import-words");
        await importPhrase(account, asked!.service, asked!.seed, words.value);
        copiesAreStale();
        words.value = "";
        await finished();
        panel = "none";
        if (returnTo) location.replace(returnTo);
    });
});

$("lock").addEventListener("click", () =>
    run("", async () => {
        await lockVault(account);
        // Locked by its holder: the copies of the account's keys that the
        // vault's frames keep under apps' pages, where a browser keeps them
        // apart, stop standing too (enter/epoch.ts). Each app's pages are
        // given new ones on the way back in, once the passkey has unlocked
        // the vault again.
        raiseEpoch(account);
    }),
);

$("show-backup").addEventListener("click", () => void openPanel("backup"));
$("backup-cancel").addEventListener("click", () => {
    panel = "none";
    $<HTMLFormElement>("backup").reset();
    void render();
});
$("backup").addEventListener("submit", (event) => {
    event.preventDefault();
    void run("backup", async () => {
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

// (One form for a backup file, from either button: where no vault is kept here, and where the one that is kept is
// locked. What the form then says and does follows the vault's state: `render`, session.ts `restoreVault`.)
for (const id of ["show-restore", "show-open"])
    $(id).addEventListener("click", () => {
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
    void run("", async () => {
        const file = $<HTMLInputElement>("restore-file").files?.[0];
        if (!file) throw new Error(backupFileWords.choose);
        if (file.size > 65536) throw new Error(backupFileWords.notAFile);
        await restoreVault(account, await file.text(), $<HTMLInputElement>("restore-pass").value);
        $<HTMLFormElement>("restore").reset();
        // Read and held; the account's passkey now makes it this browser's, or, where a vault is kept here, is given
        // its wrapper of that vault.
        toPasskey(returnTo ?? location.origin + location.pathname + `?account=${account}`, false);
    });
});

/**
 * A request that came as arguments of this visit, from the vault's frame
 * under an app's pages where it does not share this page's storage
 * (enter/ticket.ts): good only if it checks under the secret this page put
 * in that app's grant for the account.
 */
const readSigned = async (ticket: string): Promise<Ticket | undefined> => {
    const says = peek(ticket);
    if (!says) return undefined;
    const vault = await idOf(says.account);
    const partition = await getRecord<{ id: string; secret: Uint8Array }>(`partition:${vault.slice(0, vault.indexOf(":"))}:${says.account}:${says.service}`);
    if (!partition) return undefined;
    const asks = await checked(partition.secret, ticket);
    return asks ? { id: ticket, vault, until: Date.now() + 5 * 60 * 1000, ...asks } : undefined;
};
/**
 * What an app keeps in the vault changed (a phrase was brought in, a
 * sub-seed destroyed) at the asking of a frame that keeps a copy of it
 * apart: the copies no longer stand. The account's epoch is raised, so
 * every grant made before now is dropped where it is next used and the
 * app's pages are given a new one on the way back in.
 */
const copiesAreStale = () => {
    if (isSigned(ticketId)) raiseEpoch(account);
};

const start = async () => {
    // (No key of an account that left since it was kept, before this page reads what is kept here: own-page.ts.)
    await ownPageStarts();
    const kind = query.has("import") ? "import" : query.has("destroy") ? "destroy" : "export";
    ticketId = query.get(kind) ?? "";
    if (ticketId) {
        const found = isSigned(ticketId) ? await readSigned(ticketId) : await readTicket(ticketId);
        // A ticket for another account or of the other kind, or one that
        // has run out, does nothing.
        if (found && found.account === account && found.kind === kind) asked = found;
        else say("notice", "That request has run out. Ask again from the app.");
    }
    // Back from the passkey: carry on with what was being done.
    const go = query.get("go");
    if (go) {
        const url = new URL(location.href);
        url.searchParams.delete("go");
        history.replaceState(null, "", url);
    }
    // ONLY WHAT THIS PAGE WAS DOING when it sent the visitor to their passkey (go-mark.ts): `go` in an address that
    // anybody wrote carries nothing on.
    const meant = !!go && takeGo(window.sessionStorage, go, account, ticketId);
    if (meant && (go === "backup" || (go === "import" && taking()))) {
        if (await isProved(account)) panel = go;
    }
    await render();
    if (meant && go === "show" && showing()) await act();
    // DESTROYING KEYS IS NEVER DONE BY ITSELF: back from the passkey, the visitor presses for it once more, here.
    if (meant && go === "destroy" && destroying()) say("notice", (await wordsHere()).destroyAgain);
};

void start().catch((e) => say("notice", e instanceof Error ? e.message : String(e)));
