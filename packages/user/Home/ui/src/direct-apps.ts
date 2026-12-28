import type { Carrier } from "./carry";
import { directAccount, directAt, directLink, readInstalls, updateInstalls, type Installs } from "./direct-installs";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

interface Dependencies {
    account: string;
    bridge: Pick<Carrier, "askHome" | "sealBytes">;
    current(): boolean;
    exists(app: string): Promise<boolean>;
    changed(): void;
    draw(): void;
    open(app: string): void;
    navigate(link: string): void;
}

export function directApps(deps: Dependencies) {
    let list: Installs | undefined;
    let draft = "";
    let note = "";
    let saving = false;
    let reading = false;
    let refresh = false;
    const accounts = () => list?.accounts ?? [];

    async function load() {
        if (!deps.current()) return;
        if (saving || reading) {
            refresh = true;
            return;
        }
        reading = true;
        try {
            const next = await readInstalls(deps.bridge, deps.account);
            if (!deps.current()) return;
            list = next;
            note = "";
            deps.changed();
        } catch {
            if (!deps.current()) return;
            list = undefined;
            note = "Couldn’t open your apps. Unlock Vault and try again.";
            deps.changed();
        } finally {
            reading = false;
            if (deps.current()) {
                deps.draw();
                if (refresh) {
                    refresh = false;
                    void load();
                }
            }
        }
    }

    async function change(app: string, add: boolean): Promise<boolean> {
        if (saving || reading || !list || !deps.current() || !directAccount(app)) return false;
        const current = () => deps.current() && (!add || directAt(location.hash) === app);
        if (!current()) return false;
        saving = true;
        note = add ? "Checking the account…" : "Removing…";
        deps.draw();
        try {
            if (add && !(await deps.exists(app))) {
                note = "This account doesn’t exist on this network.";
                return false;
            }
            const next = await updateInstalls(deps.bridge, deps.account, list, app, add, current);
            if (!current()) return false;
            if (!next) {
                refresh = true;
                return false;
            }
            list = next;
            note = add ? `Added @${app} to Home.` : `Removed the shortcut for @${app}.`;
            draft = "";
            deps.changed();
            if (add) deps.navigate("/#settings/apps");
            return true;
        } catch {
            note = "Couldn’t save this change. Check the account, connection and Vault.";
            return false;
        } finally {
            saving = false;
            if (deps.current()) {
                deps.draw();
                if (refresh) {
                    refresh = false;
                    void load();
                }
            }
        }
    }

    async function share(app: string) {
        if (!deps.current()) return;
        const link = directLink(location.origin, app);
        try {
            await navigator.clipboard.writeText(link);
            note = `Copied the review link for @${app}.`;
        } catch {
            note = link;
        }
        if (deps.current()) deps.draw();
    }

    function rows(el: El, network: string) {
        const result: HTMLElement[] = [el("h3", { class: "head" }, "Add by account")];
        const button = (label: string, click: () => void, primary = false) => {
            const node = el("button", { type: "button", class: primary ? "press" : "press quiet" }, label);
            node.disabled = saving;
            node.onclick = () => { if (deps.current()) click(); };
            return node;
        };
        const item = (...kids: HTMLElement[]) => el("div", { class: "item direct-app" }, ...kids);
        const review = directAt(location.hash);
        if (review) {
            const installed = accounts().includes(review);
            result.push(item(el("div", { class: "direct-review" }, el("strong", {}, `@${review}`), el("p", {}, network),
                el("p", {}, installed ? "Already added to your Home." : "Only add accounts you trust. The owner can change this app. Home will ask for permissions separately.")),
                button("Cancel", () => deps.navigate("/#settings/apps")),
                ...(!installed && list ? [button(`Add @${review}`, () => void change(review, true), true)] : [])));
        } else {
            const input = el("input", { id: "direct-account", placeholder: "@account", "aria-label": "App account", autocomplete: "off", autocapitalize: "off", spellcheck: "false", maxlength: "25" });
            input.value = draft;
            input.oninput = () => { draft = input.value; };
            const submit = button("Review", () => {
                const app = input.value.trim().replace(/^@/, "");
                if (!directAccount(app)) {
                    note = "Enter a valid app account on this network.";
                    deps.draw();
                    return;
                }
                note = "";
                deps.navigate(directLink(location.origin, app));
            }, true);
            input.onkeydown = event => { if (event.key === "Enter") submit.click(); };
            result.push(item(input, submit));
        }
        if (!list && !reading) result.push(item(button("Try again", () => void load())));
        result.push(el("p", { class: "said direct-note", role: "status" }, note || (reading ? "Opening your apps…" : "Add a shortcut without an App Store listing. Copy its link to share it on this network.")));
        if (accounts().length) result.push(el("h3", { class: "head" }, "Added by account"));
        for (const app of accounts()) {
            result.push(item(el("div", {}, el("strong", {}, "@" + app)), button("Open", () => deps.open(app)),
                button("Copy link", () => void share(app)), button("Remove", () => void change(app, false))));
        }
        return result;
    }

    return { accounts, load, rows, remove: (app: string) => change(app, false) };
}
