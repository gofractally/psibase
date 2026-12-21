// THE PAGE, DRAWN UNDER NODE, for tests/rows.test.cjs. `open` loads the scripts the document names
// (site/index.html), in the document's order, into a small stand-in for a document, with a data layer the test
// hands in place of js/data.js, and answers what was drawn. The page's own code runs as it is: nothing of
// site/js is changed or stood in for but the data layer, which is what the page draws from.
//
// The stand-in holds what js/app.js uses and no more: elements with attributes, children and listeners, what
// they say as text and as markup, and the selectors the page asks with (a tag, classes, an attribute, one inside
// another, a child of the element itself). It lays nothing out and paints nothing: how the page LOOKS, and
// whether a browser draws it, is the browser walk's (e2e/row-guard-mock.mjs).
"use strict";
const { readFileSync } = require("node:fs");
const { join } = require("node:path");

const site = (...path) => join(__dirname, "..", "site", ...path);
const escaped = (text) => String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/"/g, "&quot;");

class Text {
    constructor(text) {
        this.text = String(text);
        this.parent = null;
    }
    get textContent() {
        return this.text;
    }
    get outerHTML() {
        return escaped(this.text);
    }
    remove() {
        if (this.parent) this.parent.nodes.splice(this.parent.nodes.indexOf(this), 1);
        this.parent = null;
    }
}

