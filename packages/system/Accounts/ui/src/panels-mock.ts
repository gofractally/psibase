// THE MOCK'S SAMPLE PANELS. In the product the control panel inside an Owner
// or a Manager card is the auth service's own page, in a frame. Here each is
// a sample page of the same kind, given to the SAME frame the product uses
// (sandboxed, sized by the one number it posts). They stand for what the
// service would draw; nothing in them is sent anywhere.
//
// A PANEL SHOWS ONLY WHAT THE NETWORK HAS. Of an account that signs with
// keys the network keeps (auth-sig's `AuthRecord`): an OWNER key and an
// ACTIVE key, each a format (the service that verifies it) and a public key;
// the recovery partner and the two waits; the state and a change that is
// pending; the earlier owner keys. It keeps NO device, no device's name, no
// "passkey", no day a key was added and no count of devices: one key comes
// from the person's passkey, and every device with that passkey makes the
// same key. So none of that is drawn. What only THIS device knows (who is
// signed in here) is in a group of its own, "On this device".
//
// THE KEYS ARE A LIST ("Key #1"): each side has one key today (the Owner
// card's frame the owner key, the Manager card's the active key), and more
// read naturally later. A key's FORMAT is its value on the row, with one
// control to change it: a menu of the formats the network has a verify
// service for (`KEY_FORMATS`), the current one marked, then one confirming
// step. A new format is a new key of that format from the same passkey.
import { verifierForKeyType } from "../../../../user/CommonApi/common/packages/common-lib/src/verifier.ts";
import type { Panel, Slot } from "./hooks";

/**
 * A format a key can have: the account of the service that verifies its signatures (its checker account, a NAME: no
 * claim is made of it, and a claim names its checker by the hash of the code), and where that service is in this
 * repository.
 */
export type KeyFormat = { id: string; name: string; checkerAccount: string; source: string; quantum: boolean };
/**
 * The formats of the network, in the order a person is shown them. (A second checker account of a type is not a
 * format; verify-bls keys are not account keys.) THE CHECKER ACCOUNT OF A FORMAT THE ONE TABLE HAS (common-lib
 * verifier.ts, the twin of psibase/verifier: key type -> its checker accounts, the default first) IS READ FROM THAT
 * TABLE, never written here. The two formats no table has yet keep the account written here: this panel is a mock
 * of what is to come, and no claim reads any of these names.
 */
export const KEY_FORMATS: KeyFormat[] = [
    { id: "k1", name: "k1", checkerAccount: verifierForKeyType("secp256k1"), source: "packages/system/VerifyK1", quantum: false },
    { id: "r1", name: "r1", checkerAccount: verifierForKeyType("secp256r1"), source: "packages/system/VerifyR1", quantum: false },
    { id: "p384", name: "P-384", checkerAccount: verifierForKeyType("secp384r1"), source: "packages/system/VerifyP384", quantum: false },
    { id: "mldsa", name: "ML-DSA", checkerAccount: "verify-mld", source: "packages/system/VerifyMlDsa", quantum: true },
    { id: "falcon", name: "Falcon", checkerAccount: "verify-fn5", source: "packages/system/VerifyFalcon", quantum: true },
];
export const QUANTUM_TAG = "quantum-resistant";

