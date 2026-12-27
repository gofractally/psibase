import { desktopNotices } from "./desktop-notices";
import type { MentionSummary } from "./mention-groups";
import { accountNamePattern } from "../../../../shared-ui/lib/account-form";
import { grant, features, maxPeople, type Decision, type Exceptions, type Feature, type Privacy } from "./peer-privacy";
import type { PeerPermission } from "./peer-permission";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];
type Context = {
    control(): PeerPermission;
    user(): string;
    appName(app: string): string;
    mark(app: string): HTMLElement;
    check(app: string, account: string): void;
    open(app: string, group?: Uint8Array): void;
    settings(): void;
};

const words: Record<Feature, string> = {
    receive: "Messages and calls",
    presence: "Share online status",
    receipts: "Send read receipts",
    notify: "Show notifications",
};
const audiences = [["everyone", "Everyone"], ["contacts", "My contacts"], ["nobody", "Nobody"]] as const;
const individual = [["default", "Use default"], ["allow", "Allow"], ["deny", "Don't allow"]] as const;

export function privacyView(el: El, acct: (name: string) => HTMLElement, deps: Context) {
    let sheet: HTMLDialogElement | undefined;
    let notice: HTMLElement | undefined;
    let noticeGroup: Uint8Array | undefined;
    let result: ((app: string, from: string, kind: string) => void) | undefined;
    const nameOf = (app: string) => el("div", { class: "pp-title" }, deps.mark(app), el("div", {}, el("strong", {}, deps.appName(app)), acct(app)));
    const button = (label: string, press: () => void, style = "") => {
        const btn = el("button", { type: "button", class: style }, label);
        btn.onclick = press;
        return btn;
    };
    const popup = (title: string, close: () => void) => {
        const dlg = el("dialog", { class: "privacy-sheet", "aria-label": title });
        dlg.onclose = () => {
            if (sheet === dlg) sheet = undefined;
            dlg.remove();
            close();
        };
        document.body.append(dlg);
        sheet = dlg;
        return dlg;
    };
    const ask = ({ app, user, reason, signal, retain }: { app: string; user: string; reason: string; signal: AbortSignal; retain?: boolean }) => {
        if (sheet || signal.aborted) return Promise.resolve("ask" as const);
        return new Promise<Decision>((resolve) => {
            const cancel = () => dialog.close("ask");
            const title = retain ? "Keep this app running while Home is open?" : "Allow background access?";
            const dialog = popup(title, () => {
                signal.removeEventListener("abort", cancel);
                const answer = dialog.returnValue;
                resolve(answer === "allowed" || answer === "denied" ? answer : "ask");
            });
            signal.addEventListener("abort", cancel, { once: true });
            const allow = button("Allow ", () => dialog.close("allowed"), "primary");
            allow.append(acct(app));
            const later = button("Not now", cancel);
            later.autofocus = true;
            dialog.append(nameOf(app), el("h2", {}, title),
                el("p", {}, retain
                    ? "Home will open this app in the background on this device. It can keep running and exchange data as "
                    : "While Home is open, this app can exchange data in the background on this device as ", acct(user), "."),
                el("blockquote", { dir: "auto" }, reason),
                el("p", { class: "fine" }, "This may use battery, data and storage. It grants no new permissions for transactions, microphone or camera access."),
                el("p", { class: "fine" }, "Change your choice in Home → Settings → Apps. If you choose Don’t allow, this app can’t ask again."),
                el("div", { class: "pp-actions" }, allow, later, button("Don’t allow", () => dialog.close("denied"))));
            dialog.showModal();
            allow.disabled = true;
            window.setTimeout(() => { if (dialog.open) allow.disabled = false; }, 500);
        });
    };
    const showNotice = (words: Node | string, target?: string, group?: Uint8Array) => {
        noticeGroup = group;
        notice?.remove();
        const open = button("", () => {
            hide();
            if (target) deps.open(target, group);
        });
        open.append(words);
        const hide = () => {
            node.remove();
            if (notice === node) notice = undefined;
        };
        const close = button("×", hide);
        close.setAttribute("aria-label", "Dismiss notification");
        const node = el("div", { class: "peer-notice", role: "status" }, open, close);
        notice = node;
        document.body.append(node);
        window.setTimeout(hide, 6500);
    };
    const desktop = desktopNotices((app, group) => {
        if (!deps.control().stateOf(app).retained) return;
        window.focus();
        deps.open(app, group);
    }, ({ app, authors, group, count }) => {
        if (!count) {
            if (noticeGroup === group) notice?.remove();
            return;
        }
        const label = el("span", {}, el("strong", {}, deps.appName(app)));
        if (count === 1) label.append(" · Mention from ", acct(authors[0]));
        else label.append(" · " + count + " new mentions in a room");
        showNotice(label, app, group);
    });
    const save = (change: (p: Privacy) => void) => {
        void deps.control().edit(change).catch(() => showNotice("Couldn’t save this change. Check your browser storage and try again."));
    };
    const select = <T extends string>(title: string, options: readonly (readonly [T, string])[], value: T, change: (v: T) => void) => {
        const picker = el("select", { "aria-label": title, "data-choice": title });
        for (const [id, label] of options) picker.append(el("option", { value: id, ...(id === value ? { selected: "" } : {}) }, label));
        picker.onchange = () => change(picker.value as T);
        return el("label", { class: "item pp-setting" }, el("span", {}, title), picker);
    };
    const toggle = (label: string, enabled: boolean, change: () => void, ...details: (Node | string)[]) => {
        const node = el("button", { class: "item switch-row", type: "button", role: "switch", "aria-label": label, "aria-checked": String(enabled) },
            el("div", {}, ...(details.length ? details : [label])),
            el("span", { class: "switch" + (enabled ? " on" : ""), "aria-hidden": "true" }));
        node.onclick = change;
        return node;
    };
    const accountSheet = (existing?: string) => {
        if (sheet) return;
        const user = deps.user();
        let timer: number | undefined;
        const close = () => {
            clearTimeout(timer);
            result = undefined;
        };
        const dialog = popup("Account privacy", close);
        const done = button("Done", () => dialog.close());
        const controls = (name: string) => {
            const p = deps.control().ready();
            if (!p || user !== deps.user()) return dialog.close();
            const stored = p.people.get(name);
            const next: Exceptions = { blocked: stored?.blocked ?? false };
            const person = el("div", { class: "pp-person" });
            for (const key of features) {
                const setting = stored?.[key];
                const value = setting === undefined ? "default" : setting ? "allow" : "deny";
                if (setting !== undefined) next[key] = setting;
                person.append(select(words[key], individual, value, choice => {
                    if (choice === "default") delete next[key];
                    else next[key] = choice === "allow";
                }));
            }
            const warning = el("p", { role: "alert", class: "fine" });
            const savePerson = async (block: boolean) => {
                try {
                    await deps.control().edit(latest => {
                        const held = latest.people.get(name);
                        if (held?.blocked !== stored?.blocked || features.some(key => held?.[key] !== stored?.[key]))
                            throw new Error("These settings changed in another window. Reopen the account.");
                        if (block) latest.people.set(name, { blocked: true });
                        else if (features.every(key => next[key] === undefined)) latest.people.delete(name);
                        else latest.people.set(name, { ...next, blocked: false });
                        if (latest.people.size > maxPeople) throw new Error("Remove an exception before adding another.");
                    });
                    dialog.close();
                } catch (e) {
                    warning.textContent = e instanceof Error ? e.message : "Couldn’t save changes.";
                }
            };
            dialog.replaceChildren(el("h2", {}, acct(name)));
            if (next.blocked) {
                dialog.append(el("p", {}, "Blocked in all apps that use Home’s peer connections. Unblocking restores your default privacy settings."),
                    warning, el("div", { class: "pp-actions" }, button("Unblock", () => void savePerson(false), "primary"), done));
                return;
            }
            const allowed = deps.control().approved();
            const availability = el("div", { class: "pp-status" });
            if (allowed.length) {
                let app = allowed[0];
                const reply = el("span", { class: "fine", role: "status" });
                const stop = () => { close(); reply.textContent = ""; };
                const picker = select("Check status in", allowed.map(a => [a, deps.appName(a)] as const), app, choice => { app = choice; stop(); });
                const check = button("Check status", () => {
                    stop();
                    reply.textContent = "Checking…";
                    result = (source, from, kind) => {
                        if (source !== app || name !== from) return;
                        close();
                        reply.textContent = kind === "online" ? "Online" : kind === "away" ? "Away" : "Unavailable";
                    };
                    timer = window.setTimeout(() => {
                        reply.textContent = "Unavailable";
                        timer = window.setTimeout(close, 7_000);
                    }, 8_000);
                    deps.check(app, name);
                });
                availability.append(picker, el("div", { class: "pp-check" }, check, reply));
            }
            dialog.append(el("p", { class: "fine" }, "Choose what to share with this account. Turning off messages and calls also hides your status and read receipts."),
                person, availability, warning,
                el("div", { class: "pp-actions" }, button("Save changes", () => void savePerson(false), "primary"),
                    button("Block account", () => void savePerson(true), "danger"), button("Cancel", () => dialog.close())));
        };
        if (existing) controls(existing);
        else {
            const input = el("input", { name: "account", type: "text", placeholder: "@account", "aria-label": "Account name", maxlength: "25", autocomplete: "off", autocapitalize: "off", spellcheck: "false", autofocus: "" });
            const warning = el("p", { role: "alert", class: "fine" });
            const next = () => {
                const name = input.value.trim().replace(/^@/, "");
                if (!accountNamePattern.test(name) || name === user) {
                    warning.textContent = "Enter another account’s name.";
                    return input.focus();
                }
                controls(name);
                dialog.querySelector<HTMLElement>("select, button")?.focus();
            };
            input.onkeydown = event => { if (event.key === "Enter") { event.preventDefault(); next(); } };
            dialog.append(el("h2", {}, "Account privacy"), el("p", {}, "Enter an account to check their status, customize permissions or block them."),
                input, warning, el("div", { class: "pp-actions" }, button("Continue", next, "primary"), button("Cancel", () => dialog.close())));
        }
        dialog.showModal();
    };

    const group = (title: string) => el("div", { class: "head" }, title);
    const text = (line: string) => el("p", { class: "said" }, line);
    const privacyRows = () => {
        const p = deps.control().ready();
        if (!p) return [text(deps.control().failed() ? "Home couldn’t read your privacy settings. Check your browser storage." : "Waiting for Supervisor to confirm your account and network.")];
        const row = (name: string, blocked: boolean) => {
            const node = button("", () => accountSheet(name), "item pp-account");
            node.append(acct(name), el("small", {}, blocked ? "Blocked" : "Custom"), el("span", { "aria-hidden": "true" }, "›"));
            return node;
        };
        const entries = [...p.people].sort(([a], [b]) => a.localeCompare(b));
        const exceptions = entries.filter(([, value]) => !value.blocked);
        const blocked = entries.filter(([, value]) => value.blocked);
        return [
            group("Availability"),
            select("My status", [["online", "Online"], ["away", "Away"]] as const, p.away ? "away" : "online", value => save(rules => { rules.away = value === "away"; })),
            toggle("Do Not Disturb", p.quiet, () => save(rules => { rules.quiet = !p.quiet; }),
                "Do Not Disturb", el("small", {}, "Silence notifications while continuing to receive messages.")),
            ...(desktop.available ? [toggle("Desktop mention alerts", p.desktop, () => {
                if (p.desktop) return save(rules => { rules.desktop = false; });
                // Only an explicit Home button press may cause an OS prompt.
                const denied = () => {
                    if (p === deps.control().ready()) showNotice("Allow notifications for Home in your browser or system settings, then try again.");
                };
                void desktop.request()?.then(answer => {
                    if (answer !== "granted") return denied();
                    if (p === deps.control().ready()) save(rules => { rules.desktop = true; });
                }, denied);
            }, "Desktop mention alerts", el("small", {}, "Show one count per room while Home is open. Message text and sender names stay private."))] : []),
            group("Who can reach me"),
            ...features.map(key => select(words[key], audiences, p[key], value => save(rules => { rules[key] = value; }))),
            text("Applies to apps using Home’s peer connections on this device. Only people allowed to reach you can see your status or receive read receipts."),
            group("Individual accounts"),
            button("Check status or edit permissions…", () => accountSheet(), "item pp-link"),
            ...exceptions.map(([name]) => row(name, false)),
            group("Blocked accounts"),
            ...blocked.map(([name]) => row(name, true)),
            ...(blocked.length ? [] : [text("No blocked accounts.")]),
            button("Manage background apps", deps.settings, "item pp-link"),
        ];
    };
    const appRows = (installed: string[]) => {
        const p = deps.control().ready();
        if (!p) return [];
        const entries = [...p.apps].filter(([name]) => installed.includes(name)).sort(([a], [b]) => a.localeCompare(b));
        if (!entries.length) return [];
        return [
            group("Background apps"),
            ...entries.flatMap(([name, entry]) => {
                const on = entry.decision === "allowed";
                return [
                    toggle("Background access for " + name, on, () => save(rules => grant(rules, name, !on)),
                        nameOf(name), el("small", { class: "pp-reason", dir: "auto" }, entry.reason)),
                    ...(on && entry.retain !== undefined ? [
                        toggle("Keep " + name + " running while Home is open", entry.retain, () => save(rules => {
                            const app = rules.apps.get(name);
                            if (app?.decision === "allowed" && app.retain !== undefined) app.retain = !entry.retain;
                        }), el("span", {}, "Keep ", deps.appName(name), " running while Home is open")),
                    ] : []),
                    toggle("Notifications for " + name, entry.notify, () => save(rules => {
                        const app = rules.apps.get(name);
                        if (app) app.notify = !entry.notify;
                    }), el("span", {}, "Notifications for ", deps.appName(name))),
                ];
            }),
            text("Background apps may exchange data while Home is open on this device. Turning access off stops this activity. Permissions to sign transactions are separate."),
        ];
    };
    return {
        ask, appRows, privacyRows,
        myStatus() {
            const rules = deps.control().ready();
            if (!rules) return "Status and notifications";
            const status = navigator.onLine === false ? "Offline" : rules.away ? "Away" : "Online";
            return rules.quiet ? status + " · Do Not Disturb" : status;
        },
        silence() {
            notice?.remove();
            notice = undefined;
        },
        reset() {
            desktop.reset();
            sheet?.close();
            notice?.remove();
            notice = undefined;
            result = undefined;
        },
        mention(item: MentionSummary) {
            desktop.update(item, deps.control().ready()?.desktop === true);
        },
        announce(app: string, from: string, kind: "message" | "read" | "online" | "away" | "hidden") {
            if (kind === "message" || kind === "read") {
                const line = el("span", {}, el("strong", {}, deps.appName(app)), kind === "message" ? " · New message from " : " · Read by ", acct(from));
                showNotice(line, app);
            } else result?.(app, from, kind);
        },
    };
}
