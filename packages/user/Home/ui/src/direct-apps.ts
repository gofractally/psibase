import { quietField } from "../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { ADD_WORDS, type AddDoings, addText, whyNot } from "./add-field";
import { directAccount, directAt, directLink } from "./direct-installs";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

interface Dependencies {
    add: AddDoings;
    names(): readonly string[];
    current(): boolean;
    draw(): void;
    open(app: string): void;
    remove(app: string): boolean;
    navigate(link: string): void;
}

// A second way to review an account, using the same list and permissions
// as the landing page. Only the unfinished interaction lives here.
export function directApps(deps: Dependencies) {
    let epoch = 0;
    let draft = "";
    let note = "";
    let busy = false;
    let target: string | undefined;

    function clear() {
        epoch++;
        busy = false;
        target = undefined;
        draft = note = "";
    }

    function rows(el: El) {
        const app = directAt(location.hash);
        if (target !== app) {
            clear();
            target = app;
        }
        const at = epoch;
        const current = () => at === epoch && deps.current() && directAt(location.hash) === app;
        const button = (label: string, click: () => void, primary = false) => {
            const node = el("button", { type: "button", class: primary ? "press" : "press quiet" }, label);
            node.onclick = () => { if (node.isConnected && current()) click(); };
            return node;
        };
        const item = (...kids: HTMLElement[]) => el("div", { class: "item direct-app" }, ...kids);
        const result = [el("h3", { class: "head" }, app ? "Review app" : "Add or share an app")];
        if (!app) {
            const input = quietField(el("input", { maxlength: "32" }), { example: "@chat", label: "App to review", id: "direct-app" });
            input.value = draft;
            input.oninput = () => { draft = input.value; };
            const review = button("Review", () => {
                const name = addText(input.value);
                if (directAccount(name)) deps.navigate(directLink(location.origin, name));
                else {
                    note = "Enter a valid app account on this network.";
                    deps.draw();
                }
            }, true);
            input.onkeydown = event => { if (event.key === "Enter") review.click(); };
            result.push(item(input, review));
            const apps = deps.names().filter(directAccount);
            if (apps.length) {
                const select = el("select", { "aria-label": "Apps on Home" },
                    el("option", { value: "" }, "Choose an app on Home to share or manage"),
                    ...apps.map(name => el("option", { value: name }, "@" + name)));
                select.onchange = () => {
                    if (current() && apps.includes(select.value)) deps.navigate(directLink(location.origin, select.value));
                };
                result.push(item(select));
            }
        } else {
            const d = deps.add;
            const installed = d.has(app);
            const held = whyNot(d.may());
            const info = el("div", { class: "direct-review" }, el("strong", {}, "@" + app), el("p", {}, location.host),
                el("p", {}, installed ? "On your Home." : "Only add accounts you trust. The owner can change this app. Home asks for permissions separately."));
            const back = button("Back to apps", () => deps.navigate("/#settings/apps"));
            const share = button("Copy link", async () => {
                const link = directLink(location.origin, app);
                let message = link;
                try {
                    await navigator.clipboard.writeText(link);
                    message = "Copied the review link for @" + app + ".";
                } catch { /* Display the link for manual copying. */ }
                if (current()) {
                    note = message;
                    deps.draw();
                }
            });
            const controls = [back, share];
            if (installed) {
                if (!held) controls.push(button("Remove", () => {
                    if (d.has(app) && deps.remove(app)) deps.navigate("/#settings/apps");
                }));
                controls.push(button("Open", () => { if (d.has(app)) deps.open(app); }, true));
            } else {
                // Only a press asks the network. Recheck the view, identity,
                // connection and list after the asynchronous answer.
                const mayAdd = () => d.may() === "yes" && !d.full() && !d.has(app) && d.isAccount(app);
                const add = button("Add @" + app, async () => {
                    if (busy || !mayAdd()) return;
                    busy = true;
                    note = "";
                    deps.draw();
                    const status = await d.standing(app).catch(() => undefined);
                    if (!current()) return;
                    busy = false;
                    if (status === "exists") {
                        if (mayAdd()) d.add(app);
                    } else note = status === "none" ? ADD_WORDS.notOne(app) : ADD_WORDS.unasked(app);
                    deps.draw();
                }, true);
                add.disabled = busy || !mayAdd();
                controls.push(add);
            }
            if (held?.again) controls.push(button("Try again", () => d.again()));
            result.push(item(info, ...controls));
            if (busy) result.push(el("p", { class: "said", role: "status" }, ADD_WORDS.looking(app)));
            else if (held || (!installed && d.full())) result.push(el("p", { class: "said" }, held?.line ?? ADD_WORDS.full));
        }
        if (note) result.push(el("p", { class: "said direct-note", role: "status" }, note));
        return result;
    }
    return { clear, rows };
}
