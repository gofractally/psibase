// Accounts: choosing one, creating a further one, getting one back.
//
// A FIRST account is not made here: it is signed up for from the first
// screen (signup.ts: provider, username, passkey). This step is for
// someone who has a passkey's session:
//
//   - choosing which of their accounts an app is entered as;
//   - a further account, which one of their own accounts creates and is
//     the recovery partner of. It was named on the first screen, where its
//     own passkey was made; the vault says its two public keys, and only
//     those leave for the chain (gofractally/psibase#2275);
//   - recovering an account through its recovery partner, and bringing one
//     in with its key file.
//
// A new account's active key then goes into the supervisor's key store.
import { enterParams } from "./enter";
import { takeSent } from "./switch-sent";
import { tellVaultChosen } from "./passkey";
import { clearGuestSession, rootHost } from "../guest-session";
import { publicKeyPem, sha256Hex } from "./key-format";
import {
    ANY_NAME_RULE,
    NAME_RULE,
    type PageContext,
    SAY_ONCE_KEY,
    pushPrepared,
    setLinks,
} from "./context";
import {
    type ChainRecord,
    accountFor,
    adoptFor,
    adoptFromVault,
    connectedAccounts,
    fetchRecord,
    keysFor,
    callPlugin,
    dropFromDevice,
    heldAccounts,
    loadDevice,
    loginFor,
    recheckDevice,
    noteCredential,
    rememberOnDevice,
    sameKey,
    setCurrent,
    signingKeyOffer,
} from "./device";
import { derHex, parsePrivateKey, signWith } from "./imported-key";
import { pushSigned } from "./owner-tx";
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
    sponsor?: string | null;
    recovery?: { account: string; valid_seconds: number } | null;
}

const SECRET_KEY = "psibase.sign-in.provider-secret";

type Intent = "" | "new" | "recover" | "import";

