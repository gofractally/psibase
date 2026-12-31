// Accounts: choosing one, getting one back.
//
// An account is not made here: it is signed up for through a sign-in
// provider (signup.ts: provider, username, passkey), from the first screen
// or from the accounts' own button for it. In particular no account is
// made here from one the visitor already has. This step is for
// someone who has a passkey's session:
//
//   - choosing which of their accounts an app is entered as;
//   - recovering an account through its recovery partner, and bringing one
//     in with its key file.
//
// A new account's active key then goes into the supervisor's key store.
import { noteTakeover, reloginParams } from "./switch-sent";
import { type RowDoors, chooserOther, chooserRow, pressRow } from "./chooser-row";
import { enterParams } from "./enter";
import { IMPORT_WORDS, quietField } from "./name-fields";
import { inUseWords, keyOfferWords } from "./not-its-key";
import { takeSent } from "./switch-sent";
import { handoverKeys, lastHandle, personChose, unlockedByHandle } from "./passkey";
import { clearGuestSession, rootHost } from "../guest-session";
import { signupFailed } from "./failed";
import { RECOVER, SHOW_KEYS, carriedPress, carryOf, handedWords, idLine, keysBlock, provenBlock, standingOf } from "./handed-keys";
import { type HandoverRequest, askedNow, forgetRequest, handoverWords, heldForKeys, keptRequest, returnNow, takeChosen } from "./handover-request";
import { publicKeyPem, sha256Hex } from "./key-format";
import {
    ANY_NAME_RULE,
    NAME_RULE,
    type PageContext,
    SAY_ONCE_KEY,
    pushPreparedToBlock,
    setLinks,
} from "./context";
import {
    type ChainRecord,
    accountFor,
    accountsAsDrawn,
    adoptFor,
    adoptFromVault,
    connectedAccounts,
    accountExists,
    fetchRecord,
    keysFor,
    dropFromDevice,
    heldAccounts,
    inHere,
    loadDevice,
    recheckDevice,
    noteCredential,
    rememberOnDevice,
    sameAccount,
    sameKey,
    setCurrent,
    signingKeyOffer,
} from "./device";
import { derHex, parsePrivateKey, signWith } from "./imported-key";
import { pushSignedToBlock } from "./owner-tx";
import { OutOfTime, sendPrepared } from "./prepared";
import {
    type AccountKeys,
    type Unlocked,
    accountKeys,
    openVault,
} from "./passkey";

interface LinkInfo {
    provider: string;
    handle: string;
    account?: string | null;
    pending?: string | null;
}

interface Status {
    open: boolean;
    providers: { name: string; label: string }[];
    guest: string;
    link?: LinkInfo | null;
    accounts?: string[];
    inviter?: string | null;
    recovery?: { account: string; valid_seconds: number } | null;
}

const SECRET_KEY = "psibase.sign-in.provider-secret";

type Intent = "" | "recover" | "import";