// One simple selector: a tag, classes, attributes (`li.first`, `[data-line]`, `button[aria-label="Edit"]`).
const simple = (el, word) => {
    const [, tag, classes, attrs] = /^([a-z0-9]*)((?:\.[\w-]+)*)((?:\[[^\]]+\])*)$/.exec(word) || [];
    if (tag === undefined) throw new Error(`a selector this stand-in does not read: ${word}`);
    if (tag && el.tagName !== tag) return false;
    if (!classes.split(".").filter(Boolean).every((name) => el.className.split(/\s+/).includes(name))) return false;
    return [...attrs.matchAll(/\[([\w-]+)(?:="([^"]*)")?\]/g)].every(([, name, value]) => el.hasAttribute(name) && (value === undefined || el.getAttribute(name) === value));
};
// A selector as its simple ones, each with whether it must be a CHILD of the one before (`a > b`).
const steps = (selector) => {
    const out = [];
    let child = false;
    for (const word of selector.trim().split(/\s+/)) {
        if (word === ">") child = true;
        else (out.push({ word, child }), (child = false));
    }
    return out;
};
const fits = (el, list, i, scope) => {
    if (!(list[i].word === ":scope" ? el === scope : simple(el, list[i].word))) return false;
    if (i === 0) return true;
    if (list[i].child) return !!el.parent && fits(el.parent, list, i - 1, scope);
    for (let up = el.parent; up; up = up.parent) if (fits(up, list, i - 1, scope)) return true;
    return false;
};

class Element {
    constructor(tag) {
        this.tagName = tag;
        this.attrs = new Map();
        this.nodes = [];
        this.parent = null;
        this.listeners = {};
        this.style = {};
        this.value = "";
        this.hidden = false;
        this.scrollTop = 0;
        this.scrollHeight = 0;
        this.clientHeight = 0;
    }
    get children() {
        return this.nodes.filter((node) => node instanceof Element);
    }
    get className() {
        return this.attrs.get("class") || "";
    }
    set className(value) {
        this.attrs.set("class", String(value));
    }
    get classList() {
        const names = () => this.className.split(/\s+/).filter(Boolean);
        return {
            contains: (name) => names().includes(name),
            toggle: (name, on) => (this.className = [...names().filter((n) => n !== name), ...(on ? [name] : [])].join(" ")),
        };
    }
    setAttribute(name, value) {
        this.attrs.set(name, String(value));
    }
    getAttribute(name) {
        return this.attrs.has(name) ? this.attrs.get(name) : null;
    }
    hasAttribute(name) {
        return this.attrs.has(name);
    }
    removeAttribute(name) {
        this.attrs.delete(name);
    }
    append(...nodes) {
        for (const given of nodes) {
            const node = given instanceof Element ? given : new Text(given);
            node.remove();
            node.parent = this;
            this.nodes.push(node);
        }
    }
    remove() {
        if (this.parent) this.parent.nodes.splice(this.parent.nodes.indexOf(this), 1);
        this.parent = null;
    }
    replaceChildren(...nodes) {
        for (const node of this.nodes) node.parent = null;
        this.nodes = [];
        this.append(...nodes);
    }
    replaceWith(node) {
        const parent = this.parent;
        node.remove();
        parent.nodes[parent.nodes.indexOf(this)] = node;
        node.parent = parent;
        this.parent = null;
    }
    contains(node) {
        for (let at = node; at; at = at.parent) if (at === this) return true;
        return false;
    }
    addEventListener(type, handler) {
        (this.listeners[type] = this.listeners[type] || []).push(handler);
    }
    get textContent() {
        return this.nodes.map((node) => node.textContent).join("");
    }
    get innerHTML() {
        return this.nodes.map((node) => node.outerHTML).join("");
    }
    get outerHTML() {
        return `<${this.tagName}${[...this.attrs].map(([name, value]) => ` ${name}="${escaped(value)}"`).join("")}>${this.innerHTML}</${this.tagName}>`;
    }
    /** Every element inside this one, in the document's order. */
    inside() {
        return this.children.flatMap((child) => [child, ...child.inside()]);
    }
    querySelectorAll(selector) {
        const lists = selector.split(",").map(steps);
        return this.inside().filter((el) => lists.some((list) => fits(el, list, list.length - 1, this)));
    }
    querySelector(selector) {
        return this.querySelectorAll(selector)[0] || null;
    }
    closest(selector) {
        for (let at = this; at; at = at.parent) if (simple(at, selector)) return at;
        return null;
    }
    focus() {}
    scrollIntoView() {}
    getBoundingClientRect() {
        return { left: 0, top: 0, bottom: 0, width: 0, height: 0 };
    }
}

/** A turn of everything that is already on its way: the layer's answers are made at once, so nothing here waits on a clock. */
const settle = async () => {
    for (let turn = 0; turn < 50; turn++) await new Promise((resolve) => setImmediate(resolve));
};

/**
 * The page, opened on `layer` (what js/data.js is to it: `window.TeamsData`) at an address whose query is
 * `search`. The answer, once the page has started:
 *   root      the page's own element (`#app`)
 *   body      the document's body (the notice is put there)
 *   page      what the page hands out (`window.TeamsPage`: its state, and what a person's presses call)
 *   all       every element inside `#app` that a selector says
 *   failures  what the page wrote to the console as an error
 *   press     a press on an element: its listeners for a click are called, and what they started is let finish
 */
const open = async (layer, search) => {
    const body = new Element("body");
    const root = new Element("div");
    root.setAttribute("id", "app");
    root.setAttribute("aria-busy", "true");
    body.append(root);
    const failures = [];
    const document = {
        body,
        activeElement: null,
        createElement: (tag) => new Element(tag),
        createElementNS: (_, tag) => new Element(tag),
        getElementById: (id) => [body, ...body.inside()].find((el) => el.getAttribute("id") === id) || null,
        addEventListener() {},
    };
    const window = {
        TeamsData: layer,
        innerWidth: 1280,
        // (A wide window with a pointer: every pane is drawn at once.)
        matchMedia: () => ({ matches: false, addEventListener() {} }),
        addEventListener() {},
    };
    // (A notice takes itself away after a while: the timer is the page's, and it never holds a test open.)
    const later = (handler, ms) => setTimeout(handler, ms).unref();
    const html = readFileSync(site("index.html"), "utf8");
    // (js/data.js is the one the layer stands in for: a module, and the only script that is one.)
    for (const [, name] of html.matchAll(/<script(?![^>]*type="module")[^>]* src="(js\/[^"]+)"/g))
        new Function("window", "globalThis", "document", "location", "setTimeout", "console", readFileSync(site(name), "utf8"))(window, window, document, { search: search || "" }, later, { error: (...said) => failures.push(said.map(String).join(" ")) });
    await settle();
    const press = async (el) => {
        for (const handler of el.listeners.click || []) await handler({ currentTarget: el, target: el, preventDefault() {} });
        await settle();
    };
    return { root, body, page: window.TeamsPage, all: (selector) => root.querySelectorAll(selector), failures, press, settle };
};

/** What an element says, as a person reads it: its text with every run of spaces one space. */
const words = (el) => el.textContent.replace(/\s+/g, " ").trim();

module.exports = { open, words, settle };
