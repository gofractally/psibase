// THE SCREEN of the "choose your key type" mock, and the mock's own strip around it. Inside `#device`: Home's dock and
// its Settings frame (the real dock.css: `#settings`, `.st-…`), with one new section, "Account & keys". Outside it
// (`mk-…`): the mock's switches and Details. The screen reads and sends only through `KeyHooks` (hooks.js).
(function (root) {
    "use strict";
    const K = root.KeyHooks;
    const ME = "alice-2026", ROLE = "shop-2026", NET = "psinet";
    const $ = (id) => document.getElementById(id);
    const h = (tag, attrs, ...kids) => {
        const made = document.createElement(tag);
        for (const [k, v] of Object.entries(attrs || {})) {
            if (v === false || v === undefined || v === null) continue;
            if (k.startsWith("on")) made.addEventListener(k.slice(2), v);
            else made.setAttribute(k, v === true ? "" : v);
        }
        for (const kid of kids.flat(Infinity)) if (kid !== false && kid !== undefined && kid !== null) made.append(kid);
        return made;
    };
    const mark = (name, cls = "mark") => {
        let hue = 0;
        for (const c of name) hue = (hue * 31 + c.charCodeAt(0)) % 360;
        const made = h("span", { class: cls, "aria-hidden": "true" }, name.charAt(0).toUpperCase());
        made.style.setProperty("--h", String(hue));
        return made;
    };

    // THE WORDS ON THE CARDS: two sets of names to choose between (README). No technical name is on a card's face.
    const NAMES = {
        A: { k1: "Standard", r1: "Standard, passkey-style", p384: "Stronger", mldsa44: "Quantum-safe", mldsa65: "Quantum-safe, stronger", fndsa512: "Quantum-safe, compact (experimental)" },
        B: { k1: "Everyday", r1: "Everyday, device-style", p384: "Extra strong", mldsa44: "Future-proof", mldsa65: "Future-proof, extra strong", fndsa512: "Future-proof, small (experimental)" },
    };
    const ABOUT = {
        k1: "What most accounts use. Small and quick.",
        r1: "The same kind of key your phone or laptop keeps for passkeys. Small and quick.",
        p384: "A longer key of the same family, for a wider margin.",
        mldsa44: "Stays safe even against a future quantum computer.",
        mldsa65: "Quantum-safe with a wider margin.",
        fndsa512: "Quantum-safe and much smaller than the others. Experimental: it is new, and may change or be withdrawn.",
    };
    /** What it costs, in a person's words: how much larger each thing signed is than with the first card. */
    const cost = (t, base) => {
        const times = t.bytes / base;
        if (times <= 1) return "";
        const about = times < 2 ? "about one and a half times" : `about ${Math.round(times)}×`;
        return `Each thing you sign is ${about} larger, so it ${times < 2 ? "uses a little more fuel" : "costs more fuel every time"}.`;
    };

    const ui = { names: "A", role: false, chosen: null, passkey: null, saved: "", refused: "", list: false, details: false, scheme: "auto", allBuilt: false, fuelLow: false, passkeyUses: 0 };

    const drawTop = () => {
        $("net").replaceChildren(mark(`network ${NET}`, "mark net"), h("b", {}, NET), h("span", { class: "caret", "aria-hidden": "true" }, "▾"));
        $("here").replaceChildren(h("span", { class: "mark plain", "aria-hidden": "true" }, "⚙"), h("b", {}, "Settings"));
        const me = $("me");
        document.body.dataset.role = ui.role ? "1" : "";
        me.classList.toggle("path", ui.role);
        if (ui.role) {
            me.setAttribute("aria-label", `${ME} as ${ROLE}`);
            me.replaceChildren(h("span", { class: "crumbs" }, h("span", { class: "crumb" }, mark(ME, "avatar"), h("span", {}, ME)), h("span", { class: "sep", "aria-hidden": "true" }, "›"), h("span", { class: "crumb last" }, mark(ROLE, "mark role"), h("span", {}, ROLE))), h("span", { class: "deep" }, mark(ROLE, "mark role"), h("b", {}, ROLE), h("i", {}, "·1")), h("span", { class: "lvl" }, "Approve"), h("span", { class: "caret", "aria-hidden": "true" }, "▾"));
        } else {
            const fuel = () => h("span", { class: `fuel${ui.fuelLow ? " low" : ""}`, "aria-hidden": "true" }, h("i", { style: `width:${ui.fuelLow ? 3 : 82}%` }));
            me.setAttribute("aria-label", `Your account: ${ME}, fuel ${ui.fuelLow ? 3 : 82}%`);
            me.replaceChildren(mark(ME, "avatar"), h("span", { class: "who" }, h("span", { class: "acct" }, ME), fuel()), h("span", { class: "ava" }, mark(ME, "avatar"), fuel()), h("span", { class: "caret", "aria-hidden": "true" }, "▾"));
        }
    };

    const SECTIONS = [
        ["general", "General", "Appearance, installing, where apps open"],
        ["apps", "Apps", "What each app may do while closed, and whom it may contact"],
        ["account", "Account & keys", "The kind of key your account shows to the network"],
        ["keys", "Published keys", "The keys others seal messages to you with"],
    ];
    const apply = () => {
        const chosen = ui.chosen;
        ui.refused = ui.saved = "";
        // (Asked before the passkey is: a passkey is not used for something that cannot be sent.)
        if (ui.fuelLow) {
            ui.refused = K.apply(ME, chosen).why;
            return draw();
        }
        ui.passkey = () => {
            ui.passkeyUses++;
            const answer = K.apply(ME, chosen);
            if (answer.ok) {
                ui.saved = `Saved. Your account now uses “${NAMES[ui.names][chosen]}”.`;
                ui.chosen = null;
            } else ui.refused = answer.why;
        };
        draw();
    };
    const card = (t, inUse, base) => {
        const on = (ui.chosen ?? inUse) === t.id;
        const off = !t.built;
        const words = cost(t, base);
        return h(
            "div",
            { class: `kt-card${on ? " on" : ""}${off ? " off" : ""}`, "data-type": t.id, "data-state": off ? "unavailable" : t.id === inUse ? "in-use" : "can" },
            h(
                "label",
                { class: "kt-face" },
                h("input", { type: "radio", name: "kt", value: t.id, checked: on, disabled: off, onchange: () => ((ui.chosen = t.id === inUse ? null : t.id), (ui.saved = ui.refused = ""), draw()) }),
                h("span", { class: "kt-radio", "aria-hidden": "true" }),
                h("span", { class: "kt-words" }, h("b", {}, NAMES[ui.names][t.id]), h("span", { class: "kt-about" }, ABOUT[t.id]), words && h("span", { class: "kt-cost" }, words)),
                t.id === inUse ? h("span", { class: "kt-chip use" }, "In use") : off ? h("span", { class: "kt-chip" }, "Not available yet") : null,
            ),
            h("details", { class: "kt-more" }, h("summary", {}, "Details"), h("dl", {}, h("dt", {}, "Technical name"), h("dd", {}, t.tech), h("dt", {}, "Signature size"), h("dd", {}, `${t.bytes.toLocaleString("en")} bytes on every transaction`)), h("p", {}, "Your sign-in and your secret do not change; only the key your account shows to the network changes. You can switch back at any time.")),
        );
    };
    const accountSection = () => {
        const inUse = K.inUse(ME);
        const types = K.types();
        const base = types[0].bytes;
        return [
            h("h3", { class: "st-group", id: "kt-head" }, "Choose your key type"),
            h("div", { class: "kt-cards", role: "radiogroup", "aria-labelledby": "kt-head" }, types.map((t) => card(t, inUse, base))),
            h("p", { class: "said", id: "kt-same" }, "Whichever you choose, you sign in the same way. Nothing to copy, type or keep."),
            ui.refused && h("div", { class: "na-refusal", id: "kt-refused", role: "alert" }, h("p", {}, ui.refused)),
            ui.saved && h("p", { class: "na-hint", "data-tone": "good", id: "kt-saved", role: "status" }, ui.saved),
            h("div", { class: "row kt-row" }, h("button", { class: "press", type: "button", id: "kt-apply", disabled: !ui.chosen, onclick: apply }, "Apply")),
        ];
    };
    /** IN A ROLE: keys belong to the person. The section says so and offers the one way to them; no cards are drawn. */
    const roleSection = () => [h("div", { class: "st-card" }, h("div", { class: "item", id: "kt-role" }, mark(ROLE, "mark role big"), h("div", {}, h("b", {}, `${ROLE} has no key of its own`), h("small", {}, `You act as ${ROLE} with your own key. To change your key, return to your own account.`)))), h("div", { class: "row kt-row" }, h("button", { class: "press", type: "button", id: "kt-return", onclick: () => ((ui.role = false), draw()) }, `Return to @${ME}`))];
    const settings = () => {
        const narrow = document.body.dataset.width === "narrow";
        const showList = narrow ? ui.list : true;
        const showMain = !narrow || !ui.list;
        const of = SECTIONS[2];
        const list =
            showList &&
            h(
                "nav",
                { class: "st-list", "aria-label": "Settings" },
                h("h1", { id: "st-top", tabindex: "-1" }, "Settings"),
                h("div", { class: showMain ? "st-side" : "st-card" }, SECTIONS.map(([id, name, about]) => h("button", { class: `item${showMain && id === "account" ? " on" : ""}`, type: "button", "data-settings-go": id, ...(id === "account" ? { onclick: () => ((ui.list = false), draw()) } : { "data-inert": "", title: "Not part of this mock" }) }, h("div", {}, name, !showMain && h("small", {}, about)), !showMain && h("span", { class: "chev", "aria-hidden": "true" }, "›")))),
            );
        const main =
            showMain &&
            h("div", { class: "st-main" }, narrow && h("button", { class: "st-back", type: "button", id: "st-back", onclick: () => ((ui.list = true), draw()) }, h("span", { "aria-hidden": "true" }, "‹"), " Settings"), h("header", { class: "st-head" }, h("h2", { id: "st-title", tabindex: "-1" }, of[1]), h("p", {}, ui.role ? `Settings for you in ${ROLE}.` : `${of[2]}.`)), h("div", { class: "st-pane", "data-section": "account" }, ui.role ? roleSection() : accountSection()));
        const made = h("section", { id: "settings", "aria-label": "Settings", class: showMain ? (showList ? "st-two" : "st-one") : "st-only-list" }, list, main);
        return made;
    };
    const passkeySheet = () => h("div", { id: "ax-passkey", role: "dialog", "aria-modal": "true", "aria-label": "Passkey" }, h("div", { class: "card" }, h("div", { class: "ax-pk-ico", "aria-hidden": "true" }, "☝"), h("b", {}, "Use your passkey"), h("p", {}, `Change your account’s key to “${NAMES[ui.names][ui.chosen]}”`), h("small", { class: "dim" }, "Stand-in for your device’s own passkey prompt."), h("div", { class: "row" }, h("button", { class: "press", type: "button", id: "pk-go", onclick: () => { const then = ui.passkey; ui.passkey = null; then(); draw(); } }, "Continue"), h("button", { class: "press quiet", type: "button", id: "pk-no", onclick: () => ((ui.passkey = null), draw()) }, "Cancel"))));

    // ---- the mock's own strip ----
    const COLS = ["account", "verifier", "type", "keyFingerprint"];
    const drawChrome = () => {
        const seg = (id, label, pressed, onclick) => h("button", { class: "mk-seg", type: "button", id, "aria-pressed": String(pressed), onclick }, label);
        $("mk-who").replaceChildren(h("span", { class: "mk-lab" }, "You are"), seg("mk-as-person", "alice", !ui.role, () => ((ui.role = false), draw())), seg("mk-as-role", "alice as shop-2026", ui.role, () => ((ui.role = true), (ui.chosen = null), (ui.saved = ui.refused = ""), draw())));
        $("mk-built").replaceChildren(h("span", { class: "mk-lab" }, "Pretend all are built"), seg("mk-built-off", "No", !ui.allBuilt, () => ((ui.allBuilt = false), K.pretendAllBuilt(false), (ui.chosen = null), draw())), seg("mk-built-on", "Yes", ui.allBuilt, () => ((ui.allBuilt = true), K.pretendAllBuilt(true), draw())));
        $("mk-fuel").replaceChildren(h("span", { class: "mk-lab" }, "Fuel"), seg("mk-fuel-ok", "Enough", !ui.fuelLow, () => ((ui.fuelLow = false), K.fuelLow(false), (ui.refused = ""), draw())), seg("mk-fuel-low", "Too low", ui.fuelLow, () => ((ui.fuelLow = true), K.fuelLow(true), draw())));
        $("mk-names").replaceChildren(h("span", { class: "mk-lab" }, "Names"), seg("mk-names-A", "A", ui.names === "A", () => ((ui.names = "A"), draw())), seg("mk-names-B", "B", ui.names === "B", () => ((ui.names = "B"), draw())));
        $("mk-scheme").replaceChildren(...["dark", "auto", "light"].map((s) => seg(`mk-scheme-${s}`, s.charAt(0).toUpperCase() + s.slice(1), ui.scheme === s, () => ((ui.scheme = s), draw()))));
        if (ui.scheme === "auto") delete document.documentElement.dataset.scheme;
        else document.documentElement.dataset.scheme = ui.scheme;
        const tx = K.last();
        const now = K.state()["auth-sig"][ME];
        const tr = (label, r, other) => h("tr", {}, h("th", {}, label), COLS.map((k) => h("td", { class: other && r[k] !== other[k] ? "mk-ch" : "" }, r[k])));
        $("mk-details").classList.toggle("open", ui.details);
        $("mk-details-sum").setAttribute("aria-expanded", String(ui.details));
        $("mk-details-sum").replaceChildren(h("span", { "aria-hidden": "true" }, ui.details ? "▾" : "▸"), h("b", {}, "Details"), h("span", { class: "mk-dim" }, tx ? ` last sent: #${tx.no} ${tx.actions[0]}` : " nothing sent yet"));
        $("mk-details-body").replaceChildren(
            ...(ui.details
                ? [
                      h("div", { class: "mk-col" }, h("h3", {}, "Sent"), ui.chosen && h("div", { class: "mk-will" }, h("div", { class: "mk-dim" }, "Apply will send (proposed), after ONE passkey use:"), h("pre", {}, `${ME} → auth-sig::setKey(<the ${ui.chosen} key from the same secret>)`)), tx ? [h("div", { class: "mk-dim" }, `Last sent — transaction #${tx.no}: ${tx.title}`), h("pre", { id: "mk-actions" }, tx.actions.join("\n")), h("table", { class: "mk-kv" }, h("tbody", {}, h("tr", {}, h("th", {}, "Signs"), h("td", {}, tx.signer)), h("tr", {}, h("th", {}, "Pays"), h("td", {}, tx.payer)), h("tr", {}, h("th", {}, "Key"), h("td", {}, tx.key)))), h("ul", { class: "mk-notes" }, tx.notes.map((n) => h("li", {}, n)))] : h("p", { class: "mk-dim" }, "Nothing has been sent yet.")),
                      h("div", { class: "mk-col" }, h("h3", {}, "Changed"), tx ? h("div", { class: "mk-table" }, h("div", { class: "mk-tname" }, h("code", {}, "auth-sig"), " row ", h("code", {}, ME)), h("table", {}, h("thead", {}, h("tr", {}, h("th", {}), COLS.map((k) => h("th", {}, k)))), h("tbody", {}, tr("before", tx.changes[0].before, tx.changes[0].after), tr("after", tx.changes[0].after, tx.changes[0].before)))) : h("p", { class: "mk-dim" }, "—"), h("h3", {}, "Chain state now (proposed)"), h("div", { class: "mk-table" }, h("table", {}, h("thead", {}, h("tr", {}, COLS.map((k) => h("th", {}, k)))), h("tbody", {}, h("tr", {}, COLS.map((k) => h("td", {}, now[k])))))), h("p", { class: "mk-dim" }, `Passkey uses so far: ${ui.passkeyUses}. Transactions so far: ${K.log().length}.`)),
                  ]
                : []),
        );
    };
    const draw = () => {
        document.body.dataset.width = $("device").clientWidth <= 700 ? "narrow" : "wide";
        document.body.dataset.signed = "in";
        drawTop();
        const stage = $("stage");
        const keep = stage.scrollTop;
        const open = [...stage.querySelectorAll("details[open]")].map((d) => d.closest("[data-type]")?.dataset.type);
        stage.replaceChildren(settings(), ...(ui.passkey ? [passkeySheet()] : []));
        for (const id of open) stage.querySelector(`[data-type="${id}"] details`)?.setAttribute("open", "");
        stage.scrollTop = keep;
        drawChrome();
    };
    root.Mock = { ui, hooks: K, draw };
    const start = () => {
        $("mk-details-sum").addEventListener("click", () => ((ui.details = !ui.details), draw()));
        window.addEventListener("resize", draw);
        draw();
    };
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
    else start();
})(window);
