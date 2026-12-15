// Managing accounts: their state, the actions only the owner key may take,
// and what this visitor has used.
//
// Every action here asks for the passkey, derives the account's owner key,
// signs one transaction with it and wipes it (gofractally/psibase#2275,
// sections 4 and 5).
import { noteRelogin } from "./switch-sent";
import { enterParams } from "./enter";
import { type KeySpec, publicKeyPem } from "./key-format";
import { type KeyUse, keyId, keyName } from "./key-id";
import { ANY_NAME_RULE, type PageContext, el, linkButton, setLinks } from "./context";
import {
    type ChainRecord,
    adoptFromVault,
    dropFromDevice,
    fetchRecord,
    forgetAccount,
    keysFor,
    loadDevice,
    noteTerminal,
    rememberOnDevice,
    sameKey,
} from "./device";
import { clearFast, fastApps, setFast } from "./fast-switch";
import { backToDock, fromDock, inDock, leave, sendToTab, takeDockAction, takeNotice, topAddress } from "./in-dock";
import { pushAsOwnerToBlock } from "./owner-tx";
import { type AccountKeys, type Unlocked, accountKeys, terminalNote, toExportKeyPage } from "./passkey";

// What x-usage reports for the caller (packages/local/XUsage). The node
// measures by connection identity: the account a login token names,
// otherwise the address.
interface Usage {
    enabled: boolean;
    identity: string;
    usage?: {
        total: {
            requests: number | string;
            bytesIn: number | string;
            bytesOut: number | string;
            requestNs: number | string;
        };
    } | null;
}

const duration = (seconds: number) =>
    seconds % 86400 === 0
        ? `${seconds / 86400} day${seconds === 86400 ? "" : "s"}`
        : `${Math.round(seconds / 3600)} hours`;

const bytes = (n: number) =>
    n < 1024 ? `${n} B` : n < 1048576 ? `${(n / 1024).toFixed(1)} KB` : `${(n / 1048576).toFixed(1)} MB`;

const when = (date?: Date) =>
    date ? date.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" }) : "";

