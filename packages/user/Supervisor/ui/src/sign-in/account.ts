// Accounts: choosing one, creating one, getting one back.
//
// Creating (gofractally/psibase#2275):
//   1. Passkey   — already done: the visitor is a guest.
//   2. Verify    — a sign-in provider vouches for the visitor, which makes
//                  them eligible for an account. The node keeps the
//                  provider's stable user id and handle, never its tokens.
//   3. Name      — the visitor picks a name and confirms with the passkey,
//                  which derives the account's owner and active keys. Only
//                  the two public keys leave this page; the node's sponsor
//                  signs the transaction that creates the account and
//                  becomes its recovery partner.
//
// The active key then goes into the supervisor's key store, the account is
// added to the passkey's encrypted account list, and the owner key is wiped.
import { clearGuestSession, rootHost } from "../guest-session";
import { accountKeys, publicKeyPem, sha256Hex } from "./account-keys";
import {
    ANY_NAME_RULE,
    NAME_RULE,
    type PageContext,
    STARTED_OVER_KEY,
    type StartedOver,
    pushPrepared,
    setLinks,
} from "./context";
import {
    type ChainRecord,
    adoptFor,
    claimByName,
    connectedAccounts,
    fetchRecord,
    keysFor,
    callPlugin,
    dropFromDevice,
    dropPendingName,
    heldAccounts,
    notePasskey,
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
import { dropHeld } from "./held-root";
import { type Unlocked, canDiscardPasskey, discardPasskey } from "./passkey";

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
            button.addEventListener("click", () => void enter(account.name));
            list.append(button);
        });
        const fresh = document.createElement("button");
        fresh.type = "button";
        fresh.className = "si-btn si-provider";
        fresh.textContent = "Create a new account for this app";
        fresh.addEventListener("click", () => ctx.go("account", { intent: "new" }));
        list.append(fresh);
        list.hidden = false;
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

    const enter = async (name: string) => {
        notice();
        const entry = loadDevice().accounts.find((a) => a.name === name);
        if (entry?.held === false) return ctx.go("manage", { account: name });
        try {
            ctx.working("Signing you in", `as ${name}`);
            setCurrent(name);
            await ctx.enterApp(name);
        } catch (e) {
            console.error(e);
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

    const showClosed = () => {
        frame(
            "Accounts aren't open yet",
            "This network isn't creating new accounts right now.",
            2,
        );
        links(guestLink);
    };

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

    // Leaves the sign-up that is in progress and goes back to the first
    // screen. `why` is said there, when leaving was not the visitor's
    // choice.
    //
    // A passkey is thrown away (the password manager is told to, where the
    // browser can) only when it is certain that it opens nothing:
    //   - it was made for the pending name in this sign-up (`pendingMade`),
    //     so it is not one carried over from before the chain was started
    //     again, nor an account's; and
    //   - no account has that name and the sign-up service has issued no
    //     creation that could still make one, or the passkey itself was
    //     asked and the account of that name is not its (`notTheirs`).
    // An account of that name may be the visitor's own, created from a
    // page that did not finish; then this passkey is the only way in to
    // it. If the chain or the service cannot be asked, nothing is thrown
    // away.
    const startOver = async (why?: { name: string; problem?: string }, notTheirs = false) => {
        const device = loadDevice();
        const made = device.pendingMade;
        let orphan = made && made === ctx.session.credentialId ? made : undefined;
        if (orphan && !notTheirs) {
            const [record, status] = await Promise.all([
                device.pendingName
                    ? fetchRecord(net.siblingOrigin("auth-sig"), device.pendingName, net.token).catch(
                          () => "unknown" as const,
                      )
                    : ("unknown" as const),
                api<Status>("/status").catch(() => undefined),
            ]);
            // Kept unless no account has the name and none is on its way:
            // a creation the sign-up service issued for this visitor may
            // still land, and then this passkey is that account's.
            if (record !== undefined || !status || status.link?.pending) orphan = undefined;
        }
        const removed =
            !!orphan &&
            canDiscardPasskey() &&
            (await discardPasskey(orphan).then(
                () => true,
                (e) => {
                    console.warn(e);
                    return false;
                },
            ));
        dropPendingName();
        await dropHeld();
        clearGuestSession();
        if (why) {
            const said: StartedOver = {
                ...why,
                passkey: removed ? "removed" : orphan ? "left" : "kept",
            };
            window.sessionStorage.setItem(STARTED_OVER_KEY, JSON.stringify(said));
        }
        window.location.replace(
            `${window.location.pathname}?${new URLSearchParams({ app: ctx.app, path: ctx.path })}`,
        );
    };

    // One button for the name picked on the first screen, and the way back
    // to that screen. Never a form for another name here: this session's
    // passkey was made for this one.
    const showPicked = (title: string, lede: string, button: string, run: () => void) => {
        frame(title, lede, 3);
        const list = $("acct-list");
        list.textContent = "";
        const go = document.createElement("button");
        go.type = "button";
        go.className = "si-btn si-primary";
        go.textContent = button;
        go.addEventListener("click", run);
        list.append(go);
        list.hidden = false;
        links(guestLink, { label: "Use a different name", run: () => void startOver() });
    };

    // Creating the account that was named on the first screen failed, or
    // the network could not be asked about the name: the same name again.
    // (Reached only with a provider sign-in behind it.)
    const showCreatePicked = (picked: string) =>
        showPicked(
            `Create ${picked}`,
            `Your passkey for ${picked} is made and you are verified. ${picked} has not been created yet.`,
            `Create ${picked}`,
            () => {
                creator = undefined;
                void create(picked);
            },
        );

    // The name picked on the first screen cannot be had: an account has it
    // now, or the network no longer allows it. An account of that name may
    // be the visitor's own, created from this page a moment ago without
    // the page getting to the end (a slow block and a reload, a closed
    // tab). Only the passkey can say, so it is asked before anything is
    // thrown away: if it derives the account's key the account is theirs
    // and they are signed in to it. Only when the chain says it is not
    // theirs is the passkey of no use, and they start again.
    const mineOrTaken = async (picked: string, problem?: string) => {
        notice();
        let unlocked: Unlocked | undefined;
        try {
            unlocked = await ctx.unlock(
                "Checking " + picked,
                `Confirm with the passkey you made for ${picked}.`,
                picked,
                true,
            );
            const found = await keysFor(net, unlocked, picked);
            if (!found) return await startOver({ name: picked, problem }, true);
            found.keys.ownerSecret.fill(0);
            if (found.record.state !== "normal") {
                // Theirs, but paused or frozen: the manage step says what
                // can be done.
                await claimByName(net, unlocked, picked);
                ctx.go("manage", { account: picked });
                return;
            }
            await settle(unlocked, picked, found.keys);
        } catch (e) {
            // Not checked (the chain, or the passkey): nothing is thrown
            // away, and the same question can be asked again.
            showPicked(
                `${picked} is an account now`,
                `If you created ${picked} a moment ago, confirm with the passkey you made for it and you'll be signed in. If somebody else has it, you'll be asked for another name.`,
                "Check with my passkey",
                () => void mineOrTaken(picked, problem),
            );
            notice(
                ctx.isCancelled(e)
                    ? undefined
                    : `Could not check whether ${picked} is yours. ` +
                          (e instanceof Error ? e.message : "Try again."),
            );
        } finally {
            unlocked?.wipe();
        }
    };

    const showProviders = (status: Status) => {
        // The name was picked on the first screen and its passkey made:
        // this step is about that account, and says so.
        const picked = loadDevice().pendingName;
        frame(
            picked ? `Create ${picked}` : "Create your account",
            (picked ? `Your passkey for ${picked} is made. Now` : "First,") +
                " show you're a real person. We only keep your public handle, to give each person one account.",
            2,
        );
        providerButtons(status, (p) => void startProvider(p, {}));
        links(
            guestLink,
            // Another name is another account, with its own passkey.
            { label: "Use a different name", run: () => void startOver() },
            { label: "Recover an account", run: () => ctx.go("account", { intent: "recover" }) },
            { label: "Import an account with its key", run: () => ctx.go("account", { intent: "import" }) },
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
        new URLSearchParams({ app: ctx.app, path: ctx.path, ...extra }).toString();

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
        keys: ReturnType<typeof accountKeys>,
    ) => {
        ctx.working("Signing you in", `as ${name}`);
        const entry = { name, ownerSeq: keys.owner.seq, activeSeq: keys.active.seq };
        try {
            await adoptFor(ctx.app, name, keys.activePem);
        } catch (e) {
            console.error(e);
            throw new Error(
                `Your account ${name} exists, but this browser could not be signed in to it. Try again from Recover an account.`,
            );
        }
        rememberOnDevice(entry, true);
        // The passkey that made the keys is this account's passkey.
        noteCredential(name, unlocked.credentialId);
        $("done-detail").textContent = `You're ${name} now`;
        ctx.show("done");
        await new Promise((r) => setTimeout(r, 900));
        await ctx.enterApp(name, true);
    };

    // Who creates the account: the network's sponsor, for a visitor a
    // sign-in provider vouched for, or one of the visitor's own accounts.
    let creator: string | undefined;

    const create = async (name: string) => {
        notice();
        let unlocked: Unlocked | undefined;
        let keys: ReturnType<typeof accountKeys> | undefined;
        try {
            unlocked = await ctx.unlock(
                "Confirm with your passkey",
                `Your passkey makes the keys for ${name}.`,
                name,
                true,
            );
            keys = accountKeys(unlocked.chainId, unlocked.root, name, 0n, 0n);
            ctx.working("Creating your account", `Reserving ${name}`);
            try {
                if (creator) {
                    // The page acts as the creating account for this one call.
                    await loginFor("supervisor", creator);
                    await callPlugin({
                        service: "auth-sig",
                        plugin: "plugin",
                        intf: "actions",
                        method: "createAccountWith",
                        params: [name, keys.owner.key, 0, keys.active.key, 0],
                    });
                } else {
                    const reply = await api<{ transaction: string }>("/create", {
                        name,
                        owner: keys.owner,
                        active: keys.active,
                    });
                    await pushPrepared(transact, reply.transaction);
                }
            } catch (e) {
                throw new Error(
                    "The network did not create the account: " +
                        ((e as Error)?.message ?? String(e)),
                );
            }
            await untilVisible(name, keys.owner.key);
            await settle(unlocked, name, keys);
        } catch (e) {
            await refresh();
            report(e);
        } finally {
            keys?.ownerSecret.fill(0);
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
            unlocked = await ctx.unlock(
                "Confirm with your passkey",
                `It makes the signing key ${name} will use here.`,
                name,
            );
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
                    found.keys.ownerSecret.fill(0);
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
                    found.keys.ownerSecret.fill(0);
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
                const keys = accountKeys(
                    unlocked.chainId,
                    unlocked.root,
                    name,
                    record.owner.seq + 1n,
                    0n,
                );
                try {
                    ctx.working("Releasing " + name, "Installing your new keys");
                    const reply = await api<{ transaction: string }>("/partner/unfreeze", {
                        account: name,
                        owner: keys.owner,
                        active: keys.active,
                    });
                    await pushPrepared(transact, reply.transaction);
                    await untilVisible(name, keys.owner.key);
                    await settle(unlocked, name, keys);
                } finally {
                    keys.ownerSecret.fill(0);
                }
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

    // Whether the name picked on the first screen has been tried in this
    // visit, so a failure shows the form instead of trying again.
    let triedPicked = false;

    // Shows whatever comes next for this guest.
    const refresh = async () => {
        if (intent === "recover") return showRecoverName();
        if (intent === "import") return showImport(params.get("convert") === "1");
        // What this browser lists is checked against the chain before it
        // is offered: an account that is gone, or whose keys were replaced
        // since the last sign-in, is not a way in.
        await recheckDevice(net);
        if (intent !== "new" && loadDevice().accounts.length) return showChooser();
        const status = await api<Status>("/status");
        const device = loadDevice();
        const held = heldAccounts();
        // One account creates the next; with several, the visitor says
        // which. Each is first asked what it would pay for the new
        // account's fuel, and whether it has it.
        const ownAccount = async () => {
            ctx.working("One moment");
            const fuels = await fuelsFor(held);
            return wantedName
                ? showCreateNamed(wantedName, held, fuels)
                : held.length > 1
                  ? showCreators(held, fuels)
                  : showName(held[0], fuels.get(held[0]));
        };
        if (status.link?.account) {
            // The provider sign-in already has its account. If this browser
            // does not hold it yet, bring it here first.
            if (!device.accounts.some((a) => a.name === status.link!.account)) {
                return recover(status.link.account, false);
            }
            // A further account is created by one the visitor already has.
            if (held.length) return ownAccount();
            return showChooser();
        }
        if (intent === "new" && held.length && !status.link) return ownAccount();
        if (!status.open) return showClosed();
        if (status.link) {
            // Back from the provider. The visitor named the account on the
            // first screen, and this session's passkey was made for that
            // name: its user id and its label in the password manager say
            // so, for good. So the account is created under that name
            // without asking again, and under no other. If the name cannot
            // be had any more (someone took it meanwhile), another name is
            // another account with a passkey of its own: back to the first
            // screen, which says why.
            const picked = loadDevice().pendingName;
            if (!picked) return startOver();
            if (!NAME_RULE.test(picked) || picked.endsWith("-")) {
                return mineOrTaken(picked, "It is not a name a new account can have.");
            }
            const reply = await availability(picked).catch(() => undefined);
            if (reply && !reply.ok) return mineOrTaken(picked, reply.problem);
            if (reply && !triedPicked) {
                triedPicked = true;
                creator = undefined;
                return create(picked);
            }
            // Creating it failed, or the network could not be asked.
            return showCreatePicked(picked);
        }
        if (status.providers.length === 0) return showClosed();
        return showProviders(status);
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
        // "switch": the app's own menu asks for one of the accounts the app
        // has been entered as before (the list it showed is that record).
        // It is entered as it without the chooser. For any other name the
        // chooser is shown: an app is never made an account the visitor
        // has not chosen for it. Said once: a reload shows the chooser.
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
            await enter(switchTo);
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
                notePasskey({ pendingName: failed });
                await refresh();
                notice(
                    `${failed} is not an account on this network any more, so this browser no longer offers it. Your passkey still works: you can create ${failed} again here, or pick another name.`,
                );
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
        await refresh().catch(() => showClosed());
        report(e);
    }
};