export const PANEL_STYLE = `
:root { color-scheme: light dark; --ink: #151922; --muted: #5b6474; --line: #e2e5eb; --panel: #ffffff; --bg: #f5f6f8; --accent: #3b5bdb; --accent-ink: #ffffff; --good: #1a7f4b; }
@media (prefers-color-scheme: dark) { :root { --ink: #eceef2; --muted: #9aa3b2; --line: #272b33; --panel: #181b21; --bg: #0f1115; --accent: #7c93ff; --accent-ink: #0f1115; --good: #6fd39b; } }
* { box-sizing: border-box; }
html, body { margin: 0; background: transparent; }
body { padding: 0.2rem 0.9rem 0.9rem; color: var(--ink); font: 16px/1.45 system-ui, -apple-system, "Segoe UI", sans-serif; }
h3 { font-size: 0.82rem; font-weight: 600; letter-spacing: 0.04em; text-transform: uppercase; color: var(--muted); margin: 0.9rem 0 0.2rem; }
p { margin: 0.3rem 0; }
small, .muted { color: var(--muted); font-size: 0.88rem; }
small { display: block; }
.row { display: flex; align-items: center; justify-content: space-between; gap: 0.75rem; min-height: 44px; padding: 0.4rem 0; border-top: 1px solid var(--line); }
.label { font-weight: 650; }
.name { color: var(--accent); font-weight: 650; }
.badge, .tag { display: inline-block; font-size: 0.75rem; font-weight: 600; color: var(--muted); border: 1px solid var(--line); border-radius: 999px; padding: 0.05rem 0.55rem; white-space: nowrap; }
.badge.good { color: var(--good); }
button { font: inherit; min-height: 44px; border: 1px solid var(--line); background: var(--panel); color: var(--ink); border-radius: 10px; padding: 0 1rem; flex: none; cursor: pointer; }
button.primary { background: var(--accent); color: var(--accent-ink); border-color: var(--accent); font-weight: 600; }
button.format { display: inline-flex; align-items: center; gap: 0.5rem; font-weight: 650; }
button.format::after { content: "▾"; color: var(--muted); }
.menu { border: 1px solid var(--line); border-radius: 12px; background: var(--panel); overflow: hidden; margin: 0.2rem 0 0.5rem; }
.menu button { display: flex; width: 100%; align-items: center; gap: 0.6rem; border: 0; border-radius: 0; border-top: 1px solid var(--line); text-align: left; }
.menu button:first-child { border-top: 0; }
.menu .check { margin-left: auto; color: var(--accent); font-weight: 700; }
.menu button[aria-selected="false"] .check { visibility: hidden; }
.confirm { border: 1px solid var(--accent); border-radius: 12px; padding: 0.6rem 0.8rem 0.8rem; margin: 0.2rem 0 0.5rem; }
.actions { display: flex; flex-wrap: wrap; gap: 0.6rem; margin-top: 0.5rem; }
details { border-top: 1px solid var(--line); }
summary { min-height: 44px; display: flex; align-items: center; cursor: pointer; color: var(--muted); }
summary::before { content: "▸"; margin-right: 0.5rem; }
details[open] summary::before { content: "▾"; }
summary::-webkit-details-marker { display: none; }
.fact { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.6rem; padding-bottom: 0.5rem; }
code { font: 0.9rem ui-monospace, monospace; }
.device { display: flex; align-items: center; gap: 0.7rem; border: 1px dashed var(--line); border-radius: 12px; padding: 0.6rem 0.8rem; margin-top: 0.3rem; }
.device svg { flex: none; width: 24px; height: 24px; fill: none; stroke: var(--muted); stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
[hidden] { display: none !important; }
@media (max-width: 420px) { .actions button { flex: 1 1 100%; } }
`;

/**
 * What a panel does, as the page's own script (it is put into the sample page as it is, and a test runs it):
 * it says its height to the page that frames it, and the Keys panel's format menu and confirming step.
 */
export const PANEL_SCRIPT = `
var say = function () { parent.postMessage(Math.ceil(document.body.getBoundingClientRect().height), "*"); };
addEventListener("load", say);
addEventListener("resize", say);
var each = function (root, selector, work) { Array.prototype.forEach.call(root.querySelectorAll(selector), work); };
each(document, "[data-key]", function (key) {
    var open = key.querySelector(".format"), menu = key.querySelector(".menu"), confirm = key.querySelector(".confirm");
    var show = function (what) {
        menu.hidden = what !== "menu";
        confirm.hidden = what !== "confirm";
        open.setAttribute("aria-expanded", String(what === "menu"));
        say();
    };
    open.addEventListener("click", function () { show(menu.hidden ? "menu" : ""); });
    each(menu, "[role=option]", function (option) {
        option.addEventListener("click", function () {
            // The current one is the current one: choosing it changes nothing.
            if (option.getAttribute("aria-selected") === "true") return show("");
            confirm.setAttribute("data-to", option.getAttribute("data-format"));
            confirm.querySelector(".to").textContent = option.getAttribute("data-name");
            show("confirm");
        });
    });
    confirm.querySelector(".no").addEventListener("click", function () { show(""); });
    confirm.querySelector(".go").addEventListener("click", function () {
        var to = confirm.getAttribute("data-to");
        each(menu, "[role=option]", function (option) {
            var now = option.getAttribute("data-format") === to;
            option.setAttribute("aria-selected", String(now));
            if (now) {
                key.setAttribute("data-format", to);
                key.querySelector(".value").textContent = option.getAttribute("data-name");
                key.querySelector(".from").textContent = option.getAttribute("data-name");
                // A new format is a new key: its public key is another.
                key.querySelector(".fingerprint").textContent = option.getAttribute("data-fingerprint");
            }
        });
        show("");
    });
});
each(document, "details", function (details) { details.addEventListener("toggle", say); });
say();
`;