export const runAccountStep = async (ctx: PageContext) => {
    const { $, session, net } = ctx;
    const signup = net.siblingOrigin("x-signup");
    const transact = net.siblingOrigin("transact");
    const params = new URLSearchParams(window.location.search);
    const intent = (params.get("intent") ?? "") as Intent;
    // (Only a name: what an address says here is shown on the page and put in its form, in the network's voice.)
    const named = params.get("account") ?? "";
    const subject = ANY_NAME_RULE.test(named) ? named : "";
    const api = async <T>(path: string, body?: unknown): Promise<T> => {
        const res = await fetch(signup + path, {
            method: body === undefined ? "GET" : "POST",
            headers: {
                Authorization: `Bearer ${session.token}`,
                ...(body === undefined ? {} : { "Content-Type": "application/json" }),
            },
            body: body === undefined ? undefined : JSON.stringify(body),
        }).catch(() => {
            throw new Error("Could not reach the network. Try again.");
        });
        const text = await res.text();
        let parsed: unknown;
        try {
            parsed = text ? JSON.parse(text) : {};
        } catch {
            parsed = {};
        }
        if (!res.ok) {
            throw new Error(signupFailed(res.status, text));
        }
        return parsed as T;
    };

    const notice = (message?: string) => {
        const node = $("acct-notice");
        node.hidden = !message;
        node.textContent = message ?? "";
    };
    const report = (e: unknown) => {
        if (!ctx.isCancelled(e)) notice(e instanceof Error ? e.message : undefined);
    };

    // The progress strip belongs to creating an account; someone who
    // already has one is not partway through anything.
    const steps = (current: 2 | 3 | "none") => {
        const strip = $("acct-step-1").parentElement as HTMLElement;
        strip.hidden = current === "none";
        if (current === "none") return;
        for (const n of [1, 2, 3]) {
            const node = $(`acct-step-${n}`);
            node.classList.toggle("si-done", n < current);
            node.classList.toggle("si-current", n === current);
        }
    };

    /** Clears the view to its title and text; each view then adds its parts. */
    const frame = (title: string, lede: string, step: 2 | 3 | "none" = "none") => {
        steps(step);
        $("acct-title").textContent = title;
        $("acct-lede").textContent = lede;
        for (const id of ["acct-providers", "acct-name-form", "acct-list", "acct-other", "acct-more"]) {
            $(id).hidden = true;
        }
        ctx.show("account");
    };

    // Nobody goes on to an app without an account; the way out of this page
    // is the network's front page.
    const guestLink = {
        label: "Not now",
        run: () => window.location.assign(`${window.location.protocol}//${rootHost()}/`),
    };
    const backLink = { label: "Back", run: () => ctx.go("account") };
    const links = (...items: { label: string; run: () => void }[]) =>
        setLinks($("acct-below"), items);

    // -------------------------------------------------------- chooser

    // Which account to use on this app: one the browser lists, one that
    // exists and is not listed (logged in to by its name), or a new one
    // through the sign-in provider. Nothing here makes an account from one
    // the visitor already has.
    /** The person pressed the chooser's "Other options": its log-in rows ask for the secret key (chooser-row.ts). This page load's; not kept. */
    let otherWay = false;
    /**
     * WHERE A PRESS OF A ROW GOES (chooser-row.ts `pressRow`): into the app as the account; to the account's log-in on
     * the first screen, with its passkey or its secret key; or, for an account whose key was brought in from a key
     * file, to the form for one, with its name filled in (gofractally/psibase#3409): such an account has no passkey
     * to log in with, and nothing is asked for by itself.
     */
    const rowDoors: RowDoors = {
        enter: (name) => void enter(name, true),
        logIn: (name, other) => void ctx.logIn(name, other),
        keyFile: (name) => showImport(false, name),
    };
    const showChooser = () => {
        const device = loadDevice();
        const single = device.accounts.length === 1;
        frame(
            single ? `Continue to ${ctx.app}` : "Choose an account",
            `${ctx.app}.${ctx.rootName} will see the account you choose here, and no other.`,
        );
        const list = $("acct-list");
        list.textContent = "";
        // (EACH AS ONE SIGNED OUT WHERE THE RECORD'S MARK OR THE NOTE OF ITS SIGN-OUT SAYS SO: device.ts
        // `accountsAsDrawn`. The row and the small link below are drawn by the same accounts.)
        const accounts = accountsAsDrawn();
        const ordered = [...accounts].sort(
            (a, b) => Number(b.name === device.current) - Number(a.name === device.current),
        );
        ordered.forEach((account, i) => {
            const button = document.createElement("button");
            button.type = "button";
            button.className = i === 0 ? "si-btn si-primary" : "si-btn si-provider";
            // (An account the person signed out of the dock as: "Log in as <name>", and the press is its passkey.)
            const row = chooserRow(account, otherWay);
            button.textContent = row.label;
            button.dataset.how = row.how;
            button.addEventListener("click", () => pressRow(row, account.name, rowDoors));
            list.append(button);
        });
        // An account that exists and is not listed here (it was made on
        // another device, or signed out of this browser): its name is
        // typed and its passkey signs in, on the first screen's own form
        // (main.ts `logInScreen`). After the listed accounts and before
        // the ways to make a new one.
        const another = document.createElement("button");
        another.type = "button";
        another.className = "si-btn si-provider";
        another.dataset.login = "another";
        another.textContent = "Log in to another account";
        another.addEventListener("click", () => ctx.go("account", { intent: "login" }));
        list.append(another);
        list.hidden = false;
        // A new account through the sign-in provider, as on the first screen: the same way in
        // for someone new on a browser that already knows somebody's accounts.
        const drawn = list;
        void ctx.signupOptions().then(
            (options) => {
                if (!drawn.isConnected || drawn.hidden || !drawn.contains(another)) return;
                for (const option of options) {
                    const button = document.createElement("button");
                    button.type = "button";
                    button.className = "si-btn si-provider";
                    button.dataset.signup = "provider";
                    button.textContent = `New account: ${option.label}`;
                    button.addEventListener("click", () => {
                        ctx.working("One moment");
                        void option.start().catch((e) => {
                            console.warn(e);
                            showChooser();
                        });
                    });
                    drawn.append(button);
                }
            },
            (e) => console.warn(e),
        );
        // (One small link, no second button: the rows that log in then ask for the account's secret key, and say so.)
        const other = chooserOther(accounts, otherWay);
        const otherLink = $<HTMLButtonElement>("acct-other-way");
        otherLink.textContent = other?.label ?? "";
        otherLink.onclick = () => {
            otherWay = !otherWay;
            showChooser();
        };
        $("acct-other").hidden = !other;
        links(guestLink, { label: "Manage accounts", run: () => ctx.go("manage") });
        setLinks($("acct-more"), [
            { label: "Recover an account", run: () => ctx.go("account", { intent: "recover" }) },
            { label: "Import an account with its key", run: () => ctx.go("account", { intent: "import" }) },
        ]);
    };

    /** `pressed`: the visitor pressed the account's button. Not when an address asked for the account (`switchTo`). */
    const enter = async (name: string, pressed = false) => {
        notice();
        const entry = loadDevice().accounts.find((a) => a.name === name);
        if (entry?.held === false) {
            // This browser knows the account and has no key for it. If the
            // account is in use, its keys were replaced on another device:
            // the first screen says so and offers the account's passkey.
            // Paused or frozen, the account's settings say what can be done.
            const record = await fetchRecord(net.siblingOrigin("auth-sig"), name, net.token).catch(() => undefined);
            if (record?.state === "normal") {
                window.location.replace(
                    `${window.location.pathname}?${new URLSearchParams({ app: ctx.app, path: ctx.path, ...enterParams(), ...reloginParams(ctx.app, name), why: "replaced" })}`,
                );
                return;
            }
            return ctx.go("manage", { account: name });
        }
        // THE DOCK SIGNED THE ACCOUNT OUT (device.ts `inHere`; gofractally/psibase#3409): it is in again only by its own
        // log-in, though this browser's record may still say its key is held. A ROW DRAWN WHILE IT WAS IN AND PRESSED
        // SINCE DOES WHAT THE ROW DRAWN NOW DOES: the account's log-in, by its own way (its row AS ONE SIGNED OUT,
        // whatever else the record says of it: a press here never comes back to entering). AN ADDRESS'S WORD FOR IT
        // (not `pressed`) is nobody's press: the accounts are shown, and nothing is asked for by itself.
        if (entry && !inHere(name)) return pressed ? pressRow(chooserRow({ ...entry, signedOut: true }, otherWay), name, rowDoors) : refresh();
        try {
            ctx.working("Signing you in", `as ${name}`);
            setCurrent(name);
            // THE VISITOR PRESSED THIS ACCOUNT FOR THIS APP, just now
            // (`pressed`). The vault is told, so that its own page,
            // in a browser where it gives the app's pages their keys on
            // the way in, does not ask the same question again
            // (gofractally/psibase#2334, section 2a). This is the ONLY
            // place that says so: an entry this page makes by itself (a
            // browser already signed in, an address that names the
            // account, a return from the passkey's page or a provider's, a
            // retry) says nothing, and the vault's page then stops and
            // asks.
            // (BY THE PAGE'S ONE DOOR FOR A CHOICE, which first drops the note that the dock was left where the
            // choice is for the dock: passkey.ts `personChose`; gofractally/psibase#3452.)
            if (pressed) await personChose(ctx.app, name, ctx.quiet);
            await ctx.enterApp(name);
        } catch (e) {
            console.error(e);
            // The vault holds no key for the account in this browser: the
            // account's passkey puts that right
            // (the vault derives the key again and keeps it), so it is
            // asked for and the app is entered.
            if (/No key for this account/.test(e instanceof Error ? e.message : String(e))) {
                // The first screen's log-in does that and comes back here
                // goes on into the app; if the passkey does not help, it says so.
                // (THE NOTE SAYS WHETHER THE VISITOR PRESSED THIS ACCOUNT'S BUTTON, `pressed`: the log-in that follows
                // is then theirs, and the vault's own page is told of their choice once more. Where an address asked
                // for the account, nobody pressed, the note says nothing, and nothing is told. switch-sent.ts.)
                window.location.replace(
                    `${window.location.pathname}?${new URLSearchParams({ app: ctx.app, path: ctx.path, ...enterParams(), ...reloginParams(ctx.app, name, pressed) })}`,
                );
                return;
            }
            showChooser();
            // Say what is known, not a guess.
            const record = await fetchRecord(net.siblingOrigin("auth-sig"), name, net.token).catch(
                () => undefined,
            );
            notice(
                record && record.state !== "normal"
                    ? `${name} is ${record.state}. Open Manage accounts to see what can be done.`
                    : `${name} could not be signed in to ${ctx.app} just now. Try again.`,
            );
        }
    };

    // ------------------------------------------------------- creating

    const providerButtons = (
        status: Status,
        start: (provider: string) => void,
    ) => {
        const list = $("acct-providers");
        list.textContent = "";
        for (const provider of status.providers) {
            const button = document.createElement("button");
            button.type = "button";
            button.className = "si-btn si-provider";
            button.textContent =
                provider.name === "dev" ? provider.label : `Continue with ${provider.label}`;
            button.addEventListener("click", () => start(provider.name));
            list.append(button);
        }
        list.hidden = false;
    };

    // Nobody here has an account to choose or to create another with: a
    // first account is made from the first screen (signup.ts), so the
    // visitor goes there. The session, which stands for no account, goes.
    const toFirstScreen = (say?: string) => {
        if (say) window.sessionStorage.setItem(SAY_ONCE_KEY, say);
        clearGuestSession();
        window.location.replace(
            `${window.location.pathname}?${new URLSearchParams({ app: ctx.app, path: ctx.path, ...enterParams() })}`,
        );
    };

    // The name form serves three questions; `submitName` is the current one.
    let submitName: (name: string) => void = () => {};
    let nameRule = NAME_RULE;
    let checkName: ((name: string) => Promise<{ ok: boolean; problem: string }>) | undefined;
    let nameOk = false;
    let checkSeq = 0;
    let checkTimer: number | undefined;

    const setHint = (text: string, bad = false) => {
        const hint = $("acct-name-hint");
        hint.textContent = text;
        hint.classList.toggle("si-bad", bad);
    };

    const validateName = () => {
        const value = $<HTMLInputElement>("acct-name").value;
        const shapeOk = nameRule.test(value);
        const button = $<HTMLButtonElement>("acct-create");
        nameOk = false;
        button.disabled = true;
        window.clearTimeout(checkTimer);
        const seq = ++checkSeq;
        if (value.length === 0) {
            setHint(
                nameRule === NAME_RULE
                    ? "8 to 24 lowercase letters, digits or hyphens, starting with a letter."
                    : "",
            );
            return;
        }
        if (!shapeOk) {
            const short = nameRule === NAME_RULE && value.length < 8;
            setHint(
                short
                    ? `${8 - value.length} more character${value.length === 7 ? "" : "s"} needed.`
                    : nameRule === NAME_RULE && value.startsWith("x-")
                      ? "Names beginning with x- are reserved."
                      : nameRule === NAME_RULE
                        ? "Start with a lowercase letter. Use letters, digits and single hyphens between them."
                        : "Use lowercase letters, digits and single hyphens between them.",
                !short,
            );
            return;
        }
        if (!checkName) {
            nameOk = true;
            button.disabled = false;
            setHint("");
            return;
        }
        setHint("Checking…");
        const check = checkName;
        checkTimer = window.setTimeout(async () => {
            try {
                const reply = await check(value);
                if (seq !== checkSeq) return;
                nameOk = reply.ok;
                setHint(reply.ok ? `${value} is available.` : reply.problem, !reply.ok);
                button.disabled = !reply.ok;
            } catch (e) {
                if (seq !== checkSeq) return;
                setHint(e instanceof Error ? e.message : "Could not check that name.", true);
            }
        }, 250);
    };

    const nameForm = (options: {
        label: string;
        button: string;
        rule: RegExp;
        check?: (name: string) => Promise<{ ok: boolean; problem: string }>;
        suggestion?: string;
        submit: (name: string) => void;
    }) => {
        $("acct-name-label").textContent = options.label;
        $("acct-create").textContent = options.button;
        nameRule = options.rule;
        checkName = options.check;
        submitName = options.submit;
        const input = $<HTMLInputElement>("acct-name");
        if (!input.value && options.suggestion && options.rule.test(options.suggestion)) {
            input.value = options.suggestion;
        }
        $("acct-name-form").hidden = false;
        validateName();
        input.focus();
    };

    // -------------------------------------------------------- provider

    const resumeQuery = (extra: Record<string, string>) =>
        new URLSearchParams({ app: ctx.app, path: ctx.path, ...enterParams(), ...extra }).toString();

    const startProvider = async (provider: string, purpose: { account?: string }) => {
        notice();
        try {
            ctx.working("One moment");
            const secret = Array.from(crypto.getRandomValues(new Uint8Array(32)), (b) =>
                b.toString(16).padStart(2, "0"),
            ).join("");
            window.sessionStorage.setItem(SECRET_KEY, secret);
            const recovering = purpose.account !== undefined;
            // (This page's word that the address it comes back to names the account itself: switch-sent.ts.)
            if (recovering) noteTakeover(ctx.app, "recover", purpose.account!, true);
            const reply = await api<{
                url: string;
                recovery?: { account: string } | null;
            }>("/oauth/start", {
                provider,
                browser: sha256Hex(secret),
                resume: resumeQuery(
                    recovering ? { intent: "recover", account: purpose.account! } : {},
                ),
                ...(recovering ? { purpose: "recover", account: purpose.account } : {}),
            });
            if (reply.url) {
                window.location.assign(reply.url);
                return;
            }
            // A provider that answers at once (the development one).
            if (recovering) await recover(purpose.account!, !!reply.recovery);
            else await refresh();
        } catch (e) {
            if (purpose.account !== undefined) await recover(purpose.account, false);
            else await refresh();
            report(e);
        }
    };

    const finishProvider = async (state: string) => {
        ctx.working("Checking your sign-in");
        const secret = window.sessionStorage.getItem(SECRET_KEY) ?? "";
        window.sessionStorage.removeItem(SECRET_KEY);
        // Drop the one-time value from the address bar and history.
        const kept = new URLSearchParams(window.location.search);
        kept.delete("state");
        window.history.replaceState(null, "", `${window.location.pathname}?${kept}`);
        await api("/oauth/finish", { state, secret });
    };

    // ------------------------------------------------------- creation

    /** Waits until queries show `name` with this owner key. */
    const untilVisible = async (name: string, ownerKey: string) => {
        for (let i = 0; i < 40; ++i) {
            const record = await fetchRecord(
                net.siblingOrigin("auth-sig"),
                name,
                net.token,
            ).catch(() => undefined);
            if (record && sameKey(record.owner.key, ownerKey)) return record;
            await new Promise((r) => setTimeout(r, 500));
        }
        throw new Error(
            `${name} was submitted but has not appeared yet. Reload this page in a moment.`,
        );
    };

    /** Stores the key, lists the account under the passkey and goes to the app. */
    const settle = async (
        unlocked: Unlocked,
        name: string,
        keys: Pick<AccountKeys, "owner" | "active">,
    ) => {
        ctx.working("Signing you in", `as ${name}`);
        const entry = { name, ownerSeq: keys.owner.seq, activeSeq: keys.active.seq };
        try {
            await adoptFromVault(ctx.app, unlocked, name, keys);
        } catch (e) {
            console.error(e);
            throw new Error(
                `Your account ${name} exists, but this browser could not be signed in to it. Try again from Recover an account.`,
            );
        }
        rememberOnDevice(entry, true);
        // The passkey that made the keys is this account's passkey.
        noteCredential(name, unlocked.credentialId, unlocked.byKey);
        // And it makes the account's vault.
        await openVault(unlocked, name);
        $("done-detail").textContent = `You're ${name} now`;
        ctx.show("done");
        await new Promise((r) => setTimeout(r, 900));
        await ctx.enterApp(name, true);
    };

    // ------------------------------------------------------- recovery

    const showRecoverName = () => {
        frame(
            "Recover an account",
            "Enter the account's name. If this passkey controls it, it is added to this browser. If it is paused or frozen, its recovery partner can release it.",
        );
        nameForm({
            label: "Account name",
            button: "Continue",
            rule: ANY_NAME_RULE,
            suggestion: subject,
            submit: (name) => void recover(name, false),
        });
        links(loadDevice().accounts.length ? backLink : guestLink);
    };

    // An account this passkey does not control: how its owner lets this
    // passkey sign for it. Only a public key is shown; the owner's key never
    // comes near this page. (`byKey`: what was used was the secret key typed in a passkey's place. The key that is
    // offered is then the one the vault makes of that secret key, and the lines that say whose it is name the secret
    // key: not-its-key.ts.)
    const showKeyOffer = (name: string, offer: { key: string; seq: string } | undefined, byKey: boolean) => {
        const words = keyOfferWords(name, byKey);
        frame(`${name} is controlled by another key`, offer ? words.lede : inUseWords(name, byKey));
        if (offer) {
            const actions = JSON.stringify(
                [
                    {
                        sender: name,
                        service: "auth-sig",
                        method: "setActive",
                        // The command-line tool reads a key in an action's
                        // JSON as hex of its DER form.
                        data: { active: { key: offer.key, seq: offer.seq } },
                    },
                ],
                null,
                2,
            );
            const file = `${name}.set-active.json`;
            const node = `${window.location.protocol}//${window.location.host.split(".").slice(1).join(".")}`;
            const list = $("acct-list");
            list.textContent = "";
            const step1 = document.createElement("p");
            step1.className = "si-hint";
            step1.textContent = words.step1;
            const download = document.createElement("button");
            download.type = "button";
            download.className = "si-btn si-provider";
            download.textContent = `Download ${file}`;
            download.addEventListener("click", () => {
                const url = URL.createObjectURL(new Blob([actions], { type: "application/json" }));
                const link = document.createElement("a");
                link.href = url;
                link.download = file;
                document.body.append(link);
                link.click();
                link.remove();
                setTimeout(() => URL.revokeObjectURL(url), 10_000);
            });
            const step2 = document.createElement("p");
            step2.className = "si-hint";
            step2.textContent = `2. Send it with the owner key of ${name}:`;
            const command = document.createElement("pre");
            command.className = "si-code";
            command.textContent = `psibase push -a ${node} -s <owner-key.pem> ${file}`;
            const step3 = document.createElement("p");
            step3.className = "si-hint";
            step3.textContent = "3. Then come back here.";
            const done = document.createElement("button");
            done.type = "button";
            done.className = "si-btn si-primary";
            done.textContent = `I've done that: sign me in as ${name}`;
            done.addEventListener("click", () => void recover(name, false));
            list.append(step1, download, step2, command, step3, done);
            list.hidden = false;
        }
        links(backLink, {
            label: "Paste its key here instead",
            run: () => ctx.go("account", { intent: "import", account: name }),
        });
    };

    // AN ACCOUNT NO KEY CONTROLS, which may be being handed to this passkey (handed-keys.ts): the passkey's public
    // keys for it are shown, for the account's own authority to set. Nothing is sent from here, and nothing of the
    // account changes. Once the keys are set, "Recover" finds them and signs in as for any account.
    //
    // `asked`: the node's admin page sent the person here for these keys and wants them back with them
    // (handover-request.ts; the page's start took the request up, and this tab keeps it while the step is reached).
    // That is said, once, and after the keys are read the tab goes back there by itself (`showHandedKeys`).
    /**
     * The request this tab keeps for `name`, if the node still says its admin page has it out (asked again on every
     * load that would offer anything); otherwise nothing, and what was kept is dropped.
     */
    const askedFor = (name: string): Promise<HandoverRequest | undefined> =>
        askedNow(window.sessionStorage, name, Date.now(), window.location.protocol, rootHost(), (url, init) => fetch(url, init));
    const askedLine = (asked: HandoverRequest) => {
        const line = document.createElement("p");
        line.className = "si-hint";
        line.dataset.handed = "asked";
        line.textContent = handoverWords(asked.account, rootHost()).asked;
        return line;
    };
    const showHandedOffer = (name: string, asked?: HandoverRequest) => {
        const words = handedWords(name);
        frame(words.title, words.lede);
        const list = $("acct-list");
        list.textContent = "";
        if (asked) list.append(askedLine(asked));
        const show = document.createElement("button");
        show.type = "button";
        show.className = "si-btn si-primary";
        show.dataset.handed = "show";
        show.textContent = words.show;
        show.addEventListener("click", () => void showHandedKeys(name, asked));
        list.append(show);
        list.hidden = false;
        links(backLink);
    };
    /**
     * `held`: what the passkey unlocked at the hand-over's press, where the vault still keeps it (`heldForKeys`): the
     * keys are worked out from that, and the passkey is not asked for again.
     */
    const showHandedKeys = async (name: string, asked?: HandoverRequest, held?: Unlocked) => {
        notice();
        let unlocked: Unlocked | undefined = held;
        try {
            // (Otherwise the passkey is used on the vault's page: the press is carried there and back, `refresh`.)
            unlocked ??= await ctx.unlock("Confirm with your passkey", `It shows this passkey's keys for ${name}.`, name, carryOf(SHOW_KEYS, name));
            // (For the admin page's request the vault gives the keys WITH THEIR PROOF, signed for this request's
            // value, whichever way the passkey was reached: what it unlocked at the press, or a use of it now.)
            const proven = asked ? await handoverKeys(unlocked, name, asked.state, ctx.session.publicKey) : undefined;
            const keys = proven ?? (await accountKeys(unlocked, name, 0n, 0n));
            const block = proven ? provenBlock(name, proven.owner, proven.active, proven.proof) : keysBlock(name, keys.owner, keys.active);
            if (asked) {
                // BACK TO THE ADMIN PAGE THAT ASKED, BY ITSELF AND AT ONCE: the admin page shows the two short ids
                // (it is where the person reads them and where the hand-over is finished), so nothing is held up
                // here to show them first. Only here: `asked` is a pair the node confirmed, on this load, that its
                // admin page has out for this exact account and value (`askedFor`), and the address is the one fixed
                // address of that admin page, with the keys' block and the admin page's own value in its fragment.
                // The keys are public keys; nothing changes on the chain until the admin page finishes there.
                const told = handoverWords(name, rootHost());
                frame(told.returning, told.ready);
                // (Nothing else is offered on the way back: not who is signed in here, nor signing out.)
                $("foot-id").textContent = "";
                $("btn-forget").hidden = true;
                const list = $("acct-list");
                list.textContent = "";
                list.hidden = true;
                links();
                window.location.assign(returnNow(window.sessionStorage, asked, block));
                return;
            }
            const words = handedWords(name);
            frame(words.shownTitle, words.shownLede);
            const list = $("acct-list");
            list.textContent = "";
            const ids = document.createElement("ul");
            ids.className = "si-keys";
            for (const which of ["owner", "active"] as const) {
                const line = document.createElement("li");
                line.dataset.handed = which;
                line.textContent = idLine(which, keys[which]);
                ids.append(line);
            }
            const paste = document.createElement("p");
            paste.className = "si-hint";
            paste.textContent = words.paste;
            const raw = document.createElement("details");
            raw.className = "si-raw";
            const summary = document.createElement("summary");
            summary.textContent = words.raw;
            const text = document.createElement("pre");
            text.className = "si-code";
            text.dataset.handed = "block";
            text.textContent = block;
            raw.append(summary, text);
            const copy = document.createElement("button");
            copy.type = "button";
            copy.className = "si-btn si-provider";
            copy.dataset.handed = "copy";
            copy.textContent = words.copy;
            copy.addEventListener("click", () => {
                void navigator.clipboard.writeText(block).then(
                    () => {
                        copy.textContent = words.copied;
                        setTimeout(() => (copy.textContent = words.copy), 2000);
                    },
                    () => {
                        // (No clipboard here: the block is shown, to be copied by hand.)
                        raw.open = true;
                        notice("It could not be copied from here. Copy the text below.");
                    },
                );
            });
            const after = document.createElement("p");
            after.className = "si-hint";
            after.textContent = words.after;
            const again = document.createElement("button");
            again.type = "button";
            again.className = "si-btn si-primary";
            again.dataset.handed = "again";
            again.textContent = words.again;
            again.addEventListener("click", () => void recover(name, false));
            list.append(ids, paste, copy, raw, after, again);
            list.hidden = false;
            links(backLink);
        } catch (e) {
            showHandedOffer(name, asked);
            report(e);
        } finally {
            unlocked?.wipe();
        }
    };

    // ------------------------------------------------------- importing
    //
    // An account controlled by a key the visitor holds as a file. The key is
    // checked against the chain and kept in the supervisor's key store; the
    // account itself is not changed, because the key may be in use
    // elsewhere. `convert`: the visitor asked to move the account's signing
    // key to their passkey instead, which the owner key authorises once.
    //
    // `forName`: whose key it is, filled in: the account the address names on this page's own word (`subject`), or
    // the one whose row was pressed, an account whose key was brought in from a key file and that signed out of the
    // dock since (`rowDoors`; gofractally/psibase#3409). With a name filled in the key's field is the one to type in,
    // and the caret is put there.

    const showImport = (convert: boolean, forName = subject) => {
        frame(
            convert ? "Change it to your passkey" : "Import an account with its key",
            convert
                ? "Paste the account's owner key. It is used once, to give your passkey the account's signing key, and is not kept. The owner key itself stays as it is."
                : "For an account you control with a key file. The key is checked against the network and kept in this browser, so you can use the account here. The account is not changed: the key keeps working wherever else it is used.",
        );
        const list = $("acct-list");
        list.textContent = "";
        // (Whose key it is: a name, and no sign-in of a password manager's. What the field says to a browser is `IMPORT_WORDS`.)
        const name = quietField(document.createElement("input"), IMPORT_WORDS);
        name.className = "si-input";
        name.maxLength = 24;
        name.value = forName;
        const key = document.createElement("textarea");
        key.className = "si-input si-textarea";
        key.id = "import-key";
        key.placeholder = "The key: a base58 string (K… or L…), or a PEM key file";
        key.spellcheck = false;
        key.autocapitalize = "none";
        const go = document.createElement("button");
        go.type = "button";
        go.className = "si-btn si-primary";
        go.id = "import-go";
        go.textContent = convert ? "Change to my passkey" : "Import";
        go.addEventListener("click", () => {
            const text = key.value;
            key.value = "";
            void importAccount(name.value.trim().toLowerCase(), text, convert);
        });
        const hint = document.createElement("p");
        hint.className = "si-hint";
        hint.textContent =
            "Owner or signing key, secp256k1 or P-256. Only paste a key on a device you trust: this page can read it.";
        // (What is said is above the fields: a list a browser draws under one covers none of it.)
        list.append(hint, name, key, go);
        list.hidden = false;
        if (forName) key.focus();
        links(loadDevice().accounts.length ? backLink : guestLink);
    };

    // Changing an account over to the passkey takes both the passkey and
    // the owner key. The passkey is asked for on the vault's page, which
    // means leaving this one: so it is asked for FIRST, before the key is
    // pasted, and what it unlocked is kept here until the key is in.
    // Otherwise the key would have to be pasted a second time.
    let passkeyForConvert: Unlocked | undefined;

    const importAccount = async (name: string, text: string, convert: boolean) => {
        notice();
        let unlocked: Unlocked | undefined;
        let pasted: ReturnType<typeof parsePrivateKey> | undefined;
        try {
            if (!ANY_NAME_RULE.test(name)) throw new Error("Enter the account's name.");
            pasted = parsePrivateKey(text);
            ctx.working("Checking the key", `against ${name}`);
            const record = await fetchRecord(net.siblingOrigin("auth-sig"), name, net.token);
            if (!record) {
                throw new Error(
                    `${name} is not an account controlled by a key on this network.`,
                );
            }
            const key = pasted;
            const isActive = sameKey(key.point, record.active.key);
            const isOwner = sameKey(key.point, record.owner.key);
            if (!isActive && !isOwner) {
                throw new Error(`That key is neither the owner key nor the signing key of ${name}.`);
            }
            if (record.state !== "normal") {
                throw new Error(`${name} is ${record.state} and cannot be used until that ends.`);
            }

            if (isActive && !convert) {
                // The key signs for the account as it is: keep it, change nothing.
                ctx.working("Importing", `${name}, on its own key`);
                await adoptFor(ctx.app, name, key.pem);
                rememberOnDevice(
                    {
                        name,
                        ownerSeq: record.owner.seq.toString(),
                        activeSeq: record.active.seq.toString(),
                    },
                    true,
                    true,
                    "imported",
                );
                $("done-detail").textContent = `${name} is on this browser, using the key you imported`;
                ctx.show("done");
                await new Promise((r) => setTimeout(r, 1200));
                await ctx.enterApp(name, true);
                return;
            }

            if (!isOwner) {
                throw new Error(
                    `That is the signing key of ${name}. Only its owner key can give the account a new signing key.`,
                );
            }
            // The owner key, used once: it installs this passkey's signing
            // key. Kept in the browser it could not sign for the account
            // anyway, since the account's signing key is a different one.
            unlocked =
                passkeyForConvert ??
                (await ctx.unlock(
                    "Confirm with your passkey",
                    `It makes the signing key ${name} will use here.`,
                    name,
                ));
            passkeyForConvert = undefined;
            const offer = await signingKeyOffer(net, unlocked, name);
            if (!offer) throw new Error(`${name} could not be read.`);
            ctx.working("Updating " + name, "Installing your passkey's signing key");
            await pushSignedToBlock(
                net,
                name,
                {
                    // (The checker the record holds beside the owner key; where it gave none, nothing is signed.)
                    checker: record.owner.checker,
                    claimHex: derHex(record.owner.key),
                    sign: (digest) => signWith(key, digest),
                },
                [
                    {
                        method: "setActive",
                        data: { active: { key: publicKeyPem(offer.key), seq: offer.seq } },
                    },
                ],
            );
            for (let i = 0; i < 20; ++i) {
                const found = await keysFor(net, unlocked, name).catch(() => undefined);
                if (found) {
                    await settle(unlocked, name, found.keys);
                    return;
                }
                await new Promise((r) => setTimeout(r, 600));
            }
            throw new Error(`${name} was updated but has not appeared yet. Use Recover an account in a moment.`);
        } catch (e) {
            // (The form is back FOR THE ACCOUNT IT WAS FOR: the name that stood in its field, which is the row's where
            // a row's press opened it. A field left empty: the account the address names, as the form opened.)
            showImport(convert, name || subject);
            report(e);
        } finally {
            pasted?.secret.fill(0);
            unlocked?.wipe();
        }
    };

    // THE SPONSOR'S TRANSACTION IS SENT AT ONCE (prepared.ts): it is good
    // for eight seconds from the node's head block, and a provider sign-in
    // earns exactly one. Between the service's answer and the push there is
    // nothing a person does and no other request. One that was too slow all
    // the same is asked for again once; the service has no second to give
    // for the same sign-in, so the visitor is then told this, and signs in
    // with the provider again.
    const lateRelease = (name: string) =>
        `${name} was not released: the request took too long to reach the network. Nothing was changed. Sign in once more the way you did when you created the account.`;

    const describe = (record: ChainRecord) =>
        record.state === "frozen"
            ? "is frozen"
            : record.pending
              ? "is paused with a change waiting"
              : record.state === "paused"
                ? "is paused"
                : "is in use";

    /**
     * Gets `name` back for this passkey. `granted` says the sponsor has just
     * accepted a provider sign-in for it.
     */
    const recover = async (name: string, granted: boolean) => {
        notice();
        let unlocked: Unlocked | undefined;
        try {
            ctx.working("Looking up " + name);
            const record = await fetchRecord(net.siblingOrigin("auth-sig"), name, net.token);
            // SENT HERE BY THE ADMIN PAGE'S REQUEST, AND A KEY ALREADY CONTROLS THE ACCOUNT: nothing is offered and
            // nothing is recovered on that request's word. The request is dropped and the page is its ordinary self.
            if (record && keptRequest(window.sessionStorage, name, Date.now(), window.location.protocol, rootHost())) {
                forgetRequest(window.sessionStorage);
                window.location.replace(window.location.pathname);
                return;
            }
            if (!record) {
                // No key controls the name. It is no account at all, or it is an account that something else
                // controls: that one can be handed to this passkey (handed-keys.ts).
                if (standingOf(false, await accountExists(net.siblingOrigin("accounts"), name, net.token)) === "unkeyed") {
                    // (The admin page asked, and the person chose a passkey on the hand-over's screen: the keys are
                    // read now and go back by themselves, ONCE: the choice is spent here, before the passkey is
                    // asked for, so that a prompt the person closes is not put before them again by this page.
                    // Otherwise the offer, and a press.)
                    const asked = await askedFor(name);
                    // THE KEYS COME FROM WHAT THE PASSKEY UNLOCKED AT THAT PRESS (the making, or the one use of a
                    // passkey the device has), which the vault keeps for this tab: no second visit to the vault's
                    // page and no second prompt. Only where it is gone, or is not the passkey this browser was just
                    // signed in with, is the passkey asked for (handover-request.ts `heldForKeys`).
                    if (asked && takeChosen(window.sessionStorage))
                        await showHandedKeys(name, asked, await heldForKeys({ handle: lastHandle(), byHandle: unlockedByHandle, session: ctx.session.publicKey }));
                    else showHandedOffer(name, asked);
                    return;
                }
                showRecoverName();
                notice(`There is no account named ${name} that a key controls.`);
                return;
            }
            const status = await api<Status>("/status");
            // (Each of these is two texts of one account from two places: the key service's and the sign-up
            // service's, and the service's and the name typed. A service writes an account that has no short number
            // as `#` and thirteen letters: compared by number, never as text. device.ts `sameAccount`.)
            const sponsored = sameAccount(record.partner, status.inviter);
            granted = granted || sameAccount(status.recovery?.account, name);

            if (record.state === "normal") {
                // Nothing for a partner to do: either this passkey holds the
                // account, or another one does.
                unlocked = await ctx.unlock(
                    "Confirm with your passkey",
                    `Checking whether it controls ${name}.`,
                    name,
                    carryOf(RECOVER, name),
                );
                const found = await keysFor(net, unlocked, name);
                if (found) {
                    await settle(unlocked, name, found.keys);
                    return;
                }
                // Another key controls it. Whoever holds that key can give
                // this passkey the account's signing key, and keep the owner
                // key to themselves.
                const offer = await signingKeyOffer(net, unlocked, name);
                showKeyOffer(name, offer, unlocked.byKey);
                return;
            }

            if (!sponsored) {
                frame(
                    `${name} ${describe(record)}`,
                    record.partner
                        ? `Its recovery partner is ${record.partner}. Ask them to open their recovery page and approve; ${name} can send them its new keys from Manage accounts.`
                        : `${name} has no recovery partner, so nobody can release it.`,
                );
                links(backLink);
                return;
            }

            if (!granted) {
                frame(
                    `${name} ${describe(record)}`,
                    "This network's sign-up service is its recovery partner. Sign in the way you did when you created the account, and it will release it.",
                );
                providerButtons(status, (p) => void startProvider(p, { account: name }));
                links(backLink);
                return;
            }

            if (record.state === "frozen") {
                unlocked = await ctx.unlock(
                    "Confirm with your passkey",
                    `It makes new keys for ${name}.`,
                    name,
                );
                // A sequence value the account has not used, so the keys are
                // new even under the passkey it had before.
                const keys = await accountKeys(unlocked, name, record.owner.seq + 1n, 0n);
                ctx.working("Releasing " + name, "Installing your new keys");
                await sendPrepared(
                    async () =>
                        (
                            await api<{ transaction: string }>("/partner/unfreeze", {
                                account: name,
                                owner: keys.owner,
                                active: keys.active,
                            })
                        ).transaction,
                    (hex) => pushPreparedToBlock(transact, hex),
                    lateRelease(name),
                );
                await untilVisible(name, keys.owner.key);
                await settle(unlocked, name, keys);
                return;
            }

            // Paused: confirm the change that is waiting, or just end the pause.
            ctx.working("Releasing " + name);
            await sendPrepared(
                async () =>
                    (
                        await api<{ transaction: string }>(
                            record.pending ? "/partner/confirm" : "/partner/end-pause",
                            { account: name },
                        )
                    ).transaction,
                (hex) => pushPreparedToBlock(transact, hex),
                lateRelease(name),
            );
            await new Promise((r) => setTimeout(r, 1500));
            await recover(name, false);
        } catch (e) {
            if (e instanceof OutOfTime) {
                // The sponsor's transaction did not reach a block inside its
                // window, and the provider sign-in that earned it is used up:
                // the account is as it was. The ways to sign in again are
                // shown, with why.
                unlocked?.wipe();
                unlocked = undefined;
                await recover(name, false);
                notice(e.message);
                return;
            }
            showRecoverName();
            report(e);
        } finally {
            unlocked?.wipe();
        }
    };

    // --------------------------------------------------------- wiring

    // Shows whatever comes next for this guest.
    const refresh = async () => {
        if (intent === "recover") return showRecoverName();
        if (intent === "import") {
            const convert = params.get("convert") === "1";
            if (convert && subject && !passkeyForConvert) {
                passkeyForConvert = await ctx
                    .unlock("Confirm with your passkey", `It makes the signing key ${subject} will use here.`, subject)
                    .catch((e) => {
                        report(e);
                        return undefined;
                    });
            }
            return showImport(convert);
        }
        // What this browser lists is checked against the chain before it
        // is offered: an account that is gone, or whose keys were replaced
        // since the last sign-in, is not a way in.
        await recheckDevice(net);
        if (loadDevice().accounts.length) return showChooser();
        return toFirstScreen();
    };

    $<HTMLInputElement>("acct-name").addEventListener("input", (e) => {
        const input = e.target as HTMLInputElement;
        const cleaned = input.value.toLowerCase().replace(/^@/, "");
        if (cleaned !== input.value) input.value = cleaned;
        validateName();
    });
    $("acct-name-form").addEventListener("submit", (e) => {
        e.preventDefault();
        if (nameOk) submitName($<HTMLInputElement>("acct-name").value);
    });

    try {
        const state = params.get("state");
        const providerError = params.get("provider_error");
        if (state) await finishProvider(state);
        // "switch": an address asks for one of the accounts the app has
        // been entered as before. For any other name the chooser is shown:
        // an app is never made an account the visitor has not chosen for
        // it. Said once: a reload shows the chooser.
        //
        // AN ADDRESS IS NOT THE VISITOR'S WISH: an app's page can navigate
        // here as easily as a press can. So where the app is entered as
        // ANOTHER account now, this page does not switch it: the visit is
        // sent to the supervisor's switching page (switch.ts), in this
        // page's place, which asks ("Stay as" / "Switch to") unless the
        // visitor set its box for the app and the browser says their own
        // action started the navigation it is loaded by. Two visits are
        // entered here without that: one the switching page itself sent on
        // after the visitor said yes there (switch-sent.ts; a visit it
        // sent on without a yes is shown the accounts), and one for the
        // account the app is entered as already, or for an app that is
        // entered as nobody, which switches nothing.
        const switchTo = params.get("switch");
        if (switchTo) {
            const kept = new URLSearchParams(window.location.search);
            kept.delete("switch");
            window.history.replaceState(null, "", `${window.location.pathname}?${kept}`);
        }
        const mayEnterAs = async (name: string) =>
            heldAccounts().includes(name) &&
            (await connectedAccounts(ctx.app).catch(() => [] as string[])).includes(name);
        // BACK FROM THE VAULT'S PAGE, where the passkey was used for a press of the Recover step: the press is done
        // now, with what the passkey unlocked there. It is not asked for again, and nothing is pressed twice. This
        // is so HOWEVER the step is entered: with the name typed here, or sent here for one account (the address
        // names it, and would otherwise only bring the step's first screen for that account back).
        const pressed = intent === "recover" ? carriedPress(ctx.carried()) : undefined;
        if (pressed?.press === "keys") {
            await showHandedKeys(pressed.account, await askedFor(pressed.account));
        } else if (pressed?.press === "recover") {
            await recover(pressed.account, false);
        } else if (intent === "recover" && subject) {
            // Sent here for one account: no need to ask its name again.
            await recover(subject, !!state);
        } else if (switchTo && !intent && (await mayEnterAs(switchTo))) {
            const now = accountFor(ctx.app);
            const sent = takeSent(ctx.app, switchTo);
            // Entered only where the app IS entered as that account already, or the visitor said so on the switching
            // page a moment ago. An app nobody is entered in (never chosen, or LOGGED OUT of: `now` is then "") is
            // not entered on an address's word, which the app itself or any page can write: the visitor is asked,
            // as on any first visit.
            if (now === switchTo || sent?.confirmed) await enter(switchTo);
            else if (!now) await refresh();
            else if (sent) await refresh();
            else {
                const n = Array.from(crypto.getRandomValues(new Uint8Array(12)), (b) => b.toString(16).padStart(2, "0")).join("");
                window.location.replace(`/switch.html?${new URLSearchParams({ app: ctx.app, account: switchTo, path: ctx.path, n, ...enterParams() })}`);
                return;
            }
        } else {
            await refresh();
        }
        const failedAs = params.get("failed");
        // (Only a name, and one this browser lists: the page says of it, in the network's voice, what became of it.)
        const failed = failedAs && ANY_NAME_RULE.test(failedAs) && loadDevice().accounts.some((a) => a.name === failedAs) ? failedAs : null;
        if (failedAs) {
            // Said once: a reload or a later sign-in on this address must
            // not repeat it.
            const kept = new URLSearchParams(window.location.search);
            kept.delete("failed");
            window.history.replaceState(null, "", `${window.location.pathname}?${kept}`);
        }
        if (failed) {
            // Say what is actually wrong: the account may not exist here at
            // all (the network was started afresh), which is not the same as
            // paused or frozen.
            const record = await fetchRecord(net.siblingOrigin("auth-sig"), failed, net.token).catch(
                () => "unknown" as const,
            );
            if (!record) {
                dropFromDevice(failed);
                const said = `${failed} is not an account on this network any more, so this browser no longer offers it.`;
                if (!loadDevice().accounts.length) return toFirstScreen(said + " To make an account, sign up below.");
                await refresh();
                notice(said);
            } else if (record !== "unknown" && record.state !== "normal") {
                notice(
                    `${failed} is ${record.state}. Open Manage accounts to see what can be done.`,
                );
            } else {
                notice(`${failed} could not be signed in to ${ctx.app} just now. Try again.`);
            }
        }
        if (providerError) {
            notice(
                providerError === "cancelled"
                    ? "The sign-in was cancelled."
                    : "That sign-in took too long. Try again.",
            );
        }
    } catch (e) {
        await refresh().catch(() => toFirstScreen());
        report(e);
    }
};