export const runManageStep = async (ctx: PageContext) => {
    const { $, net } = ctx;
    const authOrigin = net.siblingOrigin("auth-sig");
    const body = $("mg-body");
    let selected =
        new URLSearchParams(window.location.search).get("account") ??
        loadDevice().current ??
        "";

    const notice = (message?: string) => {
        const node = $("mg-notice");
        node.hidden = !message;
        node.textContent = message ?? "";
    };

    const sponsor = await fetch(`${net.siblingOrigin("x-signup")}/status`, {
        headers: { Authorization: `Bearer ${net.token}` },
    })
        .then((r) => r.json())
        .then((s: { inviter?: string | null }) => s.inviter ?? undefined)
        .catch(() => undefined);

    const partnerName = (partner?: string) =>
        !partner ? "none" : partner === sponsor ? `${partner} (this network's sign-up service)` : partner;

    /**
     * Runs one owner-key action: passkey, owner key, the action, wipe. `run`
     * gets the keys the chain currently holds for the account.
     */
    const asOwner = async (
        name: string,
        why: string,
        run: (
            unlocked: Unlocked,
            keys: AccountKeys,
            record: ChainRecord,
        ) => Promise<string | void>,
        /** Which action this is, to be carried on after the passkey was used on the vault's page. */
        what: string,
        arg?: string,
    ) => {
        // (In the dock's frame nothing is done with a passkey: the choice goes to this page in the tab. in-dock.ts.)
        if (inDock) return void sendToTab({ what, account: name, ...(arg !== undefined ? { arg } : {}) });
        notice();
        let unlocked: Unlocked | undefined;
        let message: string | void = undefined;
        try {
            unlocked = await ctx.unlock("Confirm with your passkey", why, name, { what, account: name, arg });
            const found = await keysFor(net, unlocked, name);
            if (!found || !found.ownsIt) {
                throw new Error(
                    `This passkey does not hold the owner key of ${name}. Whoever holds it makes this change.`,
                );
            }
            ctx.working("Working", why);
            message = await run(unlocked, found.keys, found.record);
            // Queries can trail the transaction by a block.
            await new Promise((r) => setTimeout(r, 1200));
        } catch (e) {
            if (!ctx.isCancelled(e)) {
                message = e instanceof Error ? e.message : "Something went wrong.";
            }
        } finally {
            unlocked?.wipe();
        }
        await render();
        notice(message || undefined);
    };

    const owner = (name: string, keys: AccountKeys, method: string, data: unknown) =>
        pushAsOwnerToBlock(net, name, keys, [{ method, data }]);

    // The auth service reads a key in an action's JSON as PEM text.
    const spec = (k: KeySpec) => ({ key: publicKeyPem(k.key), seq: k.seq });

    // -------------------------------------------------------- actions

    const rotateActive = (name: string) =>
        asOwner(name, "Replacing the key your devices sign with.", async (unlocked, keys, record) => {
            const seq = record.active.seq + 1n;
            const next = await accountKeys(unlocked, name, record.owner.seq, seq);
            await owner(name, keys, "setActive", { active: spec(next.active) });
            await new Promise((r) => setTimeout(r, 1200));
            const entry = { name, ownerSeq: keys.owner.seq, activeSeq: seq.toString() };
            await adoptFromVault("supervisor", unlocked, name, { owner: keys.owner, active: next.active });
            rememberOnDevice(entry, false);
            return `Other devices can no longer sign as ${name}. They get the new key the next time they sign in with your passkey.`;
        }, "rotate");

    const pause = (name: string) =>
        asOwner(name, `Pausing ${name}.`, async (_u, keys, record) => {
            await owner(name, keys, "pause", {});
            return `${name} is paused for ${duration(record.pauseSeconds)}. Nothing can be done as ${name} until then, unless its recovery partner ends the pause.`;
        }, "pause");

    const freeze = (name: string) =>
        asOwner(name, `Freezing ${name}.`, async (_u, keys) => {
            await owner(name, keys, "freeze", {});
            dropHeld(name);
            return `${name} is frozen. Only its recovery partner can release it, with new keys.`;
        }, "freeze");

    const changePartner = (name: string, partner: string) =>
        asOwner(name, `Asking to make ${partner} the recovery partner.`, async (_u, keys, record) => {
            await owner(name, keys, "requestPartnerChange", { partner });
            return `Requested. ${name} is paused until ${partnerName(record.partner)} approves, or for ${duration(record.pauseSeconds)} if they do not.`;
        }, "partner", partner);

    const proposeKeys = (name: string) =>
        asOwner(name, `Sending new keys for ${name} to its recovery partner.`, async (unlocked, keys, record) => {
            const fresh = await accountKeys(unlocked, name, record.owner.seq + 1n, 0n);
            await owner(name, keys, "proposeRecovery", {
                owner: spec(fresh.owner),
                active: spec(fresh.active),
            });
            return `Sent. When ${partnerName(record.partner)} approves, use Recover an account to bring ${name} back to this browser.`;
        }, "propose");

    // A paused or frozen account cannot sign, so this browser's key for it
    // is of no use until it is released.
    const dropHeld = (name: string) => {
        const entry = loadDevice().accounts.find((a) => a.name === name);
        if (entry) rememberOnDevice(entry, false, false);
    };

    // --------------------------------------------------------- export
    //
    // The account's signing (active) key as an ordinary key file, for the
    // command-line tool, a bot, or signing when no browser is at hand
    // (gofractally/psibase#2275, use case U10). The key is the vault's: it
    // is shown on the vault's own page, after the passkey is used there,
    // and comes to no other page. The visitor returns here.
    const exportKey = async (name: string) => {
        if (inDock) return void sendToTab({ what: "export", account: name });
        notice();
        try {
            const record = await fetchRecord(authOrigin, name, net.token);
            if (!record) throw new Error(`${name} could not be read.`);
            await toExportKeyPage(name, record.owner.seq, record.active.seq, topAddress().href);
        } catch (e) {
            notice(e instanceof Error ? e.message : "Something went wrong.");
        }
    };

    const remove = async (name: string) => {
        ctx.working("Removing " + name, "from this browser");
        await forgetAccount(name).catch((e) => console.warn(e));
        dropFromDevice(name);
        selected = loadDevice().current ?? "";
        await render();
        notice(`${name} is no longer on this browser. Your passkey can bring it back.`);
    };

    // ---------------------------------------------------------- views

    const action = (label: string, hint: string, run: () => void, danger = false) => {
        const button = el("button", {
            class: "si-btn si-ghost" + (danger ? " si-danger" : ""),
            text: label,
            type: "button",
        });
        // Dangerous actions take a second click.
        let armed = !danger;
        button.addEventListener("click", () => {
            if (!armed) {
                armed = true;
                button.textContent = `${label} — click again to confirm`;
                return;
            }
            run();
        });
        return el("div", { class: "si-action" }, button, el("p", { class: "si-hint", text: hint }));
    };

    const row = (label: string, value: string) =>
        el("div", { class: "si-row" }, el("span", { text: label }), el("strong", { text: value }));

    // THE ACCOUNT'S KEYS, as a small table: "Key Name" (what the key does and
    // its number on the chain, key-id.ts) and "Key ID" (the key's short id, the one
    // every screen shows for it, as a button: pressed, the whole public key is
    // shown under it, to select or copy; pressed again, it is put away).
    // The keys are the ones the chain's record of the account has: the one
    // its devices sign with, and the owner key.
    const keysTable = (record: ChainRecord) => {
        const table = el("table", { class: "si-keys" });
        table.setAttribute("data-testid", "keys");
        // (The whole width of the panel, where the facts are laid in two columns: a key shown in full needs it.)
        table.style.cssText = "grid-column:1 / -1;width:100%;border-collapse:collapse;text-align:left;margin:0.5rem 0";
        const head = el("tr", {}, el("th", { text: "Key Name" }), el("th", { text: "Key ID" }));
        for (const th of Array.from(head.children) as HTMLElement[]) {
            th.setAttribute("scope", "col");
            th.style.cssText = "font-weight:600;padding:0.25rem 0.5rem 0.25rem 0";
        }
        table.append(el("thead", {}, head));
        const uses: [KeyUse, ChainRecord["active"]][] = [
            ["signing", record.active],
            ["owner", record.owner],
        ];
        for (const [use, key] of uses) {
            const name = keyName(use, key.seq);
            const id = keyId(key.key);
            const button = el("button", { class: "si-link", type: "button", text: id.short ? `(${id.short})` : "(show)" });
            button.setAttribute("data-testid", `key-id-${use}`);
            button.setAttribute("aria-expanded", "false");
            button.setAttribute("aria-label", `Show the full key for ${name}`);
            const full = el("pre", { text: id.full.trim() });
            full.setAttribute("data-testid", `key-full-${use}`);
            full.style.cssText = "white-space:pre-wrap;word-break:break-all;user-select:all;margin:0.25rem 0;font-size:0.8em";
            const copy = el("button", { class: "si-link", type: "button", text: "Copy" });
            copy.setAttribute("data-testid", `key-copy-${use}`);
            copy.setAttribute("aria-label", `Copy the full key for ${name}`);
            copy.addEventListener("click", () => {
                void navigator.clipboard?.writeText(id.full).then(
                    () => (copy.textContent = "Copied"),
                    () => (copy.textContent = "Select the key above to copy it"),
                );
            });
            const shown = el("div", {}, full, copy);
            shown.hidden = true;
            button.addEventListener("click", () => {
                shown.hidden = !shown.hidden;
                button.setAttribute("aria-expanded", String(!shown.hidden));
                button.setAttribute("aria-label", `${shown.hidden ? "Show" : "Hide"} the full key for ${name}`);
                if (shown.hidden) copy.textContent = "Copy";
            });
            const nameCell = el("td", { text: name });
            const idCell = el("td", {}, button);
            for (const cell of [nameCell, idCell]) cell.style.cssText = "padding:0.25rem 0.5rem 0.25rem 0;vertical-align:top";
            nameCell.style.whiteSpace = "nowrap";
            idCell.style.width = "100%";
            // (The key in full has a row of its own, the table's width: a line of it is 64 characters.)
            const fullCell = el("td", {}, shown);
            fullCell.colSpan = 2;
            fullCell.style.padding = "0";
            // One body for each key: its row, and the row its full text is shown in
            const group = el("tbody", {}, el("tr", {}, nameCell, idCell), el("tr", {}, fullCell));
            group.setAttribute("data-key", use);
            table.append(group);
        }
        return table;
    };

    const stateText = (record: ChainRecord) => {
        if (record.state === "frozen") return "Frozen";
        if (record.state === "paused") return `Paused until ${when(record.stateUntil)}`;
        return "In use";
    };

    const pendingText = (record: ChainRecord) => {
        const p = record.pending;
        if (!p) return undefined;
        if (p.kind === "partner") return `Recovery partner → ${partnerName(p.partner)}`;
        if (p.kind === "ownerKeys") return "New owner key";
        return `Pause ${duration(p.pauseSeconds ?? record.pauseSeconds)}, freeze window ${duration(p.freezeSeconds ?? record.freezeSeconds)}`;
    };

    // The account's everyday controls are on the first tab; pausing,
    // freezing and the recovery partner are kept apart on the second, so
    // nobody meets them by accident.
    let tab: "account" | "security" | undefined;

    const detail = (name: string, record: ChainRecord) => {
        const troubled = record.state !== "normal";
        // An account that is paused or frozen opens on what can be done about it.
        const shown = tab ?? (troubled ? "security" : "account");
        const panel = el("div", { class: "si-panel" });
        const tabs = el("div", { class: "si-tabs" });
        for (const [id, label] of [
            ["account", "Account"],
            ["security", "Security"],
        ] as const) {
            const button = el("button", {
                class: "si-tab" + (shown === id ? " si-current" : ""),
                text: label,
                type: "button",
            });
            if (id === "security" && troubled) {
                button.append(el("span", { class: "si-flag", text: "●" }));
            }
            button.addEventListener("click", () => {
                tab = id;
                notice();
                void render();
            });
            tabs.append(button);
        }
        const facts = el("div", { class: "si-facts" });
        // The actions sit side by side where there is room for them.
        const box = el("div", { class: "si-actions" });
        panel.append(el("h2", { class: "si-panel-title", text: name }), tabs, facts, box);

        const sponsored = !!sponsor && record.partner === sponsor;
        const release = () => ctx.go("account", { intent: "recover", account: name });
        const imported =
            loadDevice().accounts.find((a) => a.name === name)?.source === "imported";

        if (shown === "account" && imported) {
            // On a key from a file: this browser can sign, and that is all.
            facts.append(
                row("State", stateText(record)),
                row("Signing key", "Imported from a key file"),
                keysTable(record),
                el("p", {
                    class: "si-hint",
                    text: `This key was not made by your passkey. It is kept in this browser only: your passkey cannot bring it back on another device, and the owner key decides everything else about ${name}.`,
                }),
            );
            box.append(
                action(
                    "Change it to your passkey",
                    "Gives your passkey the account's signing key, so it follows you to other devices. Needs the owner key once. The imported key then stops signing for this account.",
                    () => ctx.go("account", { intent: "import", account: name, convert: "1" }),
                ),
            );
            panel.append(
                el(
                    "p",
                    { class: "si-below" },
                    linkButton("Remove from this browser", () => void remove(name)),
                ),
            );
            return panel;
        }

        if (shown === "account") {
            facts.append(
                row("State", stateText(record)),
                keysTable(record),
            );
            // This browser knows the account and has no key for it, though
            // the account is in use: its keys were replaced on another
            // device. Said, with the way to put it right.
            if (loadDevice().accounts.find((a) => a.name === name)?.held === false && record.state === "normal") {
                facts.append(
                    el("p", {
                        class: "si-hint",
                        text: `The keys of ${name} were replaced on another device, so this browser can no longer sign as ${name}.`,
                    }),
                    linkButton(`Log in to ${name} with its passkey`, () => {
                        noteRelogin(ctx.app, name);
                        leave(
                            `${window.location.pathname}?${new URLSearchParams({ app: ctx.app, path: ctx.path, ...enterParams(), relogin: name, why: "replaced" })}`,
                        );
                    }),
                );
            }
            // This signing key was sealed for a terminal from this browser
            // (on the vault's page, Vault cli-login/page.ts; noted above
            // from what the vault says). Whether it arrived this browser cannot
            // know, so that is not said; if it did, the terminal holds
            // the key until it is replaced.
            const terminal = loadDevice().accounts.find((a) => a.name === name)?.terminal;
            if (terminal && terminal.activeSeq === record.active.seq.toString()) {
                facts.append(
                    row("Terminal", `Key handed over ${when(new Date(terminal.at * 1000))}`),
                    el("p", {
                        class: "si-hint",
                        text: `This signing key was sealed for a terminal from this browser. If it reached that terminal, the terminal can act as ${name} until the key is replaced: "Sign out other devices" does that.`,
                    }),
                );
            }
            if (!troubled) {
                box.append(
                    action(
                        "Sign out other devices",
                        "Replaces the key devices sign with. Use it if a device was lost.",
                        () => void rotateActive(name),
                    ),
                    action(
                        "Export signing key",
                        "A key file for the command-line tool or a bot. It can sign as this account but cannot change who controls it.",
                        () => void exportKey(name),
                    ),
                );
            } else {
                facts.append(
                    el("p", {
                        class: "si-hint",
                        text: `Nothing can be done as ${name} for now. See Security.`,
                    }),
                );
            }
            panel.append(
                el(
                    "p",
                    { class: "si-below" },
                    linkButton("Remove from this browser", () => void remove(name)),
                ),
            );
            return panel;
        }

        facts.append(
            row("Recovery partner", partnerName(record.partner)),
            row("State", stateText(record)),
            row("Pause length", duration(record.pauseSeconds)),
            row("Freeze window", duration(record.freezeSeconds)),
        );
        const pending = pendingText(record);
        if (pending) {
            facts.append(
                row("Waiting", pending),
                el("p", {
                    class: "si-hint",
                    text: `Takes effect ${when(record.stateUntil)}, or as soon as the recovery partner approves.`,
                }),
            );
        }

        if (record.state === "normal") {
            box.append(
                action(
                    "Pause this account",
                    `Stops everything for ${duration(record.pauseSeconds)}. Use it when you are not sure what happened.`,
                    () => void pause(name),
                    true,
                ),
                action(
                    "Freeze this account",
                    record.partner
                        ? `Stops everything until ${partnerName(record.partner)} releases it with new keys.`
                        : "This account has no recovery partner: a freeze would be permanent.",
                    () => void freeze(name),
                    true,
                ),
            );
            const form = el("form", { class: "si-inline" });
            const input = el("input", { class: "si-input" });
            input.placeholder = "new partner's account";
            input.maxLength = 10;
            input.autocapitalize = "none";
            input.spellcheck = false;
            const submit = el("button", {
                class: "si-btn si-ghost",
                text: "Change recovery partner",
                type: "submit",
            });
            form.append(input, submit);
            form.addEventListener("submit", (e) => {
                e.preventDefault();
                const partner = input.value.trim().toLowerCase();
                if (!ANY_NAME_RULE.test(partner) || partner === name) {
                    notice("Enter the name of another account.");
                    return;
                }
                void changePartner(name, partner);
            });
            box.append(
                el(
                    "div",
                    { class: "si-action" },
                    form,
                    el("p", {
                        class: "si-hint",
                        text: `Pauses the account until the current partner approves, or for ${duration(record.pauseSeconds)}.`,
                    }),
                ),
            );
        } else if (record.state === "paused") {
            box.append(
                action(
                    "Freeze this account",
                    "Use this if you did not ask for the pause or the change that is waiting.",
                    () => void freeze(name),
                    true,
                ),
            );
            if (sponsored) {
                box.append(
                    action(
                        record.pending ? "Approve now" : "End the pause now",
                        "Sign in the way you did when you created the account, and the sign-up service releases it.",
                        release,
                    ),
                );
            } else if (record.partner) {
                box.append(
                    el("p", {
                        class: "si-hint",
                        text: `${record.partner} can approve or end this early from their recovery page.`,
                    }),
                );
            }
        } else if (sponsored) {
            box.append(
                action(
                    "Recover this account",
                    "Sign in the way you did when you created the account; your passkey then makes new keys.",
                    release,
                ),
            );
        } else if (record.partner) {
            box.append(
                action(
                    "Send new keys to the recovery partner",
                    `${record.partner} approves them from their recovery page.` +
                        (record.recoveryRequests.length
                            ? ` ${record.recoveryRequests.length} request${record.recoveryRequests.length === 1 ? " is" : "s are"} waiting.`
                            : ""),
                    () => void proposeKeys(name),
                ),
            );
        } else {
            box.append(
                el("p", { class: "si-hint", text: "No recovery partner: this freeze is permanent." }),
            );
        }
        return panel;
    };

    const usageLine = async () => {
        try {
            const res = await fetch(`${net.siblingOrigin("x-usage")}/me`, {
                headers: { Authorization: `Bearer ${net.token}` },
            });
            if (!res.ok) return undefined;
            const u = (await res.json()) as Usage;
            if (!u.enabled) return undefined;
            const t = u.usage?.total;
            const n = (v: number | string | undefined) => Number(v ?? 0);
            return el(
                "div",
                { class: "si-panel" },
                el("p", { class: "si-label", text: "What you have used on this node" }),
                row("Counted as", u.identity),
                row("Requests", n(t?.requests).toLocaleString()),
                row("Time", `${(n(t?.requestNs) / 1e6).toFixed(1)} ms`),
                row("Sent / received", `${bytes(n(t?.bytesIn))} / ${bytes(n(t?.bytesOut))}`),
                el("p", {
                    class: "si-hint",
                    text: "Totals only. Nothing is charged for yet.",
                }),
            );
        } catch {
            return undefined;
        }
    };

    // "Fast account switching": the apps the visitor told the switching
    // page not to ask about again (fast-switch.ts), each with a way to
    // take that back, and one for all of them. Nothing here turns it on:
    // that is said per app, on the switching page, when it asks.
    const fastSwitching = () => {
        const apps = fastApps();
        if (!apps.length) return undefined;
        const panel = el(
            "div",
            { class: "si-panel" },
            el("p", { class: "si-label", text: "Fast account switching" }),
            el("p", {
                class: "si-hint",
                text: "These apps switch between the accounts you use with them without asking first.",
            }),
        );
        panel.dataset.testid = "fast-switching";
        for (const app of apps) {
            const line = el(
                "div",
                { class: "si-row" },
                el("span", { text: `${app}.${ctx.rootName}` }),
                linkButton("Turn off", () => {
                    setFast(app, false);
                    void render();
                }),
            );
            line.dataset.app = app;
            panel.append(line);
        }
        panel.append(
            el(
                "p",
                { class: "si-below" },
                linkButton("Turn off for every app", () => {
                    clearFast();
                    void render();
                }),
            ),
        );
        return panel;
    };

    const render = async () => {
        const device = loadDevice();
        $("mg-title").textContent = "Your accounts";
        $("mg-lede").textContent = device.accounts.length
            ? "Each account has its own keys, all made by your passkey."
            : "This browser has no accounts yet.";
        if (!device.accounts.some((a) => a.name === selected)) {
            selected = device.current ?? device.accounts[0]?.name ?? "";
        }
        // Two columns on a wide screen: the accounts and usage on the left,
        // the selected account on the right. One column on a narrow one.
        const side = el("div", { class: "si-stack" });
        const main = el("div", { class: "si-stack" });
        for (const account of device.accounts) {
            const record = await fetchRecord(authOrigin, account.name, net.token).catch(
                () => undefined,
            );
            const open = account.name === selected;
            // A terminal is signed in on the vault's page, where the key
            // is; the vault says whether this account's signing key was
            // sealed for one, and it is noted here if it is still the
            // account's key (the row below reads the note).
            if (open && record) {
                const note = await terminalNote(account.name);
                if (note.at && note.publicKey && sameKey(note.publicKey, record.active.key))
                    noteTerminal(account.name, record.active.seq.toString(), note.at);
            }
            const head = el(
                "button",
                { class: "si-acct" + (open ? " si-open" : ""), type: "button" },
                el("span", { class: "si-avatar", text: account.name[0].toUpperCase() }),
                el(
                    "span",
                    { class: "si-dest-text" },
                    el("span", { class: "si-dest-host", text: account.name }),
                    el("span", {
                        class: "si-dest-label",
                        text: record ? stateText(record) : "Not found on the network",
                    }),
                ),
            );
            head.addEventListener("click", () => {
                if (open) return;
                selected = account.name;
                tab = undefined;
                notice();
                void render();
            });
            side.append(head);
            if (open && record) {
                main.append(detail(account.name, record));
            }
        }
        const usage = await usageLine();
        if (usage) side.append(usage);
        const fast = fastSwitching();
        if (fast) side.append(fast);
        body.replaceChildren(side, ...(main.childElementCount ? [main] : []));
        // The way out comes first: back to the app this page was opened
        // from, and home to the network.
        const home = `${window.location.protocol}//${window.location.host.split(".").slice(1).join(".")}/`;
        const toApp = () => window.location.assign(net.siblingOrigin(ctx.app) + ctx.path);
        setLinks($("mg-below"), [
            // (In the dock's frame the dock's bar is the way back and the way home: nothing of it is drawn here.)
            ...(inDock
                ? []
                : ctx.app === "www"
                ? [{ label: `Home (${ctx.rootName})`, run: toApp }]
                : [
                      { label: `Return to ${ctx.app}`, run: toApp },
                      { label: `Home (${ctx.rootName})`, run: () => window.location.assign(home) },
                  ]),
            { label: "Choose an account", run: () => ctx.go("account") },
            { label: "Recover an account", run: () => ctx.go("account", { intent: "recover" }) },
        ]);
        ctx.show("manage");
    };

    await render();
    // In the dock's frame: what this page, in a tab of its own, did with the passkey just now (in-dock.ts).
    if (inDock) notice(takeNotice());

    // The visitor chose one of the actions above, was sent to the vault's
    // page for the passkey, and is back with it used: the action is carried
    // on. It is the one they chose (and, for the ones that take a second
    // click, confirmed) on this page in this tab; a link cannot bring one.
    // (Or chose it in the dock's frame a moment ago, and the dock brought the tab here to have it done: in-dock.ts.)
    const carried = ctx.carried() ?? takeDockAction();
    if (carried && loadDevice().accounts.some((a) => a.name === carried.account)) {
        selected = carried.account;
        const name = carried.account;
        if (carried.what === "rotate") await rotateActive(name);
        else if (carried.what === "pause") await pause(name);
        else if (carried.what === "freeze") await freeze(name);
        else if (carried.what === "propose") await proposeKeys(name);
        else if (carried.what === "partner" && carried.arg && ANY_NAME_RULE.test(carried.arg))
            await changePartner(name, carried.arg);
        else if (carried.what === "export") await exportKey(name);
    }
    // REACHED FROM THE DOCK'S FRAME, by way of the vault's page: what was chosen there is done (or was given up),
    // and the visitor is returned to the dock with what there is to say. Nothing more is asked in this tab.
    if (fromDock()) {
        const said = $("mg-notice");
        backToDock(said.hidden ? undefined : (said.textContent ?? undefined));
    }
};
