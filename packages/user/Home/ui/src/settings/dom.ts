// Elements, the short way (as src/main.ts makes them).
type Kid = Node | string | false | null | undefined;

export const h = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string | boolean | ((event: Event) => void)> = {}, ...kids: Kid[]): HTMLElementTagNameMap[K] => {
    const node = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) {
        if (typeof value === "function") node.addEventListener(name.replace(/^on/, ""), value);
        else if (value === true) node.setAttribute(name, "");
        else if (value !== false) node.setAttribute(name, value);
    }
    node.append(...kids.filter((kid): kid is Node | string => kid !== false && kid !== null && kid !== undefined));
    return node;
};

/** Puts these in `parent`, in place of what it holds. */
export const put = (parent: HTMLElement, ...kids: Kid[]) => {
    parent.replaceChildren(...kids.filter((kid): kid is Node | string => kid !== false && kid !== null && kid !== undefined));
    // (Told to whoever lays the rows out: the Settings frame gathers them into cards each time they are drawn.)
    parent.dispatchEvent(new Event("put"));
};

export const why = (error: unknown): string => (error instanceof Error ? error.message : String(error));

const HUES: Record<string, number> = { psitube: 4, chat: 152, forum: 262, mail: 40, appstore: 210, home: 232, ipfs: 205 };
/** The colour of a mark that has no picture: made from the account's name, as the dock makes it (main.ts `mark`). */
export const hueOf = (name: string): number => {
    if (name in HUES) return HUES[name];
    let hue = 0;
    for (const c of name) hue = (hue * 31 + c.charCodeAt(0)) % 360;
    return hue;
};

/** An app's or an account's mark: a letter on its colour (as the dock draws one that has no icon). */
export const mark = (name: string, label: string, cls = "mark"): HTMLElement => {
    const node = h("span", { class: cls, "aria-hidden": "true" }, (label[0] ?? "?").toUpperCase());
    node.style.setProperty("--h", String(hueOf(name)));
    return node;
};

/** A hook that nothing answers yet (src/settings/stubs.ts): the screen then says so, and draws nothing in its place. */
export const notYet = (error: unknown): boolean => error instanceof Error && error.name === "NotYet";