export const runAccountStep = async (ctx: PageContext) => {
    const { $, session, net } = ctx;
    const signup = net.siblingOrigin("x-signup");
    const transact = net.siblingOrigin("transact");
    const params = new URLSearchParams(window.location.search);
    const intent = (params.get("intent") ?? "") as Intent;
    const subject = params.get("account") ?? "";
    // The name typed on the first screen for an account one of the
    // visitor's own accounts will create. It comes from the address, so it
    // is checked like anything typed.
    const askedName = params.get("name") ?? "";
    const wantedName =
        intent === "new" && NAME_RULE.test(askedName) && !askedName.endsWith("-")
            ? askedName
            : undefined;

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
            throw new Error(
                (parsed as { error?: string }).error ?? "Something went wrong. Try again.",
            );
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
        for (const id of ["acct-providers", "acct-name-form", "acct-list", "acct-more"]) {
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

    // Which account to use on this app. Each app is told of one account
    // only, so the first choice offered beside the visitor's accounts is a
    // new one made for this app.
    const showChooser = () => {
        const device = loadDevice();
        const single = device.accounts.length === 1;
        frame(
            single ? `Continue to ${ctx.app}` : "Choose an account",
            `${ctx.app}.${ctx.rootName} will see the account you choose here, and no other.`,
        );
        const list = $("acct-list");
        list.textContent = "";
        const ordered = [...device.accounts].sort(
            (a, b) => Number(b.name === device.current) - Number(a.name === device.current),
        );
        ordered.forEach((account, i) => {
            const button = document.createElement("button");
            button.type = "button";
            button.className = i === 0 ? "si-btn si-primary" : "si-btn si-provider";
            button.textContent = `Continue as ${account.name}`;
            button.addEventListener("click", () => void enter(account.name, true));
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
        const fresh = document.createElement("button");
        fresh.type = "button";
        fresh.className = "si-btn si-provider";
        fresh.textContent = "Create another account from one of yours";
        fresh.addEventListener("click", () => ctx.go("account", { intent: "new" }));
        list.append(fresh);
        list.hidden = false;
        // A new account through the sign-in provider, as on the first screen: the same way in
        // for someone new on a browser that already knows somebody's accounts. (The provider
        // gives each of its identities one account; a further account of the same person is
        // made from one they have, above.)
        const drawn = list;
        void ctx.signupOptions().then(
            (options) => {
                if (!drawn.isConnected || drawn.hidden || !drawn.contains(fresh)) return;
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
                    drawn.insertBefore(button, fresh);
                }
            },
            (e) => console.warn(e),
        );
        links(guestLink, { label: "Manage accounts", run: () => ctx.go("manage") });
        setLinks($("acct-more"), [
            { label: "Recover an account", run: () => ctx.go("account", { intent: "recover" }) },
            { label: "Import an account with its key", run: () => ctx.go("account", { intent: "import" }) },
        ]);
    };

    // What a new account costs the account that creates it, on a network
    // that bills: the creator buys the new account its first fuel, in the
    // transaction that creates it (auth-sig's plugin adds that; without
    // fuel the new account could send nothing). The resource service's
    // plugin says how much and whether the account it is asked as has it.
    // `undefined` where nothing is charged, and where it cannot be asked:
    // then nothing is said about fuel, and the network itself refuses a
    // creation it will not fuel.
    type Fuel = { cost: string; affordable: boolean };
    const fuelFor = async (account: string): Promise<Fuel | undefined> => {
        try {
            // Asked as the account that would pay.
            await loginFor("supervisor", account);
            const got = (await callPlugin({
                service: "vserver",
                plugin: "plugin",
                intf: "billing",
                method: "newAccountFuel",
                params: [],
            })) as { amount?: unknown; symbol?: unknown; affordable?: unknown } | null | undefined;
            if (!got || typeof got.amount !== "string" || !got.amount) return undefined;
            const unit =
                typeof got.symbol === "string" && got.symbol
                    ? got.symbol.toUpperCase()
                    : "of the network's token";
            return { cost: `${got.amount} ${unit}`, affordable: got.affordable !== false };
        } catch (e) {
            console.warn(`What ${account} would pay to fuel a new account could not be asked:`, e);
            return undefined;
        }
    };
    // One after another: each is asked as the account itself, which makes
    // it the supervisor app's account for that moment (and has the node
    // retire the login token of the one before). The account this browser
    // is signed in as is asked last, so that the app is left on it.
    const fuelsFor = async (accounts: string[]) => {
        const found = new Map<string, Fuel | undefined>();
        const current = loadDevice().current;
        const order = [
            ...accounts.filter((account) => account !== current),
            ...accounts.filter((account) => account === current),
        ];
        for (const account of order) found.set(account, await fuelFor(account));
        return found;
    };
    // "About": the price is the network's at this moment and moves with
    // what its resources cost; what is paid is the price when the account
    // is created, a little later.
    /** "pays about 24.4150 PSI for its fuel", or "pays for it" where nothing is charged. */
    const pays = (fuel?: Fuel) => (fuel ? `pays about ${fuel.cost} for its fuel` : "pays for it");
    const tooLittle = (account: string, fuel: Fuel) =>
        `${account} has too little to fuel a new account: about ${fuel.cost} is needed.`;
    /** A button for one creating account, off with the reason when it cannot pay. */
    const creatorButton = (label: string, account: string, fuel: Fuel | undefined, run: () => void) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "si-btn si-provider";
        button.dataset.creator = account;
        if (fuel && !fuel.affordable) {
            button.disabled = true;
            button.textContent = tooLittle(account, fuel);
        } else {
            button.textContent = label;
            button.addEventListener("click", run);
        }
        return button;
    };
    /** What every account that could create it would pay: the price is the network's, the same for each. */
    const anyFuel = (fuels: Map<string, Fuel | undefined>) =>
        [...fuels.values()].find((fuel) => fuel !== undefined);

    // A new account is created, and paid for, by one the visitor already
    // has. With more than one, they say which.
    const showCreators = (accounts: string[], fuels: Map<string, Fuel | undefined>) => {
        frame(
            "Which of your accounts creates the new one?",
            `A new account is created by one you already have. That account ${pays(anyFuel(fuels))} and becomes its recovery partner, which you can change afterwards. That connects the two on the network, so pick one you don't mind being linked to the new account. You name the new account next.`,
        );
        const list = $("acct-list");
        list.textContent = "";
        for (const account of accounts) {
            const fuel = fuels.get(account);
            list.append(
                creatorButton(`Create with ${account}`, account, fuel, () => showName(account, fuel)),
            );
        }
        list.hidden = false;
        links(backLink);
    };

    // The visitor already said what the new account is called (the first
    // screen). One screen says what will happen and who pays; the name is
    // not asked for again.
    const showCreateNamed = (
        name: string,
        accounts: string[],
        fuels: Map<string, Fuel | undefined>,
    ) => {
        const only = accounts.length === 1 ? accounts[0] : undefined;
        frame(
            `Create ${name}`,
            (only
                ? `${name} is free. Your account ${only} creates it: ${only} ${pays(fuels.get(only))} and becomes its recovery partner, which you can change afterwards.`
                : `${name} is free. One of your accounts creates it: that account ${pays(anyFuel(fuels))} and becomes its recovery partner, which you can change afterwards. That connects the two on the network, so pick one you don't mind being linked to ${name}.`) +
                ` You'll be signed in to ${ctx.app} as ${name}. The name can't be changed later.`,
        );
        const list = $("acct-list");
        list.textContent = "";
        accounts.forEach((account, i) => {
            const button = creatorButton(
                `Create ${name} with ${account}`,
                account,
                fuels.get(account),
                () => {
                    creator = account;
                    void create(name);
                },
            );
            if (i === 0 && only && !button.disabled) button.className = "si-btn si-primary";
            list.append(button);
        });
        list.hidden = false;
        // The passkey just made is this name's. Another name starts again
        // on the first screen, where it gets its own.
        links(backLink, {
            label: "Use a different name",
            run: () => ctx.go("account", { intent: "new" }),
        });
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
                    `${window.location.pathname}?${new URLSearchParams({ app: ctx.app, path: ctx.path, ...enterParams(), relogin: name, why: "replaced" })}`,
                );
                return;
            }
            return ctx.go("manage", { account: name });
        }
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
            if (pressed) await tellVaultChosen(ctx.app, name);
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
                window.location.replace(
                    `${window.location.pathname}?${new URLSearchParams({ app: ctx.app, path: ctx.path, ...enterParams(), relogin: name })}`,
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
        const shapeOk = nameRule.test(value) && !value.endsWith("-");
        const button = $<HTMLButtonElement>("acct-create");
        nameOk = false;
        button.disabled = true;
        window.clearTimeout(checkTimer);
        const seq = ++checkSeq;
        if (value.length === 0) {
            setHint(
                nameRule === NAME_RULE
                    ? "8 to 10 lowercase letters, digits or hyphens, starting with a letter."
                    : "",
            );
            return;
        }
        if (!shapeOk) {
            const short = nameRule === NAME_RULE && value.length < 8;
            setHint(
                short
                    ? `${8 - value.length} more character${value.length === 7 ? "" : "s"} needed.`
                    : "Use lowercase letters, digits and hyphens, starting with a letter.",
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

    const availability = (name: string) =>
        api<{ ok: boolean; problem: string }>(`/check_name?name=${encodeURIComponent(name)}`);

    /**
     * Asks what a further account is called; `by` is the visitor's own
     * account that creates it. (A first account is never named here: it is
     * named on the first screen, where its passkey is made for that name.)
     */
    const showName = (by: string, fuel?: Fuel) => {
        creator = by;
        if (fuel && !fuel.affordable) {
            // Nothing to name: the one account that could create it cannot pay.
            frame(
                "Your account cannot create another yet",
                `A new account is created by one you already have, which ${pays(fuel)}. ${tooLittle(by, fuel)}`,
            );
            return links(backLink);
        }
        frame(
            "Name your new account",
            `${by} creates it${fuel ? `, ${pays(fuel)}` : ""} and becomes its recovery partner. You'll be signed in to ${ctx.app} as the new account. The name can't be changed later.`,
        );
        nameForm({
            label: "Your name on this network",
            button: "Create account",
            rule: NAME_RULE,
            check: availability,
            submit: (name) => void create(name),
        });
        links(backLink);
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
        noteCredential(name, unlocked.credentialId);
        // And it makes the account's vault.
        await openVault(unlocked, name);
        $("done-detail").textContent = `You're ${name} now`;
        ctx.show("done");
        await new Promise((r) => setTimeout(r, 900));
        await ctx.enterApp(name, true);
    };

    // Which of the visitor's own accounts creates the new one.
    let creator: string | undefined;

    const create = async (name: string) => {
        notice();
        let unlocked: Unlocked | undefined;
        try {
            unlocked = await ctx.unlock(
                "Confirm with your passkey",
                `Your passkey makes the keys for ${name}.`,
                name,
                true,
            );
            // The account's two public keys, as the vault said them when
            // it made the passkey (or says them now): all that creating
            // the account needs.
            const keys = await accountKeys(unlocked, name, 0n, 0n);
            ctx.working("Creating your account", `Reserving ${name}`);
            try {
                if (!creator) throw new Error("one of your accounts creates it");
                // The page acts as the creating account for this one call.
                await loginFor("supervisor", creator);
                await callPlugin({
                    service: "auth-sig",
                    plugin: "plugin",
                    intf: "actions",
                    method: "createAccountWith",
                    params: [name, keys.owner.key, 0, keys.active.key, 0],
                });
            } catch (e) {
                const why = (e as Error)?.message ?? String(e);
                // Said in terms of what to do: the creating account has to
                // sign, and this browser's vault has no key of its.
                if (/No key for this account/.test(why))
                    throw new Error(
                        `${creator} has to sign for this, and this browser's vault holds no key for ${creator}. ` +
                            `Log in as ${creator} with its passkey and try again. If its passkey is gone, recover ${creator}, ` +
                            `or sign out of this browser and make an account with the button under "New here?".`,
                    );
                throw new Error("The network did not create the account: " + why);
            }
            await untilVisible(name, keys.owner.key);
            await settle(unlocked, name, keys);
        } catch (e) {
            await refresh();
            report(e);
        } finally {
            unlocked?.wipe();
        }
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
    // comes near this page.
    const showKeyOffer = (name: string, offer?: { key: string; seq: string }) => {
        frame(
            `${name} is controlled by another key`,
            offer
                ? `If you hold the owner key of ${name}, you can let this passkey sign for it. The owner key stays where it is and keeps control of the account.`
                : `${name} is in use and this passkey does not control it.`,
        );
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
            step1.textContent = "1. Save this file. It holds only this passkey's public signing key for the account.";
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

    // ------------------------------------------------------- importing
    //
    // An account controlled by a key the visitor holds as a file. The key is
    // checked against the chain and kept in the supervisor's key store; the
    // account itself is not changed, because the key may be in use
    // elsewhere. `convert`: the visitor asked to move the account's signing
    // key to their passkey instead, which the owner key authorises once.

    const showImport = (convert: boolean) => {
        frame(
            convert ? "Change it to your passkey" : "Import an account with its key",
            convert
                ? "Paste the account's owner key. It is used once, to give your passkey the account's signing key, and is not kept. The owner key itself stays as it is."
                : "For an account you control with a key file. The key is checked against the network and kept in this browser, so you can use the account here. The account is not changed: the key keeps working wherever else it is used.",
        );
        const list = $("acct-list");
        list.textContent = "";
        const name = document.createElement("input");
        name.className = "si-input";
        name.id = "import-name";
        name.placeholder = "account name";
        name.maxLength = 10;
        name.autocapitalize = "none";
        name.spellcheck = false;
        name.value = subject;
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
        list.append(name, key, go, hint);
        list.hidden = false;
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
            await pushSigned(
                net,
                name,
                {
                    verifier:
                        record.owner.verifier ??
                        (key.curve === "secp256k1" ? "verify-k1" : "verify-r1"),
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
            showImport(convert);
            report(e);
        } finally {
            pasted?.secret.fill(0);
            unlocked?.wipe();
        }
    };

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
            if (!record) {
                showRecoverName();
                notice(`There is no account named ${name} that a key controls.`);
                return;
            }
            const status = await api<Status>("/status");
            const sponsored = !!status.sponsor && record.partner === status.sponsor;
            granted = granted || status.recovery?.account === name;

            if (record.state === "normal") {
                // Nothing for a partner to do: either this passkey holds the
                // account, or another one does.
                unlocked = await ctx.unlock(
                    "Confirm with your passkey",
                    `Checking whether it controls ${name}.`,
                    name,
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
                showKeyOffer(name, offer);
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
                const reply = await api<{ transaction: string }>("/partner/unfreeze", {
                    account: name,
                    owner: keys.owner,
                    active: keys.active,
                });
                await pushPrepared(transact, reply.transaction);
                await untilVisible(name, keys.owner.key);
                await settle(unlocked, name, keys);
                return;
            }

            // Paused: confirm the change that is waiting, or just end the pause.
            ctx.working("Releasing " + name);
            const reply = await api<{ transaction: string }>(
                record.pending ? "/partner/confirm" : "/partner/end-pause",
                { account: name },
            );
            await pushPrepared(transact, reply.transaction);
            await new Promise((r) => setTimeout(r, 1500));
            await recover(name, false);
        } catch (e) {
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
        if (intent !== "new" && loadDevice().accounts.length) return showChooser();
        const held = heldAccounts();
        // One account creates the next; with several, the visitor says
        // which. Each is first asked what it would pay for the new
        // account's fuel, and whether it has it.
        if (held.length) {
            ctx.working("One moment");
            const fuels = await fuelsFor(held);
            return wantedName
                ? showCreateNamed(wantedName, held, fuels)
                : held.length > 1
                  ? showCreators(held, fuels)
                  : showName(held[0], fuels.get(held[0]));
        }
        return toFirstScreen();
    };

    $<HTMLInputElement>("acct-name").addEventListener("input", (e) => {
        const input = e.target as HTMLInputElement;
        const cleaned = input.value.toLowerCase().replace(/[^a-z0-9-]/g, "");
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
        if (intent === "recover" && subject) {
            // Sent here for one account: no need to ask its name again.
            await recover(subject, !!state);
        } else if (switchTo && !intent && (await mayEnterAs(switchTo))) {
            const now = accountFor(ctx.app);
            const sent = takeSent(ctx.app, switchTo);
            if (!now || now === switchTo || sent?.confirmed) await enter(switchTo);
            else if (sent) await refresh();
            else {
                const n = Array.from(crypto.getRandomValues(new Uint8Array(12)), (b) => b.toString(16).padStart(2, "0")).join("");
                window.location.replace(`/switch.html?${new URLSearchParams({ app: ctx.app, account: switchTo, path: ctx.path, n, ...enterParams() })}`);
                return;
            }
        } else {
            await refresh();
        }
        const failed = params.get("failed");
        if (failed) {
            // Said once: a reload or a later sign-in on this address must
            // not repeat it.
            const kept = new URLSearchParams(window.location.search);
            kept.delete("failed");
            window.history.replaceState(null, "", `${window.location.pathname}?${kept}`);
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