/** A sample fingerprint of a public key: its first and last characters. */
const FINGERPRINTS: Record<string, string> = { k1: "3fa9 … c21e", r1: "81d0 … 77ab", p384: "c4e2 … 09f3", mldsa: "5b7a … e610", falcon: "a03c … 4d98" };
const DEVICE_ICON = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 5h14a1 1 0 0 1 1 1v9H4V6a1 1 0 0 1 1-1ZM2 19h20"/></svg>`;

/** The key list of one side: "Key #1", its format as the value, the menu, the confirming step, and the public key behind Details. */
const keyList = (current: string) => {
    const now = KEY_FORMATS.find((format) => format.id === current)!;
    const options = KEY_FORMATS.map(
        (format) =>
            `<button type="button" role="option" data-format="${format.id}" data-name="${format.name}" data-checker-account="${format.checkerAccount}" data-fingerprint="${FINGERPRINTS[format.id]}" aria-selected="${format.id === current}"><span>${format.name}</span>${format.quantum ? `<span class="tag">${QUANTUM_TAG}</span>` : ""}<span class="check" aria-hidden="true">✓</span></button>`,
    ).join("");
    return `
<h3>Keys</h3>
<div data-key="1" data-format="${current}">
<div class="row"><span class="label">Key #1</span><button type="button" class="format" aria-haspopup="listbox" aria-expanded="false" aria-label="Format of Key #1"><span class="value">${now.name}</span></button></div>
<div class="menu" role="listbox" aria-label="Format of Key #1" hidden>${options}</div>
<div class="confirm" hidden><p><span class="label">Key #1</span>: <span class="from">${now.name}</span> → <span class="to"></span></p><small>Asks for your passkey.</small><div class="actions"><button type="button" class="go primary">Change format</button><button type="button" class="no">Cancel</button></div></div>
<details><summary>Details</summary><div class="fact"><span>Public key <code class="fingerprint">${FINGERPRINTS[current]}</code></span><button type="button">Copy</button></div></details>
</div>`;
};

/** The body of a service's sample panel for one side of one account. `you`: the account signed in on this device. */
export const panelBody = (service: string, account: string, slot: Slot, you = "alice1"): string => {
    if (service === "auth-sig")
        return slot === "owner"
            ? `${keyList("k1")}
<h3>Recovery</h3>
<div class="row"><div><span class="name">@bob42</span><small>Pause 1 day · Freeze 7 days</small></div><button type="button">Change</button></div>
<h3>State</h3>
<div class="row"><span class="badge good">Normal</span></div>`
            : `${keyList("k1")}${
                  account === you
                      ? `
<h3>On this device</h3>
<div class="device" data-local>${DEVICE_ICON}<span>Signed in as <span class="name">@${you}</span></span></div>`
                      : ""
              }`;
    if (service === "auth-multi") {
        const people = slot === "owner" ? [["Alice Liddell", "alice1"], ["Dave Okafor", "dave22"], ["Erin Sato", "erin33"]] : [["Carol Reyes", "carol5"], ["", "frank8"]];
        const rows = people.map(([name, id]) => `<div class="row"><div>${name || `<span class="name">@${id}</span>`}${id === you ? ` <span class="badge">You</span>` : ""}${name ? `<small><span class="name">@${id}</span></small>` : ""}</div></div>`).join("");
        return `
<h3>People</h3>
${rows}
<div class="row"><span class="badge">${slot === "owner" ? "Any 2 of 3" : "Any 1 of 2"}</span><button type="button">Add a person</button></div>${
            slot === "owner"
                ? `
<h3>Waiting</h3>
<div class="row"><div>Make <span class="name">@gina77</span> the manager of <span class="name">@${account}</span><small>@dave22 · 1 of 2</small></div><button type="button">Approve</button></div>`
                : ""
        }`;
    }
    return "";
};

/** The sample page, whole: what the frame is given. */
export const panelPage = (service: string, account: string, slot: Slot): string =>
    `<!doctype html><html lang="en"><head><meta charset="UTF-8"><meta name="color-scheme" content="light dark"><title>${service}</title><style>${PANEL_STYLE}</style></head><body>${panelBody(service, account, slot)}<script>${PANEL_SCRIPT}</script></body></html>`;

/** (A page from disk has no site to ask: the sample page travels in its own address. Its origin is none, "null".) */
export const samplePanel = (service: string, account: string, slot: Slot): Panel => ({ address: `data:text/html;charset=utf-8,${encodeURIComponent(panelPage(service, account, slot))}`, origin: "null" });
