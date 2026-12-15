// THE ACCOUNT'S KEYS ON THE ACCOUNT SETTINGS SCREEN (manage.ts), as rows of the panel: a caption ("Key name", "Key
// ID"), then each key as one row shaped like the panel's other rows: its name at the left (what the key does and its
// number on the chain, key-id.ts) with one line under it saying what the key is for, and its short id at the right
// edge, as a button. Pressed, the whole public key is shown under its own row, the panel's width, to select or copy;
// pressed again, it is put away.
//
// The looks are the page's (sign-in.html, `.si-mkeys`): nothing is styled here.
import { type KeyUse, keyId, keyName } from "./key-id";

/** What each key is for, in one line under its name. */
const WHAT: Record<KeyUse, string> = {
    signing: "Signs what you do, on your devices",
    owner: "Changes who controls the account",
};

export interface ShownKey {
    use: KeyUse;
    /** The key as the chain's record gives it (PEM, or hex of the same bytes). */
    key: string;
    seq: bigint;
}

const make = <K extends keyof HTMLElementTagNameMap>(tag: K, cls: string, text?: string): HTMLElementTagNameMap[K] => {
    const node = document.createElement(tag);
    node.className = cls;
    if (text !== undefined) node.textContent = text;
    return node;
};

let made = 0;

/**
 * `copy`: puts a text on the clipboard (the page gives `navigator.clipboard.writeText`); rejects, or is missing,
 * where it cannot.
 */
export const keysView = (keys: ShownKey[], copy?: (text: string) => Promise<void>): HTMLElement => {
    const view = make("div", "si-mkeys");
    view.setAttribute("data-testid", "keys");
    const head = make("div", "si-mkeys-head");
    head.append(make("span", "", "Key name"), make("span", "", "Key ID"));
    view.append(head);
    for (const { use, key, seq } of keys) {
        const name = keyName(use, seq);
        const id = keyId(key);
        const row = make("div", "si-mkey");
        row.setAttribute("data-key", use);
        const named = make("span", "si-mkey-name", name);
        named.append(make("small", "", WHAT[use]));
        const button = make("button", "si-mkey-id", id.short || "Show");
        button.type = "button";
        button.setAttribute("data-testid", `key-id-${use}`);
        const full = make("div", "si-mkey-full");
        full.id = `si-mkey-${use}-${++made}`;
        full.hidden = true;
        const text = make("pre", "", id.full.trim());
        text.setAttribute("data-testid", `key-full-${use}`);
        const copies = make("button", "si-mkey-copy", "Copy");
        copies.type = "button";
        copies.setAttribute("data-testid", `key-copy-${use}`);
        copies.setAttribute("aria-label", `Copy the full key for ${name}`);
        copies.addEventListener("click", () => {
            const cannot = () => (copies.textContent = "Select the key above to copy it");
            if (!copy) return void cannot();
            void copy(id.full).then(() => (copies.textContent = "Copied"), cannot);
        });
        const foot = make("div", "si-mkey-foot");
        foot.append(make("span", "", "The whole public key"), copies);
        full.append(text, foot);
        const say = () => {
            button.setAttribute("aria-expanded", String(!full.hidden));
            button.setAttribute("aria-label", `${full.hidden ? "Show" : "Hide"} the full key for ${name}`);
        };
        button.setAttribute("aria-controls", full.id);
        say();
        button.addEventListener("click", () => {
            full.hidden = !full.hidden;
            say();
            if (full.hidden) copies.textContent = "Copy";
        });
        row.append(named, button, full);
        view.append(row);
    }
    return view;
};
