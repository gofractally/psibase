// THE SCREENS of the account walk-through mock, and the mock's own strip around them.
// Inside `#device` is the PRODUCT as proposed: Home's dock (index.html's elements under their own ids, styled by the
// real dock.css and roles.css), the account's page (the account page's real sheets: base.css, shared.css, page.css)
// and a hand-drawn Files. Everything outside `#device` (ids `mk-…`) is the mock's: the steps, who you are, Details.
// The screens read and send ONLY through `AccountHooks` (hooks.js).
(function (root) {
    "use strict";
    const S = root.AccountHooks;
    const K = root.KeyHooks;
    const { flows, steps, A, B, C, SHOP } = root.Walk;
    const NET = "psinet";
    const $ = (id) => document.getElementById(id);

    /** An element: attributes (`on…` are listeners, `class`, `text`), then its children. */
    const h = (tag, attrs, ...kids) => {
        const made = document.createElement(tag);
        for (const [k, v] of Object.entries(attrs || {})) {
            if (v === false || v === undefined || v === null) continue;
            if (k.startsWith("on")) made.addEventListener(k.slice(2), v);
            else if (k === "text") made.textContent = v;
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
    const face = (name, cls = "") => mark(name, `pic ${S.PEOPLE.includes(name) ? "" : "sq "}${cls}`);
    const short = (name) => name.split("-")[0];

    // ---- where the screen is ----
    const ui = { person: A, role: null, route: { page: "home" }, panel: null, ask: null, confirm: null, passkeyAge: 20, passkey: null, form: {}, said: null, step: 0, finished: false, details: false, steps: false, scheme: "auto" };
    const go = (route, said) => {
        ui.route = route;
        ui.form = {};
        ui.panel = null;
        ui.said = said || null;
        draw();
    };

    /** A NAME AS IT IS TYPED: put right, never handed back to be fixed. Lower case, hyphens for spaces, no double hyphen. */
    const nameOf = (text) =>
        text
            .toLowerCase()
            .replace(/[\s_.]+/g, "-")
            .replace(/[^a-z0-9-]/g, "")
            .replace(/-{2,}/g, "-")
            .replace(/^-+/, "")
            .slice(0, 18);
    /** A field for a name: what is typed is put right at each key; `changed` is told the name. */
    const nameField = (id, value, example, label, changed) => {
        const input = h("input", { class: "na-field", id, value: value || "", placeholder: example, "aria-label": label, autocomplete: "off", autocapitalize: "none", spellcheck: "false", inputmode: "text" });
        input.addEventListener("input", () => {
            const now = nameOf(input.value);
            if (input.value !== now) input.value = now;
            changed(now);
        });
        return input;
    };
    /** A send that asks for the passkey first: the device's own prompt, which the mock only stands in for. */
    const withPasskey = (why, then) => {
        ui.passkey = { why, then };
        draw();
    };
    /** After a send: what it answered, said on the page. */
    const sent = (answer, onOk) => {
        if (answer.ok) return (ui.keyTx = null), onOk(answer);
        ui.form.refused = answer.why;
        draw();
    };

    // =====================================================================================================
    // THE DOCK'S BAR: the network, the app in front, the person and the role in use, fuel. Nothing of any app's.
    // =====================================================================================================
    const HERE = { files: ["Files", "files"], account: ["Accounts", "accounts"], accounts: ["Accounts", "accounts"], store: ["App Store", "appstore"], site: [SHOP, SHOP] };
    const fuelLine = () => h("span", { class: "fuel", "aria-hidden": "true" }, h("i", { style: "width:82%" }));
    const drawTop = () => {
        $("net").replaceChildren(mark(`network ${NET}`, "mark net"), h("b", {}, NET), h("span", { class: "caret", "aria-hidden": "true" }, "▾"));
        const here = HERE[ui.route.page];
        $("here").replaceChildren(...(here ? [mark(here[1]), h("b", {}, here[0])] : []));
        $("slash").hidden = !here;
        const me = $("me");
        me.setAttribute("aria-expanded", String(ui.panel === "me"));
        document.body.dataset.role = ui.role ? "1" : "";
        me.classList.toggle("path", !!ui.role);
        if (ui.role) {
            const owner = S.standing(ui.person, ui.role).owner;
            me.setAttribute("aria-label", `${ui.person} as ${ui.role}`);
            me.replaceChildren(
                h("span", { class: "crumbs" }, h("span", { class: "crumb" }, mark(ui.person, "avatar"), h("span", {}, ui.person)), h("span", { class: "sep", "aria-hidden": "true" }, "as"), h("span", { class: "crumb last" }, mark(ui.role, "mark role"), h("span", {}, ui.role))),
                h("span", { class: "deep" }, mark(ui.role, "mark role"), h("b", {}, ui.role), h("i", {}, "·1")),
                h("span", { class: "lvl", id: "role-level" }, owner ? "Owner" : S.account(ui.role).control.kind === "team" ? "Member" : "Manager"),
                h("span", { class: "caret", "aria-hidden": "true" }, "▾"),
            );
            return;
        }
        me.setAttribute("aria-label", `Your account: ${ui.person}, fuel 82%`);
        me.replaceChildren(mark(ui.person, "avatar"), h("span", { class: "who" }, h("span", { class: "acct" }, ui.person), fuelLine()), h("span", { class: "ava" }, mark(ui.person, "avatar"), fuelLine()), h("span", { class: "caret", "aria-hidden": "true" }, "▾"));
    };

    // ---- the account's drop-down: as the dock draws it, with the roles; "Accounts you own" is the proposal's ----
    const enterRole = (account) => {
        ui.role = account;
        go({ page: "home" });
    };
    const roleRows = () => {
        const mine = S.managed(ui.person).filter((name) => name !== ui.role);
        if (!mine.length) return [h("div", { class: "head" }, h("span", {}, "Roles")), h("p", { class: "said", id: "roles-none" }, "No roles yet. An account you own or manage shows here.")];
        return [
            h("div", { class: "head" }, h("span", {}, "Roles")),
            ...mine.map((name) => {
                const st = S.standing(ui.person, name);
                return h("button", { class: "item role-row", type: "button", "data-role-enter": name, "aria-label": `Act as ${name}`, onclick: () => enterRole(name) }, mark(name, "mark role"), h("div", {}, h("span", { class: "name" }, name), h("small", {}, st.owner && st.manager ? "You own and manage it" : st.owner ? "You own it" : "You manage it")), h("span", { class: "chev", "aria-hidden": "true" }, "›"));
            }),
        ];
    };
    const ownedRows = () => {
        const owned = S.owned(ui.person);
        const listed = S.listings().filter((l) => l.listingOwner === ui.person).map((l) => l.account);
        if (!owned.length && !listed.length) return [];
        return [
            h("div", { class: "head" }, h("span", {}, "Accounts you own")),
            ...owned.map((name) => h("button", { class: "item role-row", type: "button", "data-own-page": name, onclick: () => go({ page: "account", account: name }) }, mark(name, "mark role"), h("div", {}, h("span", { class: "name" }, name), h("small", {}, "Owner, manager, recovery contact")), h("span", { class: "chev", "aria-hidden": "true" }, "›"))),
            ...listed.map((name) => h("button", { class: "item role-row", type: "button", "data-own-page": name, onclick: () => go({ page: "account", account: name }) }, mark(name, "mark role"), h("div", {}, h("span", { class: "name" }, name), h("small", {}, "On the market")), h("span", { class: "chev", "aria-hidden": "true" }, "›"))),
        ];
    };
    const inert = (label) => h("button", { class: "item", type: "button", "data-inert": "", title: "Not part of this mock" }, label);
    const mePanel = () => {
        if (ui.role)
            return [
                h("button", { class: "item ret-row", type: "button", id: "role-return", onclick: () => ((ui.role = null), go({ page: "home" })) }, `← Return to @${ui.person}`),
                h("div", { class: "rule" }),
                h("div", { class: "item", id: "me-who" }, mark(ui.role, "mark role big"), h("div", {}, h("b", {}, ui.role), h("small", { id: "role-path" }, `${ui.person} as ${ui.role} · ${S.standing(ui.person, ui.role).owner ? "Owner" : "Manager"}`))),
                h("p", { class: "said bill", id: "role-billed" }, `You (@${ui.person}) pay for what you send as ${ui.role}.`),
                h("div", { class: "rule" }),
                h("button", { class: "item", type: "button", id: "me-security", onclick: () => go({ page: "account", account: ui.role }) }, `How ${ui.role} is controlled`),
                inert("Settings"),
                inert("Sign out"),
            ];
        return [
            h("div", { class: "item", id: "me-who" }, mark(ui.person, "avatar big"), h("div", {}, h("b", {}, h("span", { class: "acct" }, ui.person)), h("small", {}, "Signed in, for every app here"))),
            h("div", { class: "rule" }),
            h("button", { class: "item fuel-row", type: "button", "data-inert": "", title: "Not part of this mock" }, h("div", { class: "line" }, h("span", {}, "Fuel ", h("span", { class: "dim" }, "82%")), h("span", { class: "dim" }, "Get resources ›")), h("span", { class: "fuel" }, h("i", { style: "width:82%" }))),
            h("div", { class: "rule" }),
            h("button", { class: "item dim", type: "button", "data-inert": "", title: "Not part of this mock" }, "Log in to another account"),
            h("div", { class: "rule" }),
            h("button", { class: "item dim", type: "button", id: "me-new-account", onclick: () => go({ page: "new" }) }, "＋ Create a new account"),
            h("div", { class: "rule" }),
            ...roleRows(),
            ...ownedRows(),
            h("div", { class: "rule" }),
            inert("Sign-in & security"),
            inert("Settings"),
            inert("Sign out"),
        ];
    };

    // =====================================================================================================
    // HOME'S OWN PAGE: what waits for the person first, then their apps.
    // =====================================================================================================
    const APPS = [
        ["accounts", "Accounts", "Your account and the accounts you own or manage"],
        ["files", "Files", "Your files and folders, and your website"],
        ["appstore", "App Store", "Find apps, and list your own"],
        ["wallet", "Wallet", "What you hold, and sending it"],
        ["chat", "Chat", "Talk with people here"],
    ];
    const OPENS = { files: (as) => ({ page: "files", account: as }), accounts: () => ({ page: "accounts" }), appstore: () => ({ page: "store" }) };
    const waitCard = (id, who, title, sub, press, quiet) =>
        h("div", { class: "ax-wait", id, role: "status" }, h("div", { class: "ax-wait-top" }, mark(who, "mark role big"), h("div", {}, h("b", {}, title), h("small", {}, sub))), h("div", { class: "row" }, press, quiet));
    const homePage = () => {
        const as = ui.role || ui.person;
        const offers = ui.role ? [] : S.offersFor(ui.person);
        const resets = ui.role ? [] : S.resetsFor(ui.person).filter((r) => r.mine);
        return h(
            "section",
            { id: "desktop" },
            h("h1", { id: "hello" }, `Welcome to ${NET}`),
            h("p", { id: "lead" }, ui.role ? `You are acting as ${ui.role}. What you open, you open as ${ui.role}.` : ""),
            ui.said && h("p", { class: "na-hint", "data-tone": "good", role: "status", id: "home-said" }, ui.said),
            ...resets.map((r) =>
                waitCard(
                    "reset-card",
                    r.account,
                    `${r.by} asked to become the owner of ${r.account}`,
                    `${r.by} is its recovery contact. Unless you cancel, ${r.newOwner} becomes the owner in ${S.WAIT_DAYS} days. Until then nothing changes and you stay the owner.`,
                    h("button", { class: "press", type: "button", id: "reset-cancel", onclick: () => sent(S.cancelRecovery(ui.person, r.account), () => go({ page: "account", account: r.account }, `The reset is cancelled. You are still the owner of ${r.account}.`)) }, "Cancel the reset"),
                    h("button", { class: "press quiet", type: "button", onclick: () => go({ page: "account", account: r.account }) }, `See ${r.account}`),
                ),
            ),
            ...(ui.role ? [] : S.proposalsFor(ui.person)).map((p) =>
                waitCard(
                    "approve-card",
                    p.account,
                    `${p.by} asks ${p.account} to deploy ${p.folder}`,
                    `${p.plain ? `${p.have} of ${p.need} approvals so far` : `A weight of ${p.have} of the ${p.need} needed so far`}. If you approve, ${F.code} becomes the app ${p.account} runs and ${F.site}/ its website${p.have + (S.account(p.account).control.members.find((m) => m.account === ui.person)?.weight ?? 0) >= p.need ? ", at once" : ", once enough have approved"}.`,
                    h("button", { class: "press", type: "button", id: "proposal-approve", onclick: () => sent(S.approve(ui.person, p.id), (answer) => go({ page: "account", account: p.account }, answer.tx.title === "Approve" ? "Approved. It still waits for more." : `Approved. ${p.account} is deployed.`)) }, "Approve"),
                    h("button", { class: "press quiet", type: "button", onclick: () => go({ page: "account", account: p.account }) }, `See ${p.account}`),
                ),
            ),
            ...offers.map((o) =>
                waitCard(
                    "offer-card",
                    o.account,
                    `${o.from} wants to give you ${o.account}`,
                    `If you accept, you become its owner: you decide who manages it, who its recovery contact is, and who owns it next. Nothing is yours until you accept.`,
                    h("button", { class: "press", type: "button", id: "offer-accept", onclick: () => sent(S.acceptOwnership(ui.person, o.account), () => go({ page: "account", account: o.account }, `${o.account} is yours now.`)) }, "Accept"),
                    h("button", { class: "press quiet", type: "button", id: "offer-later", onclick: () => ((ui.said = `Left for later. ${o.from} still owns ${o.account}.`), draw()) }, "Not now"),
                ),
            ),
            h("h2", { id: "mine-head", class: "list-head" }, ui.role ? `${ui.role}’s apps` : "Your apps"),
            h(
                "div",
                { id: "tiles" },
                APPS.map(([id, name, about]) =>
                    OPENS[id]
                        ? h("a", { class: "app-row", href: "#", "data-open": id, "aria-label": `Open ${name}`, onclick: (e) => (e.preventDefault(), go(OPENS[id](as))) }, mark(id), h("span", { class: "app-words" }, h("b", {}, name), h("small", {}, about)), h("span", { class: "app-open", "aria-hidden": "true" }, "Open"))
                        : h("div", { class: "app-row ax-inert", title: "Not part of this mock" }, mark(id), h("span", { class: "app-words" }, h("b", {}, name), h("small", {}, about))),
                ),
            ),
        );
    };

    // ---- "New account": the dock's own page (new-account.ts), its elements and its words ----
    const newPage = () => {
        const made = ui.route.made;
        if (made)
            return h(
                "section",
                { id: "new-account", "aria-labelledby": "na-title" },
                h("h1", { id: "na-title", tabindex: "-1" }, `${made} is yours`),
                h("div", { class: "na-after" }, h("p", { class: "na-line" }, `Owned by @${ui.person}. You pay for what it does.`), h("p", { class: "na-line dim" }, "For now you are also its manager and its recovery contact. You can change each."), h("div", { class: "row" }, h("button", { class: "press", type: "button", id: "na-see", onclick: () => go({ page: "account", account: made }) }, "See how it is controlled"), h("button", { class: "press quiet", type: "button", id: "na-done", onclick: () => go({ page: "home" }) }, "Done"))),
            );
        const hint = h("p", { class: "na-hint", id: "na-hint", role: "status" });
        const primary = h("button", { class: "press", type: "submit", id: "na-go" }, "Create account");
        const sync = (name) => {
            ui.form.name = name;
            const taken = name.length >= 4 && S.exists(name);
            const ok = name.length >= 4 && /\d/.test(name) && !/-$/.test(name) && !taken;
            hint.textContent = !name ? "Lower-case letters, digits and hyphens. We put it right as you type." : taken ? "That one is taken. Try another." : ok ? `${name} is free.` : name.length < 4 ? "At least 4 characters." : !/\d/.test(name) ? "A free name has a digit in it, like a year." : "It cannot end with a hyphen.";
            hint.dataset.tone = !name ? "" : ok ? "good" : taken ? "stop" : "";
            primary.disabled = !ok;
        };
        const input = nameField("na-name", ui.form.name, "shop-2026", "Name of the new account", sync);
        const form = h(
            "form",
            { class: "na-form", novalidate: true, onsubmit: (e) => (e.preventDefault(), sent(S.create(ui.person, ui.form.name), () => go({ page: "new", made: input.value }))) },
            input,
            hint,
            h("p", { class: "na-line", id: "na-owned" }, `Owned by @${ui.person}. You pay for what it does.`),
            h("p", { class: "na-line dim", id: "na-cost" }, "You pay the usual cost of sending it."),
            ui.form.refused && h("div", { class: "na-refusal", id: "na-refusal", role: "alert" }, h("p", {}, ui.form.refused)),
            h("div", { class: "row" }, primary, h("button", { class: "press quiet", type: "button", id: "na-cancel", onclick: () => go({ page: "home" }) }, "Cancel")),
        );
        sync(ui.form.name || "");
        return h("section", { id: "new-account", "aria-labelledby": "na-title" }, h("h1", { id: "na-title", tabindex: "-1" }, "New account"), form);
    };

    // =====================================================================================================
    // THE ACCOUNT'S PAGE: Owner, Manager, Recovery contact. What can be changed depends on who is looking.
    // =====================================================================================================
    const frame = (...kids) => h("div", { class: "frame" }, h("div", { class: "acct-page", id: "page" }, kids));
    const banner = (tone, ico, title, sub, ...acts) => h("div", { class: `banner ${tone}`, role: "status" }, h("span", { class: "ico", "aria-hidden": "true" }, ico), h("div", { class: "ax-grow" }, h("b", {}, title), sub && h("small", {}, sub), acts.length ? h("div", { class: "pc-acts" }, acts) : null));
    const whoChip = (name, you) => h("span", { class: "ax-who" }, face(name, "sm"), h("span", {}, name), you && h("span", { class: "you" }, "you"));
    const line = (id, title, small, who, act) => h("div", { class: "pc-row", "data-line": id }, h("div", {}, h("b", {}, title), h("small", {}, small)), who, act || h("span", { class: "ax-noact", "aria-hidden": "true" }));
    const change = (id, label, onclick) => h("button", { class: "go quiet", type: "button", id, onclick }, label);
    const back = (account, label) => h("button", { class: "back plain", type: "button", id: "ax-back", onclick: () => go({ page: "account", account }) }, `‹ ${label || account}`);
    const refusedLine = () => ui.form.refused && h("div", { class: "banner bad", role: "alert", id: "ax-refused" }, h("span", { class: "ico", "aria-hidden": "true" }, "!"), h("div", {}, h("b", {}, "Not done"), h("small", {}, ui.form.refused)));
    const memberName = (m) => (m.account ? short(m.account) : m.label);
    const andList = (names) => (names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`);
    const COUNT = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight"];
    /**
     * WHAT A TEAM'S WEIGHTS AND THRESHOLD MEAN, in a person's words: who is enough alone, which few together; or that
     * it can never be met. `met`: whether anybody can ever reach it.
     */
    const meaning = (members, need) => {
        const total = members.reduce((sum, m) => sum + m.weight, 0);
        if (!members.length || need > total) return { met: false, words: "Cannot be met — raise a weight or lower the threshold." };
        if (members.every((m) => m.weight === members[0].weight)) {
            const k = Math.ceil(need / members[0].weight);
            return { met: true, words: k === 1 ? "Any one member is enough." : k === members.length ? `All ${COUNT[k] ?? k} must approve.` : `Any ${COUNT[k] ?? k} of the ${COUNT[members.length] ?? members.length} must approve.` };
        }
        const alone = members.filter((m) => m.weight >= need);
        const rest = members.filter((m) => m.weight < need);
        // (The smallest groups of the others that reach it: every group none of whose members could be left out.)
        const groups = [];
        for (let bits = 1; bits < 1 << rest.length; bits++) {
            const group = rest.filter((_, i) => bits & (1 << i));
            const sum = group.reduce((x, m) => x + m.weight, 0);
            if (sum >= need && group.every((m) => sum - m.weight < need)) groups.push(group);
        }
        const parts = [];
        if (alone.length) parts.push(`${andList(alone.map(memberName)).replace(/ and /, " or ")} alone is enough`);
        if (groups.length) {
            const size = groups[0].length;
            const inAny = rest.filter((m) => groups.some((g) => g.includes(m)));
            const choose = (n, k) => (k === 0 ? 1 : (n * choose(n - 1, k - 1)) / k);
            if (groups.every((g) => g.length === size) && groups.length === choose(inAny.length, size)) parts.push(size === inAny.length ? `${andList(inAny.map(memberName))} together` : `any ${COUNT[size] ?? size} of ${andList(inAny.map(memberName))}`);
            else parts.push(...groups.slice(0, 3).map((g) => g.map(memberName).join(" with ")), ...(groups.length > 3 ? [`${groups.length - 3} other ways`] : []));
        }
        const words = parts.join("; or ");
        // (A name is never given a capital it does not have.)
        return { met: true, words: `${alone.length ? words : words.charAt(0).toUpperCase() + words.slice(1)}.` };
    };
    const controlWords = (c) => (c.kind === "one" ? "One manager" : c.kind === "team" ? `A team of ${c.members.length}` : "Only the owner");

    // THE PATH: psinet / Accounts (the dock's bar: the network and the app, nothing more) and then, on the app's OWN page,
    // the account's name and its tabs: Profile · Security · Authority.
    const TABS = [["profile", "Profile"], ["security", "Security"], ["authority", "Authority"]];
    const standingOf = (name) => {
        if (name === ui.person) return "Your account";
        if (S.PEOPLE.includes(name)) return "A person’s account";
        const st = S.standing(ui.person, name);
        return `Account · ${st.owner ? "You are its owner" : st.manager ? "You manage it" : st.recovery ? "You are its recovery contact" : "You have no part in it"}`;
    };
    /**
     * "ABOUT": the other facts of an account, in a person's words, over the tabs. Compact; on a phone it is one line
     * that opens. (Where each fact comes from today, and which are not recorded at all: the mock's Details.)
     */
    const aboutBlock = (name) => {
        const a = S.about(name);
        if (!a) return null;
        const narrow = document.body.dataset.width === "narrow";
        const fact = (k, ...v) => h("div", { class: "ax-fact" }, h("dt", {}, k), h("dd", {}, v));
        const open = ui.about ?? !narrow;
        const made = h(
            "details",
            { class: "ax-about", id: "ax-about", open },
            h("summary", {}, h("b", {}, "About"), h("span", { class: "dim" }, `${a.status} · ${a.person ? `Invited by @${a.by}` : `Created by @${a.by}`}`)),
            h(
                "dl",
                {},
                fact(a.person ? "Invited by" : "Created by", `@${a.by}`),
                fact(a.person ? "Joined" : "Created", a.when),
                fact("Status", a.status),
                fact("Runs an app", a.app ? [`Yes — last updated ${a.app.updated}`, a.app.listed && h("button", { class: "ax-inline plain", type: "button", id: "ax-about-listing", onclick: () => go({ page: "store", sub: "app", account: name }) }, "See it in the App Store")] : "No app"),
                a.website && fact("Website", a.website),
                fact("Storage", a.storage),
                fact("Activity", `${a.signed} thing${a.signed === 1 ? "" : "s"} signed`),
                fact(a.person ? "Key last changed" : "Control last changed", a.changed === "never" ? "Not since it was created" : a.changed),
                a.person && fact("Accounts", `Owns ${a.owns} · manages ${a.manages}`),
            ),
        );
        made.addEventListener("toggle", () => (ui.about = made.open));
        return made;
    };
    /** Where each fact of "About" comes from today, for the mock's Details. */
    const ABOUT_SOURCES = [
        ["Status, activity, key or control last changed", "accounts row { account, authService, authSequence, txSequence }, its frozen table and total count (accounts service)", "recorded (as counters, not as times)"],
        ["Invited by", "invite's gift record { id, inviter, account, fromHost }", "recorded, but there is no lookup by account today"],
        ["Created by, Joined / Created (the date)", "—", "NOT RECORDED TODAY: neither the creator nor the creation time"],
        ["Runs an app, last updated", "setcode (code hash; the CodeSet event)", "recorded"],
        ["Website, storage", "files", "recorded"],
        ["App Store listing", "app-store", "recorded"],
        ["Owns / manages", "PROPOSED: nft holder and the account rules of this mock", "not today"],
    ];
    const acctHead = (name, tab, standing) => [
        h("nav", { class: "ax-path", "aria-label": "Where you are" }, h("button", { class: "back plain", type: "button", id: "ax-to-accounts", onclick: () => go({ page: "accounts" }) }, "‹ Accounts")),
        h("div", { class: "acct-top" }, face(name, "lg"), h("div", {}, h("h1", { "data-account": name }, name), h("p", { class: "dim", id: "ax-standing" }, standing ?? standingOf(name)))),
        aboutBlock(name),
        h("div", { class: "ptabs ax-tabs", role: "tablist" }, TABS.map(([id, label]) => h("button", { class: `tab${tab === id ? " on" : ""}`, type: "button", role: "tab", id: `ax-tab-${id}`, "aria-selected": String(tab === id), onclick: () => go({ page: "account", account: name, tab: id }) }, label))),
    ];
    /** PROFILE: the name, the picture and one line others see. Changed by whoever manages the account. */
    const profileTab = (name) => {
        const may = S.mayManage(ui.person, name);
        const f = ui.form;
        if (f.displayName === undefined) Object.assign(f, S.profile(name));
        const was = S.profile(name);
        const save = h("button", { class: "go lg off", type: "submit", id: "ax-profile-save", disabled: true }, "Save");
        const sync = () => ((save.disabled = f.displayName === was.displayName && f.line === was.line), save.classList.toggle("off", save.disabled));
        const field = (id, key, label, example, max) => {
            const input = h("input", { class: "na-field", id, value: f[key], placeholder: example, "aria-label": label, maxlength: String(max), autocomplete: "off", readonly: !may });
            input.addEventListener("input", () => ((f[key] = input.value), sync(), ($("ax-profile-card-name").textContent = f.displayName || name), ($("ax-profile-card-line").textContent = f.line || "Nothing said yet.")));
            return h("label", { class: "field" }, h("span", {}, label), input);
        };
        return [
            ui.said && banner("ok", "✓", ui.said),
            h("div", { class: "pcard ax-profile", id: "ax-profile-card" }, h("div", { class: "pc-head" }, face(name, "lg"), h("div", { class: "pc-words" }, h("h3", { id: "ax-profile-card-name" }, f.displayName || name), h("p", { class: "sub2" }, `@${name}`), h("p", { class: "sub2", id: "ax-profile-card-line" }, f.line || "Nothing said yet.")))),
            may
                ? h("form", { class: "form", novalidate: true, onsubmit: (e) => (e.preventDefault(), sent(S.setProfile(ui.person, name, { displayName: f.displayName.trim(), line: f.line.trim() }), () => go({ page: "account", account: name, tab: "profile" }, "Saved. This is what others see."))) }, field("ax-profile-name", "displayName", "Name", name === SHOP ? "Shop" : "Your name", 40), field("ax-profile-line", "line", "One line about it", "What it is, in a few words", 100), h("p", { class: "pays" }, "The picture is its letter until one is chosen. (Choosing a picture is not part of this mock.)"), refusedLine(), h("div", { class: "acts" }, save))
                : h("p", { class: "reason", id: "ax-profile-why" }, `Only somebody who manages ${name} can change its profile.`),
        ];
    };
    /** A PERSON'S OWN ACCOUNT: Profile; Security (their sign-in and the kind of key: the key-type cards); Authority (they own it themselves). */
    const KEY_NAMES = { k1: "Standard", r1: "Standard, passkey-style", p384: "Stronger", mldsa44: "Quantum-safe", mldsa65: "Quantum-safe, stronger", fndsa512: "Quantum-safe, compact (experimental)" };
    const KEY_ABOUT = { k1: "What most accounts use. Small and quick.", r1: "The same kind of key your phone or laptop keeps for passkeys. Small and quick.", p384: "A longer key of the same family, for a wider margin.", mldsa44: "Stays safe even against a future quantum computer.", mldsa65: "Quantum-safe with a wider margin.", fndsa512: "Quantum-safe and much smaller than the others. Experimental: it is new, and may change or be withdrawn." };
    const keyCards = (name) => {
        const inUse = K.inUse(name);
        const f = ui.form;
        const card = (t) => {
            const on = (f.keyType ?? inUse) === t.id;
            const times = t.bytes / K.types()[0].bytes;
            return h(
                "div",
                { class: `kt-card${on ? " on" : ""}${t.built ? "" : " off"}`, "data-type": t.id, "data-state": !t.built ? "unavailable" : t.id === inUse ? "in-use" : "can" },
                h("label", { class: "kt-face" }, h("input", { type: "radio", name: "kt", value: t.id, checked: on, disabled: !t.built, onchange: () => ((f.keyType = t.id === inUse ? undefined : t.id), (ui.said = null), draw()) }), h("span", { class: "kt-radio", "aria-hidden": "true" }), h("span", { class: "kt-words" }, h("b", {}, KEY_NAMES[t.id]), h("span", { class: "kt-about" }, KEY_ABOUT[t.id]), times > 1 && h("span", { class: "kt-cost" }, times < 2 ? "Each thing you sign is about one and a half times larger, so it uses a little more fuel." : `Each thing you sign is about ${Math.round(times)}× larger, so it costs more fuel every time.`)), t.id === inUse ? h("span", { class: "kt-chip use" }, "In use") : !t.built ? h("span", { class: "kt-chip" }, "Not available yet") : null),
            );
        };
        const apply = () =>
            withPasskey(`Change your account’s key to “${KEY_NAMES[f.keyType]}”`, () => {
                const answer = K.apply(name, f.keyType);
                if (!answer.ok) return (ui.form.refused = answer.why), draw();
                go({ page: "account", account: name, tab: "security" }, `Saved. Your account now uses “${KEY_NAMES[answer.tx.changes[0].after.type]}”.`);
                ui.keyTx = answer.tx;
                draw();
            });
        return [
            h("h2", { id: "kt-head" }, "Choose your key type"),
            h("div", { class: "kt-cards", role: "radiogroup", "aria-labelledby": "kt-head" }, K.types().map(card)),
            h("p", { class: "pays" }, "Whichever you choose, you sign in the same way. Nothing to copy, type or keep."),
            refusedLine(),
            h("div", { class: "acts" }, h("button", { class: `go lg${f.keyType ? "" : " off"}`, type: "button", id: "kt-apply", disabled: !f.keyType, onclick: apply }, "Apply")),
        ];
    };
    const personPage = (name) => {
        const tab = ui.route.tab || "profile";
        const mine = name === ui.person;
        if (tab === "profile") return frame(acctHead(name, tab), profileTab(name));
        if (tab === "security")
            return frame(
                acctHead(name, tab),
                ui.said && banner("ok", "✓", ui.said),
                mine
                    ? [h("div", { class: "pcard", id: "ax-sign-in" }, h("div", { class: "pc-head" }, h("span", { class: "pc-ico ok", "aria-hidden": "true" }, "✓"), h("div", { class: "pc-words" }, h("h3", {}, "You sign in with a passkey"), h("p", { class: "sub2" }, "Kept by your device. Nothing to remember, nothing to type."))), h("div", { class: "pc-row" }, h("div", {}, h("b", {}, "This device"), h("small", {}, "Added when you joined")), h("span", { class: "val" }, "In use"))), keyCards(name)]
                    : h("p", { class: "reason" }, `Only ${name} sees how ${name} signs in.`),
            );
        return frame(acctHead(name, tab), h("div", { class: "pcard", id: "ax-own-authority" }, h("div", { class: "pc-head" }, h("span", { class: "pc-ico", "aria-hidden": "true" }, "⚙"), h("div", { class: "pc-words" }, h("h3", {}, "How this account is controlled"), h("p", { class: "sub2" }, mine ? "This is your own account. You are its owner, and nobody manages it for you: you act as it by signing in." : `${name} is a person’s own account.`))), line("owner", "Owner", "Signs in as it.", whoChip(name, mine)), line("manager", "Manager", "Nobody else can act as it.", h("span", { class: "ax-who dim" }, "Nobody else")), line("recovery", "Recovery contact", "For a person’s own account, getting back in is part of Security. (Not part of this mock.)", h("span", { class: "ax-who dim" }, "—"))));
    };
    /** ACCOUNTS' FIRST PAGE: you, the accounts you own, the accounts you manage. */
    const accountsPage = () => {
        const owned = S.owned(ui.person);
        const managed = S.managed(ui.person).filter((name) => !owned.includes(name));
        const row = (name, small) => h("button", { class: "ax-acct-row", type: "button", "data-account-open": name, onclick: () => go({ page: "account", account: name, tab: "profile" }) }, face(name), h("span", { class: "ax-grow" }, h("b", {}, S.profile(name).displayName || name), h("small", {}, small)), h("span", { class: "dim", "aria-hidden": "true" }, "›"));
        const group = (title, names, small) => (names.length ? [h("h2", {}, title), h("div", { class: "list" }, names.map((name) => row(name, small(name))))] : []);
        const how = (n) => {
            const c = S.account(n).control;
            return c.kind === "one" ? (c.manager === ui.person ? "you manage it too" : `managed by ${c.manager}`) : controlWords(c).toLowerCase();
        };
        return frame(h("h1", {}, "Accounts"), h("p", { class: "lede" }, "Your own account, and the accounts you own or manage."), group("You", [ui.person], (n) => `@${n} · your own account`), group("Accounts you own", owned, (n) => `@${n} · ${how(n)}`), group("Accounts you manage", managed, (n) => `@${n} · owned by ${S.account(n).listing ? "the market" : S.account(n).owner}`), !owned.length && !managed.length && h("p", { class: "pays", id: "ax-accounts-none" }, "You own or manage no other account yet. Create one from your menu: “＋ Create a new account”."));
    };

    const accountPage = () => {
        const name = ui.route.account;
        if (S.PEOPLE.includes(name)) return personPage(name);
        const a = S.account(name);
        if (!a) return frame(h("p", { class: "dim" }, `There is no account named ${name}.`));
        const st = S.standing(ui.person, name);
        const sub = ui.route.sub;
        const tab = ui.route.tab || "authority";
        if (!sub && tab === "profile") return frame(acctHead(name, "profile"), profileTab(name));
        if (!sub && tab === "security") return frame(acctHead(name, "security"), h("div", { class: "pcard", id: "ax-security-none" }, h("div", { class: "pc-head" }, h("span", { class: "pc-ico", "aria-hidden": "true" }, "⚿"), h("div", { class: "pc-words" }, h("h3", {}, `${name} has no sign-in of its own`), h("p", { class: "sub2" }, `Nobody signs in as ${name}. It is controlled through Authority: its owner and whoever manages it act as it, each with their own sign-in.`))), h("div", { class: "pc-acts" }, h("button", { class: "go", type: "button", id: "ax-to-authority", onclick: () => go({ page: "account", account: name, tab: "authority" }) }, "See Authority"))));
        if (sub === "control") return controlPage(name, a, st);
        if (sub === "recovery") return recoveryPage(name, a, st);
        if (sub === "handover") return handoverPage(name, a, st);
        if (sub === "confirm") return confirmPage(name, a, st);
        if (sub === "market") return marketPage(name, a, st);
        if (sub === "reset") return resetPage(name, a, st);
        const listed = a.listing;
        const mayOwn = st.owner && !a.offeredTo;
        const standing = st.owner ? "You are its owner" : st.lister ? "You put it on the market" : st.manager ? "You manage it" : st.recovery ? "You are its recovery contact" : st.offered ? "It is offered to you" : listed ? "On the market" : "You have no part in it";
        const why = listed ? (st.lister ? "It is on the market. Take it off the market to change this." : "It is on the market.") : a.offeredTo && st.owner ? `It is offered to ${a.offeredTo}. Take the offer back to change this.` : "Only the owner can change this.";
        const c = a.control;
        const managerWho = c.kind === "one" ? whoChip(c.manager, c.manager === ui.person) : c.kind === "team" ? h("span", { class: "ax-who" }, h("span", { class: "faces" }, c.members.map((m) => (m.account ? face(m.account, "sm") : h("span", { class: "pic sm ax-key", "aria-hidden": "true" }, "⚿")))), h("span", {}, `Team of ${c.members.length}`)) : h("span", { class: "ax-who dim" }, "Nobody else");
        const managerSmall = c.kind === "one" ? "Runs it day to day: can act as it, deploy to it, use its apps." : c.kind === "team" ? `${andList(c.members.map((m) => m.account ?? m.label))}. ${meaning(c.members, c.threshold).words}` : "Nobody but the owner can act as it.";
        const fresh = S.last();
        const boughtNow = st.owner && fresh?.title === "Buy the account" && fresh.signer === ui.person;
        return frame(
            acctHead(name, "authority", `Account · ${standing}`),
            ui.said && banner("ok", "✓", ui.said),
            boughtNow &&
                banner(
                    "warn",
                    "!",
                    `${name} came as it was`,
                    `${c.kind === "one" ? `${c.manager} manages it` : controlWords(c)} and ${a.recovery} is its recovery contact, who could ask to become its owner. Both were chosen by the owner before you. Keep them or change them now.`,
                    change("ax-bought-manager", "Change the manager", () => go({ page: "account", account: name, sub: "control" })),
                    change("ax-bought-recovery", "Change the recovery contact", () => go({ page: "account", account: name, sub: "recovery" })),
                ),
            listed &&
                banner(
                    "warn",
                    "⌂",
                    `On the market for ${listed.price}`,
                    st.lister
                        ? `The market holds ${name} until it is sold or you take it off. ${c.kind === "one" ? `${c.manager} keeps managing it` : "Its managers keep working"} exactly as before. You cannot change how it is controlled, its recovery contact, or hand it over while it is listed.`
                        : `Listed by ${listed.listingOwner}. Whoever buys it gets it as it is, with its manager and its recovery contact; the buyer can change both.`,
                    st.lister && h("button", { class: "go", type: "button", id: "ax-unlist", onclick: () => sent(S.cancelListing(ui.person, name), () => go({ page: "account", account: name }, `${name} is off the market and yours again.`)) }, "Take it off the market"),
                    !st.lister && !st.manager && h("button", { class: "go", type: "button", id: "ax-buy", onclick: () => withPasskey(`Pay ${listed.price} and become the owner of ${name}`, () => sent(S.buy(ui.person, name), () => go({ page: "account", account: name }, `You bought ${name}. You are its owner.`))) }, `Buy for ${listed.price}`),
                ),
            a.offeredTo && st.owner && banner("warn", "…", `Waiting for ${a.offeredTo} to accept`, `You are still the owner until then, and you can take the offer back.`, h("button", { class: "go", type: "button", id: "ax-takeback", onclick: () => sent(S.takeBack(ui.person, name), () => go({ page: "account", account: name }, `The offer is taken back. ${name} stays yours.`)) }, "Take it back")),
            a.offeredTo && st.offered && banner("warn", "…", `${a.owner} wants to give you ${name}`, "It is not yours until you accept: you cannot act as it or change anything here yet. Accept it from Home."),
            a.pendingRecovery &&
                banner(
                    "warn",
                    "⏱",
                    `Owner reset: ${a.pendingRecovery.newOwner} becomes the owner in ${a.pendingRecovery.in}`,
                    st.owner ? `${a.pendingRecovery.by}, the recovery contact, asked for it. Nothing changes until then, and you can cancel it at any time before.` : `Asked for by ${a.pendingRecovery.by}. Nothing changes until then: ${a.owner} is still the owner, was told at once, and can cancel it.`,
                    st.owner && h("button", { class: "go", type: "button", id: "ax-reset-cancel", onclick: () => sent(S.cancelRecovery(ui.person, name), () => go({ page: "account", account: name }, `The reset is cancelled. You are still the owner of ${name}.`)) }, "Cancel the reset"),
                ),
            refusedLine(),
            h(
                "div",
                { class: "pcard", "data-card": "control" },
                h("div", { class: "pc-head" }, h("span", { class: "pc-ico", "aria-hidden": "true" }, "⚙"), h("div", { class: "pc-words" }, h("h3", {}, "How this account is controlled"), h("p", { class: "sub2", id: "ax-always" }, "The owner can always act as this account, and can always change these settings."))),
                line("owner", "Owner", "Decides everything below, and who owns it next.", listed ? h("span", { class: "ax-who", id: "ax-owner-who" }, h("span", {}, `The market · listed by ${listed.listingOwner}`)) : h("span", { id: "ax-owner-who" }, whoChip(a.owner, a.owner === ui.person)), mayOwn && change("ax-handover", "Hand over", () => go({ page: "account", account: name, sub: "handover" }))),
                line("manager", "Manager", managerSmall, managerWho, mayOwn && change("ax-change-manager", "Change", () => go({ page: "account", account: name, sub: "control" }))),
                line("recovery", "Recovery contact", `Can ask to become the owner if the owner loses access. It takes ${S.WAIT_DAYS} days and the owner can cancel it.`, whoChip(a.recovery, a.recovery === ui.person), mayOwn && change("ax-change-recovery", "Change", () => go({ page: "account", account: name, sub: "recovery" }))),
                !mayOwn && h("p", { class: "reason", id: "ax-why" }, st.manager && !st.owner && !listed ? `You manage ${name}: you can act as it and deploy to it. ${why}` : why),
            ),
            st.recovery && !st.owner && !a.pendingRecovery && !listed &&
                h("div", { class: "pcard", "data-card": "recovery-contact" }, h("div", { class: "pc-head" }, h("span", { class: "pc-ico warn", "aria-hidden": "true" }, "⏱"), h("div", { class: "pc-words" }, h("h3", {}, "You are its recovery contact"), h("p", { class: "sub2" }, `If ${a.owner} has lost access, you can ask for a new owner. It takes ${S.WAIT_DAYS} days; ${a.owner} is told at once and can cancel it.`))), h("div", { class: "pc-acts" }, h("button", { class: "go", type: "button", id: "ax-reset-start", onclick: () => go({ page: "account", account: name, sub: "reset" }) }, "Start an owner reset"))),
            a.deployed && h("div", { class: "pcard", "data-card": "site" }, h("div", { class: "pc-head" }, h("span", { class: "pc-ico ok", "aria-hidden": "true" }, "✓"), h("div", { class: "pc-words" }, h("h3", {}, "It is live"), h("p", { class: "sub2" }, `Its app and its website are at ${a.deployed.address}`)), h("button", { class: "go quiet", type: "button", id: "ax-open-site", onclick: () => go({ page: "site", account: name }) }, "Open"))),
        );
    };

    // ---- "How this account is controlled": one manager, a team, or only the owner ----
    const personHint = (name, self) => (!name ? ["", ""] : !S.PEOPLE.includes(name) ? [name.length >= 4 ? "Nobody here has that name." : "", "stop"] : name === self ? ["That is you.", "good"] : [`${name} is here.`, "good"]);
    /**
     * "A TEAM": people and keys; how many must approve. ADVANCED (closed until asked for): a weight for each member and
     * a threshold, with what that means said in words as it changes. Nothing typed is handed back to be fixed.
     */
    const teamEditor = (name, f, sync) => {
        const weighted = f.members.some((m) => m.weight !== 1);
        const total = f.members.reduce((sum, m) => sum + m.weight, 0);
        const means = meaning(f.members, f.threshold);
        const redraw = () => draw();
        const stepper = (id, value, less, more, label) => h("div", { class: "stepper" }, h("button", { class: "plain", type: "button", id: `${id}-less`, "aria-label": `${label}: one fewer`, disabled: !less, onclick: () => (less(), redraw()) }, "−"), h("span", { class: "v", id }, String(value)), h("button", { class: "plain", type: "button", id: `${id}-more`, "aria-label": `${label}: one more`, disabled: !more, onclick: () => (more(), redraw()) }, "+"));
        const remove = (m) => {
            f.members = f.members.filter((x) => x !== m);
            // (The simple view never leaves a number that cannot be met; the advanced one says so and stops Save.)
            if (!f.advanced && !f.members.some((x) => x.weight !== 1)) f.threshold = Math.max(1, Math.min(f.threshold, f.members.length));
        };
        const row = (m, i) =>
            h(
                "div",
                { class: "mem ax-mem", "data-member": m.account ?? `key-${i}` },
                m.account ? face(m.account) : h("span", { class: "pic ax-key", "aria-hidden": "true" }, "⚿"),
                m.account
                    ? h("span", { class: "ax-mem-name" }, h("b", {}, m.account), m.account === ui.person && h("span", { class: "you" }, "you"))
                    : h("span", { class: "ax-mem-name" }, h("input", { class: "ax-key-name", value: m.label, "aria-label": "A name for this key", autocomplete: "off", oninput: (e) => (m.label = e.target.value), onchange: () => redraw() }), h("details", { class: "ax-key-more" }, h("summary", {}, "Details"), h("span", {}, `A key, not a person. Fingerprint ${m.fingerprint}.`))),
                f.advanced && h("span", { class: "ax-weight" }, h("small", { class: "dim" }, "Weight"), stepper(`ax-weight-${i}`, m.weight, m.weight > 1 && (() => m.weight--), m.weight < 9 && (() => m.weight++), `Weight of ${memberName(m)}`)),
                h("button", { class: "x rm plain ax-tap", type: "button", "aria-label": `Remove ${memberName(m)}`, onclick: () => (remove(m), redraw()) }, "Remove"),
            );
        const personFound = h("span", { class: "ax-found", id: "ax-person-found", role: "status" });
        const addPerson = h("button", { class: "go quiet", type: "button", id: "ax-add", onclick: () => (f.members.push({ account: f.add, weight: 1 }), (f.add = ""), redraw(), $("ax-member")?.focus()) }, "Add");
        const personSync = (n) => {
            f.add = n;
            const has = f.members.some((m) => m.account === n);
            const found = S.PEOPLE.includes(n);
            personFound.textContent = !n ? "" : has ? "Already a member" : found ? "✓ Found" : n.length >= 4 ? "Nobody by that name" : "";
            personFound.dataset.tone = found && !has ? "good" : "stop";
            addPerson.disabled = !found || has;
        };
        const person = nameField("ax-member", f.add, "bob-2026", "Name of a person to add", personSync);
        personSync(f.add);
        const addKey = h("button", { class: "go quiet", type: "button", id: "ax-add-key", disabled: !S.cleanKey(f.key), onclick: () => {
            const fingerprint = S.fingerprintOf(f.key);
            if (!f.members.some((m) => m.fingerprint === fingerprint)) f.members.push({ key: S.cleanKey(f.key), label: `Key ${f.members.filter((m) => m.key).length + 1}`, fingerprint, weight: 1 });
            f.key = "";
            redraw();
        } }, "Add");
        const key = h("input", { class: "na-field", id: "ax-key", value: f.key, placeholder: "Paste a key", "aria-label": "A key to add, pasted in any form", autocomplete: "off", spellcheck: "false" });
        key.addEventListener("input", () => ((f.key = key.value), (addKey.disabled = !S.cleanKey(f.key))));
        return [
            h("h2", {}, "Members"),
            h("div", { class: "list", id: "ax-members" }, f.members.map(row)),
            h("label", { class: "field" }, h("span", {}, "Add a person"), h("span", { class: "ax-add" }, person, addPerson), personFound),
            h("label", { class: "field" }, h("span", {}, "Add a key"), h("span", { class: "ax-add" }, key, addKey), h("small", {}, "For a device or a person with no account here. Paste it as you have it; you can name it afterwards.")),
            !f.advanced && !weighted && h("div", { class: "ax-need", id: "ax-simple" }, h("div", {}, h("b", {}, "How many must approve"), h("small", { class: "dim", id: "ax-simple-words" }, `${Math.min(f.threshold, f.members.length)} of ${f.members.length}. ${means.words}`)), stepper("ax-approvals", Math.min(f.threshold, f.members.length), f.threshold > 1 && (() => f.threshold--), f.threshold < f.members.length && (() => f.threshold++), "How many must approve")),
            !f.advanced && weighted && h("div", { class: "ax-need", id: "ax-weights-in-use" }, h("div", {}, h("b", {}, "Weights are in use"), h("small", { class: "dim" }, `${means.words} Open Advanced to change them.`))),
            h("button", { class: "ax-adv plain", type: "button", id: "ax-advanced", "aria-expanded": String(f.advanced), onclick: () => ((f.advanced = !f.advanced), redraw()) }, h("span", { "aria-hidden": "true" }, f.advanced ? "▾ " : "▸ "), "Advanced: weights and a threshold"),
            f.advanced && h("div", { class: "ax-need", id: "ax-threshold-row" }, h("div", {}, h("b", {}, "Approvals needed"), h("small", { class: "dim" }, `A weight total of ${f.threshold}, out of ${total} in all.`)), stepper("ax-threshold", f.threshold, f.threshold > 1 && (() => f.threshold--), f.threshold < 99 && (() => f.threshold++), "Weight total needed")),
            f.advanced && h("p", { class: `ax-means${means.met ? "" : " bad"}`, id: "ax-means", role: "status" }, means.words),
        ];
    };
    const controlPage = (name, a) => {
        const f = ui.form;
        if (!f.kind) Object.assign(f, { kind: a.control.kind, manager: a.control.kind === "one" && a.control.manager !== ui.person ? a.control.manager : "", members: a.control.kind === "team" ? a.control.members : [{ account: ui.person, weight: 1 }], threshold: a.control.kind === "team" ? a.control.threshold : 1, advanced: false, add: "", key: "" });
        const preset = (kind, title, small) => h("button", { class: `preset${f.kind === kind ? " on" : ""}`, type: "button", role: "radio", "aria-checked": String(f.kind === kind), id: `ax-kind-${kind}`, onclick: () => ((f.kind = kind), (f.refused = ""), draw()) }, h("span", { class: "radio", "aria-hidden": "true" }), h("span", {}, h("b", {}, title), h("small", {}, small)));
        const save = h("button", { class: "go lg", type: "submit", id: "ax-save" }, "Save");
        const hint = h("p", { class: "na-hint", role: "status", id: "ax-hint" });
        const sync = () => {
            if (f.kind === "one") {
                const [words, tone] = personHint(f.manager, ui.person);
                hint.textContent = words || " ";
                hint.dataset.tone = tone;
                save.disabled = !S.PEOPLE.includes(f.manager);
            } else save.disabled = f.kind === "team" && (f.members.length < 2 || !meaning(f.members, f.threshold).met);
            save.classList.toggle("off", save.disabled);
        };
        const body =
            f.kind === "one"
                ? [h("label", { class: "field" }, h("span", {}, "Who manages it"), nameField("ax-manager", f.manager, "bob-2026", "Name of the manager", (n) => ((f.manager = n), sync())), hint), h("p", { class: "pays" }, `The manager can act as ${name}, deploy to it and use its apps. You stay the owner, and can change the manager whenever you like.`)]
                : f.kind === "team"
                  ? teamEditor(name, f, sync)
                  : [h("p", { class: "pays" }, `Nobody but the owner will be able to act as ${name}. Whoever owns it later gets the same and nobody else.`)];
        const form = h(
            "form",
            {
                class: "form",
                novalidate: true,
                onsubmit: (e) => {
                    e.preventDefault();
                    const control = f.kind === "one" ? { kind: "one", manager: f.manager } : f.kind === "team" ? { kind: "team", members: f.members, threshold: f.threshold } : { kind: "owner" };
                    sent(control.kind === "one" ? S.setManager(ui.person, name, control.manager) : S.setControl(ui.person, name, control), () => go({ page: "account", account: name }, control.kind === "one" ? `${control.manager} now manages ${name}. You are still the owner.` : control.kind === "team" ? `A team now manages ${name}. ${meaning(control.members, control.threshold).words} You are still the owner.` : `Only you can act as ${name} now.`));
                },
            },
            h("div", { class: "presets ax-three", role: "radiogroup", "aria-label": "Who manages it" }, preset("one", "One manager", "One person runs it."), preset("team", "A team", "Several people; some must approve."), preset("owner", "Only the owner", "Nobody else can act as it.")),
            body,
            refusedLine(),
            h("div", { class: "acts" }, save),
        );
        sync();
        return frame(back(name), h("h1", {}, "How this account is controlled"), h("p", { class: "lede" }, `Who runs ${name} day to day. Only you, its owner, can change this.`), form);
    };

    const recoveryPage = (name, a) => {
        const f = ui.form;
        if (f.contact === undefined) f.contact = "";
        const save = h("button", { class: "go lg", type: "submit", id: "ax-save" }, "Save");
        const hint = h("p", { class: "na-hint", role: "status", id: "ax-hint" });
        const sync = () => {
            const [words, tone] = personHint(f.contact, ui.person);
            hint.textContent = f.contact === a.recovery ? `${f.contact} is the recovery contact already.` : words || " ";
            hint.dataset.tone = tone;
            save.disabled = !S.PEOPLE.includes(f.contact) || f.contact === a.recovery;
            save.classList.toggle("off", save.disabled);
        };
        const form = h(
            "form",
            { class: "form", novalidate: true, onsubmit: (e) => (e.preventDefault(), sent(S.setRecovery(ui.person, name, f.contact), () => go({ page: "account", account: name }, `${f.contact} is now the recovery contact of ${name}.`))) },
            h("label", { class: "field" }, h("span", {}, "Recovery contact"), nameField("ax-contact", f.contact, "alice-2026", "Name of the recovery contact", (n) => ((f.contact = n), sync())), hint),
            h("div", { class: "facts" }, h("div", { class: "fact" }, h("span", { class: "k" }, "What they can do"), h("span", { class: "v" }, "Ask to become the owner, or to name a new owner, if you lose access.")), h("div", { class: "fact" }, h("span", { class: "k" }, "How long it takes"), h("span", { class: "v" }, `${S.WAIT_DAYS} days. Nothing changes before that.`)), h("div", { class: "fact" }, h("span", { class: "k" }, "What you can do"), h("span", { class: "v" }, "You are told at once, in Home, and you can cancel it at any time during those days.")), h("div", { class: "fact" }, h("span", { class: "k" }, "Now"), h("span", { class: "v" }, whoChip(a.recovery, a.recovery === ui.person)))),
            refusedLine(),
            h("div", { class: "acts" }, save),
        );
        sync();
        return frame(back(name), h("h1", {}, "Recovery contact"), h("p", { class: "lede" }, `Somebody you trust to get ${name} back to an owner if you lose access.`), form);
    };

    // ---- hand over: to whom and what goes with it; then the one screen that makes the person stop and read ----
    const travels = (name, a) => h("div", { class: "facts", id: "ax-travels" }, h("div", { class: "fact" }, h("span", { class: "k" }, "Manager"), h("span", { class: "v" }, a.control.kind === "one" ? whoChip(a.control.manager, a.control.manager === ui.person) : controlWords(a.control), h("small", {}, "Stays as it is, and keeps working. The new owner can change it."))), h("div", { class: "fact" }, h("span", { class: "k" }, "Recovery contact"), h("span", { class: "v" }, whoChip(a.recovery, a.recovery === ui.person), h("small", {}, "Stays as it is unless you remove it below."))), a.deployed && h("div", { class: "fact" }, h("span", { class: "k" }, "App and website"), h("span", { class: "v" }, a.deployed.address, h("small", {}, "Stay live.")))) ;
    const handoverPage = (name, a) => {
        const f = ui.form;
        if (f.to === undefined) Object.assign(f, { to: "", drop: true });
        const next = h("button", { class: "go lg", type: "submit", id: "ax-continue" }, "Continue");
        const hint = h("p", { class: "na-hint", role: "status", id: "ax-hint" });
        const sync = () => {
            const [words, tone] = personHint(f.to, "");
            hint.textContent = f.to === ui.person ? "You already own it." : words || " ";
            hint.dataset.tone = f.to === ui.person ? "stop" : tone;
            next.disabled = !S.PEOPLE.includes(f.to) || f.to === ui.person;
            next.classList.toggle("off", next.disabled);
        };
        const form = h(
            "form",
            { class: "form", novalidate: true, onsubmit: (e) => (e.preventDefault(), (ui.route = { page: "account", account: name, sub: "confirm" }), draw()) },
            h("label", { class: "field" }, h("span", {}, "Who gets it"), nameField("ax-to", f.to, "carol-2026", "Name of the new owner", (n) => ((f.to = n), sync())), hint),
            h("h2", {}, "What goes with it"),
            travels(name, a),
            a.recovery === ui.person && h("label", { class: "ax-check", id: "ax-drop-row" }, h("input", { type: "checkbox", id: "ax-drop", checked: f.drop, onchange: (e) => (f.drop = e.target.checked) }), h("span", {}, h("b", {}, `Remove ${ui.person} as recovery contact`), h("small", {}, "A recovery contact can ask to become the owner. If you stay one, you could take the account back. The new owner becomes their own recovery contact until they choose somebody."))),
            h("div", { class: "acts ax-split" }, h("button", { class: "go quiet ax-grey", type: "button", id: "ax-market", onclick: () => go({ page: "account", account: name, sub: "market" }) }, "Offer it on the market instead"), next),
        );
        sync();
        return frame(back(name), h("h1", {}, "Hand over ownership"), h("p", { class: "lede" }, `Give ${name} to somebody else. They have to accept before it is theirs.`), form);
    };
    const confirmPage = (name, a) => {
        const f = ui.form;
        const drop = f.drop && a.recovery === ui.person;
        const li = (text) => h("li", {}, text);
        return frame(
            h("button", { class: "back plain", type: "button", id: "ax-back", onclick: () => ((ui.route = { page: "account", account: name, sub: "handover" }), draw()) }, "‹ Back"),
            h("h1", {}, `Give ${name} to ${f.to}?`),
            h("p", { class: "lede" }, `Read this before you go on. Once ${f.to} accepts, only ${f.to} can undo it.`),
            h("div", { class: "ax-two" }, h("div", { class: "pcard", id: "ax-they" }, h("h3", {}, `${f.to} will be able to`), h("ul", { class: "ax-ul" }, li(`act as ${name}, always`), li("choose and change who manages it"), li("choose and change its recovery contact"), li("hand it to somebody else, or sell it"))), h("div", { class: "pcard", id: "ax-you" }, h("h3", {}, "You will no longer be able to"), h("ul", { class: "ax-ul no" }, li(`act as ${name}, unless ${f.to} makes you its manager`), li("change who manages it"), li(drop ? "get it back by a reset: you stop being its recovery contact" : "change its recovery contact (you stay its recovery contact, and could ask to take it back)"), li(`take it back, once ${f.to} has accepted`)))),
            h("p", { class: "pays" }, `${a.control.kind === "one" ? `${a.control.manager} keeps managing it` : `${controlWords(a.control)} stays`}. Until ${f.to} accepts, it is still yours and you can take the offer back.`),
            refusedLine(),
            h("div", { class: "acts" }, h("button", { class: "go lg", type: "button", id: "ax-confirm", onclick: () => withPasskey(`Give ${name} to ${f.to}`, () => sent(S.offerOwnership(ui.person, name, f.to, { dropRecovery: f.drop }), () => go({ page: "account", account: name }, `Offered to ${f.to}.`))) }, "Hand over with passkey")),
        );
    };
    const marketPage = (name, a) => {
        const f = ui.form;
        if (f.price === undefined) f.price = "50";
        const manager = a.control.kind === "one" ? `${a.control.manager} keeps managing it` : a.control.kind === "team" ? "The team keeps managing it" : "Nobody manages it";
        const price = h("input", { class: "na-field", id: "ax-price", value: f.price, inputmode: "numeric", "aria-label": "Price in PSI" });
        price.addEventListener("input", () => {
            price.value = f.price = price.value.replace(/[^0-9]/g, "").replace(/^0+/, "").slice(0, 7);
            $("ax-list").disabled = !f.price;
        });
        return frame(
            h("button", { class: "back plain", type: "button", id: "ax-back", onclick: () => go({ page: "account", account: name, sub: "handover" }) }, "‹ Back"),
            h("h1", {}, `Offer ${name} on the market`),
            h("p", { class: "lede" }, "Instead of naming who gets it, let anybody buy it. The market holds the account for you until then."),
            h("div", { class: "facts", id: "ax-listed-means" }, h("div", { class: "fact" }, h("span", { class: "k" }, "While it is listed"), h("span", { class: "v" }, `The market holds ${name}. ${manager}, exactly as before.`, h("small", {}, "You cannot change how it is controlled, change its recovery contact, or hand it over."))), h("div", { class: "fact" }, h("span", { class: "k" }, "Changing your mind"), h("span", { class: "v" }, "You can take it off the market at any time. It is yours again at once, and you can list it again later.")), h("div", { class: "fact" }, h("span", { class: "k" }, "When it sells"), h("span", { class: "v" }, `The buyer gets ${name} as it is, with its manager and its recovery contact (${a.recovery}), and is shown both first.`))),
            h("label", { class: "field" }, h("span", {}, "Price, in PSI"), price),
            refusedLine(),
            h("div", { class: "acts" }, h("button", { class: "go lg", type: "button", id: "ax-list", onclick: () => withPasskey(`Put ${name} on the market for ${f.price} PSI`, () => sent(S.listOnMarket(ui.person, name, Number(f.price)), () => go({ page: "account", account: name }, `${name} is on the market.`))) }, "Put it on the market")),
        );
    };
    const resetPage = (name, a) =>
        frame(
            back(name),
            h("h1", {}, `Start an owner reset of ${name}`),
            h("p", { class: "lede" }, `For when ${a.owner} has lost access. You are its recovery contact.`),
            h("div", { class: "facts" }, h("div", { class: "fact" }, h("span", { class: "k" }, "New owner"), h("span", { class: "v" }, whoChip(ui.person, true), h("small", {}, "After the wait, you become the owner."))), h("div", { class: "fact" }, h("span", { class: "k" }, "The wait"), h("span", { class: "v" }, `${S.WAIT_DAYS} days. Until then nothing changes: ${a.owner} stays the owner and its managers keep working.`)), h("div", { class: "fact" }, h("span", { class: "k" }, `${a.owner} is told`), h("span", { class: "v" }, `At once, in Home. If ${a.owner} still has access, they can cancel it with one press.`))),
            refusedLine(),
            h("div", { class: "acts" }, h("button", { class: "go lg", type: "button", id: "ax-reset-go", onclick: () => withPasskey(`Start an owner reset of ${name}`, () => sent(S.startRecovery(ui.person, name, ui.person), () => go({ page: "account", account: name }, `The ${S.WAIT_DAYS}-day wait has begun. ${a.owner} has been told.`))) }, `Start the ${S.WAIT_DAYS}-day wait`)),
        );

    // =====================================================================================================
    // FILES, as the account in use: upload a folder, deploy it. (Drawn by hand to look like the Files app.)
    // =====================================================================================================
    const F = S.SHOP_SITE;
    const waitingWords = (p) => (p.plain ? `Waiting for ${p.need - p.have} more approval${p.need - p.have === 1 ? "" : "s"}` : `Waiting for more approvals: a weight of ${p.have} of the ${p.need} needed so far`);
    const filesPage = () => {
        const name = ui.route.account;
        const a = S.account(name);
        const own = !a;
        const has = !!a && a.folders.includes(F.name);
        const open = has && ui.route.folder === F.name;
        const live = !!a?.deployed;
        const waits = a ? S.proposals(name)[0] : undefined;
        const may = own || S.standing(ui.person, name).manager || S.standing(ui.person, name).owner;
        const side = h("aside", { class: "fl-side" }, h("h4", {}, "Where your files are"), h("button", { class: "fl-place on", type: "button" }, h("span", { "aria-hidden": "true" }, "⛓"), h("span", {}, h("b", {}, `${name}/`), h("small", {}, `on ${NET}`))), h("button", { class: "fl-place", type: "button", "data-inert": "", title: "Not part of this mock" }, h("span", { "aria-hidden": "true" }, "💻"), h("span", {}, h("b", {}, "local/"), h("small", {}, "kept in this browser"))));
        const upload = h("button", { class: `fl-btn${has ? "" : " pri"}`, type: "button", id: "fl-upload", disabled: !may || has, onclick: () => sent(S.upload(ui.person, name, F), () => go({ page: "files", account: name, folder: F.name }, `Uploaded ${F.files.length} files to ${F.name}.`)) }, "Upload folder");
        const deploy = has && h("button", { class: `fl-btn${live ? "" : " pri"}`, type: "button", id: "fl-deploy", disabled: !!waits, onclick: () => startAsk({ kind: "deploy", via: "Files", account: name, folder: F.name }) }, live ? "Deploy again" : "Deploy");
        const rows = !has
            ? [h("div", { class: "fl-empty", id: "fl-empty" }, h("b", {}, "Nothing here yet"), h("span", {}, may ? "Upload a folder to start. A folder with an app and a website in it can be deployed." : `You do not manage ${name}.`))]
            : open
              ? F.files.map((f) => h("div", { class: "fl-row" }, h("span", { class: "fl-ico", "aria-hidden": "true" }, f.kind === "app" ? "⚙" : "▫"), h("span", { class: "fl-nm" }, f.path), h("span", { class: "fl-sz" }, f.size), h("span", { class: "fl-kind" }, f.kind)))
              : [h("button", { class: "fl-row fl-folder", type: "button", id: "fl-open-folder", onclick: () => go({ page: "files", account: name, folder: F.name }) }, h("span", { class: "fl-ico", "aria-hidden": "true" }, "▸"), h("span", { class: "fl-nm" }, F.name), h("span", { class: "fl-sz" }, "folder"), h("span", { class: "fl-kind" }, live ? "live" : "an app and a website"))];
        return h(
            "div",
            { class: "fl-app", id: "files" },
            side,
            h(
                "div",
                { class: "fl-main" },
                h("div", { class: "fl-head" }, h("h1", {}, h("span", { "aria-hidden": "true" }, "⛓ "), open ? [h("button", { class: "fl-crumb", type: "button", id: "fl-up", onclick: () => go({ page: "files", account: name }) }, `${name}/`), ` ${F.name}/`] : `${name}/`), h("p", { class: "fl-use" }, has ? h("b", {}, "258 KB") : h("b", {}, "0 KB"), " of 1.0 GB kept"), h("div", { class: "fl-meter" }, h("i", { style: `width:${has ? 3 : 0}%` }))),
                live && h("div", { class: "fl-note ok", id: "fl-deployed", role: "status" }, h("div", {}, h("b", {}, "Deployed"), h("small", {}, `Live at ${a.deployed.address} — the app from ${F.code}, the website from ${F.site}/.`)), h("button", { class: "fl-btn pri", type: "button", id: "fl-open-live", onclick: () => go({ page: "site", account: name }) }, "Open")),
                waits && h("div", { class: "fl-note warn", id: "fl-waiting", role: "status" }, h("div", {}, h("b", {}, waitingWords(waits)), h("small", {}, `${waits.by} asked to deploy ${waits.folder}. ${andList(waits.rest).replace(/ and /, " or ")} can approve. Nothing changes until then.`))),
                open && !live && h("div", { class: "fl-note", id: "fl-can-deploy" }, h("div", {}, h("b", {}, "This folder can be deployed"), h("small", {}, `It holds an app (${F.code}) and a website (${F.site}/). Deploying makes both live at ${name}.${S.NETWORK}.`))),
                ui.said && !live && h("p", { class: "fl-said", role: "status" }, ui.said),
                ui.form.refused && h("div", { class: "fl-note bad", role: "alert" }, h("div", {}, h("b", {}, "Not done"), h("small", {}, ui.form.refused))),
                h("div", { class: "fl-tools" }, deploy, upload, h("button", { class: "fl-btn", type: "button", "data-inert": "", disabled: true }, "New folder")),
                h("div", { class: "fl-list" }, rows),
            ),
        );
    };
    const sitePage = () => h("div", { class: "ax-site", id: "site" }, h("div", { class: "ax-site-bar" }, h("span", { "aria-hidden": "true" }, "🔒"), h("span", { id: "site-address" }, `${ui.route.account}.${S.NETWORK}`)), h("div", { class: "ax-site-body" }, h("h1", {}, "Shop 2026"), h("p", {}, "Open for orders. This is the website from the folder that was deployed."), h("div", { class: "ax-site-grid" }, ["Mug", "Poster", "Tote bag"].map((x) => h("div", { class: "ax-site-item" }, h("div", { class: "ax-site-pic" }), h("b", {}, x), h("small", {}, "12 PSI"))))));

    // =====================================================================================================
    // THE APP STORE, and "List your app": choose the account and a folder of its files, see the listing as shoppers
    // will and every requirement checked, then ONE send that the store issues. (Drawn by hand to look like the store.)
    // =====================================================================================================
    const CATEGORIES = ["Shopping", "Social", "Money", "Tools", "Games"];
    const SHELF = [
        { account: "chat", name: "Chat", line: "Talk with people here, one to one or in groups.", category: "Social" },
        { account: "wallet", name: "Wallet", line: "What you hold, and sending it.", category: "Money" },
        { account: "forum", name: "Forum", line: "Long talks that keep.", category: "Social" },
        { account: "files", name: "Files", line: "Your files and folders, and your website.", category: "Tools" },
    ];
    const storeIcon = (seed, name, cls = "") => {
        let hue = 0;
        for (const c of seed) hue = (hue * 31 + c.charCodeAt(0)) % 360;
        const icon = h("span", { class: "store-icon as-icon", "aria-hidden": "true" }, name.charAt(0).toUpperCase());
        icon.style.setProperty("--h", String(hue));
        return h("span", { class: `store-icon-wrap leading-none ${cls}` }, icon);
    };
    const storeCard = (app, onclick) => h(onclick ? "button" : "div", { class: "as-card", type: onclick ? "button" : null, "data-app": app.account, onclick }, storeIcon(app.account, app.name), h("span", { class: "as-card-words" }, h("b", {}, app.name), h("span", { class: "as-line" }, app.line), h("small", {}, `${app.category || "No category yet"} · Updated today`)));
    const storeListing = (app, acts) =>
        h(
            "article",
            { class: "as-listing" },
            h("header", { class: "as-listing-top" }, storeIcon(app.account, app.name, "as-big"), h("div", { class: "as-grow" }, h("h1", {}, app.name), h("p", { class: "as-line" }, app.line), h("p", { class: "as-meta" }, `${app.category || "No category yet"} · by @${app.account}`), h("div", { class: "as-acts" }, acts))),
            h("div", { class: "as-shots", "aria-label": "Screenshots" }, Array.from({ length: app.shots }, (_, i) => h("figure", { class: "as-shot" }, h("div", { class: "as-shot-bar" }), h("div", { class: "as-shot-body" }, ["Mug", "Poster", "Tote bag"].slice(0, 3 - i).map((x) => h("span", {}, x)))))),
            h("section", {}, h("h2", {}, "About"), app.description.split("\n\n").map((para) => h("p", {}, para))),
            h("section", { class: "as-terms" }, h("span", { class: "as-link" }, "Terms of service")),
        );
    const storeFrame = (...kids) => h("div", { class: "as-app", id: "store" }, h("div", { class: "as-wrap" }, kids));
    const storeBack = (label, to) => h("button", { class: "as-back", type: "button", id: "as-back", onclick: () => go(to) }, `‹ ${label}`);
    const storePage = () => {
        const sub = ui.route.sub;
        if (sub === "choose") return storeChoose();
        if (sub === "preview") return storePreview();
        if (sub === "app") return storeApp();
        const listed = Object.values(S.state()["app-store"]);
        return storeFrame(
            h("h1", { class: "as-title" }, "App Store"),
            h("div", { class: "as-search" }, h("span", { "aria-hidden": "true" }, "⌕"), h("span", {}, "Search apps")),
            h("div", { class: "as-banner store-banner-plain" }, h("div", { class: "as-banner-words" }, storeIcon("chat", "Chat"), h("div", {}, h("b", {}, "Chat"), h("span", {}, "Talk with people here, one to one or in groups.")))),
            h("div", { class: "as-chips" }, ["All", ...CATEGORIES].map((c, i) => h("span", { class: `as-chip${i ? "" : " on"}` }, c))),
            h("h2", {}, "All apps"),
            h("div", { class: "as-grid", id: "as-cards" }, listed.map((l) => storeCard({ account: l.account, name: l.name, line: l.line, category: l.category }, () => go({ page: "store", sub: "app", account: l.account }))), SHELF.map((app) => storeCard(app))),
            // (A developer's way in, at the foot: not in a shopper's way.)
            h("footer", { class: "as-dev" }, h("span", {}, "Made an app?"), h("button", { class: "as-link", type: "button", id: "as-list-your-app", onclick: () => go({ page: "store", sub: "choose" }) }, "List your app")),
        );
    };
    const storeChoose = () => {
        const f = ui.form;
        const mine = S.managed(ui.person);
        if (f.account === undefined) Object.assign(f, { account: mine.length === 1 ? mine[0] : "", folder: "" });
        const folders = f.account ? S.account(f.account).folders : [];
        const pick = (on, id, onclick, ico, title, small, chip, off) => h("button", { class: `as-pick${on ? " on" : ""}`, type: "button", role: "radio", "aria-checked": String(on), id, disabled: off, onclick }, h("span", { class: "as-radio", "aria-hidden": "true" }), ico, h("span", { class: "as-grow" }, h("b", {}, title), h("small", {}, small)), chip && h("span", { class: `as-mark${off ? "" : " ok"}` }, chip));
        return storeFrame(
            storeBack("App Store", { page: "store" }),
            h("h1", { class: "as-title" }, "List your app"),
            h("p", { class: "as-lede" }, "Choose the account the app will run as, and the folder of its files that holds the app."),
            !mine.length && h("p", { class: "as-empty", id: "as-no-accounts" }, "You manage no account an app could run as. Create one from your menu: “＋ Create a new account”."),
            mine.length ? [h("h2", {}, "Which account"), h("div", { class: "as-picks", role: "radiogroup", "aria-label": "Which account" }, mine.map((name) => pick(f.account === name, `as-account-${name}`, () => ((f.account = name), (f.folder = ""), draw()), face(name), name, S.standing(ui.person, name).owner ? "You own it" : "You manage it")))] : null,
            f.account
                ? [
                      h("h2", {}, `Which folder of ${f.account}’s files`),
                      folders.length
                          ? h("div", { class: "as-picks", role: "radiogroup", "aria-label": "Which folder" }, folders.map((folder) => pick(f.folder === folder, `as-folder-${folder}`, () => ((f.folder = folder), draw()), h("span", { class: "as-folder", "aria-hidden": "true" }, "▸"), `${folder}/`, S.listingOf(f.account, folder) ? "A program, pages and a listing" : "Files only", S.listingOf(f.account, folder) ? "Looks like an app" : "No app in it", !S.listingOf(f.account, folder))), pick(false, "as-folder-drafts", null, h("span", { class: "as-folder", "aria-hidden": "true" }, "▸"), "drafts/", "Files only", "No app in it", true))
                          : h("p", { class: "as-empty", id: "as-no-folders" }, `${f.account} has no folders yet. Upload the app’s folder in Files first.`),
                  ]
                : null,
            h("div", { class: "as-foot" }, h("button", { class: "as-btn pri", type: "button", id: "as-preview", disabled: !f.folder, onclick: () => go({ page: "store", sub: "preview", account: f.account, folder: f.folder }) }, "Preview the listing")),
        );
    };
    const storePreview = () => {
        const { account, folder } = ui.route;
        const f = ui.form;
        const was = S.account(account).inStore;
        if (f.category === undefined) f.category = was?.category ?? "";
        const listing = S.listingOf(account, folder);
        const app = { account, ...listing, category: f.category };
        const reqs = S.requirements(listing, f.category);
        const ready = reqs.every((r) => r.ok);
        const same = !!was && was.category === f.category;
        return storeFrame(
            storeBack("Choose again", { page: "store", sub: "choose" }),
            h("h1", { class: "as-title" }, was ? "Update your listing" : "Preview your listing"),
            h("p", { class: "as-lede" }, `From ${account}/${folder}/. This is what shoppers will see; nothing is listed until you say so.`),
            h(
                "div",
                { class: "as-two" },
                h("div", { class: "as-preview" }, h("h2", {}, "In the list"), storeCard(app), h("h2", {}, "Its page"), h("div", { class: "as-page-frame" }, storeListing(app, h("span", { class: "as-btn pri as-fake" }, "Get"))), h("h2", { id: "as-cat-head" }, "Category"), h("div", { class: "as-chips", role: "radiogroup", "aria-labelledby": "as-cat-head" }, CATEGORIES.map((c) => h("button", { class: `as-chip${f.category === c ? " on" : ""}`, type: "button", role: "radio", "aria-checked": String(f.category === c), id: `as-cat-${c}`, onclick: () => ((f.category = c), (f.refused = ""), draw()) }, c)))),
                h(
                    "aside",
                    { class: "as-check", id: "as-check" },
                    h("h2", {}, ready ? "Ready to list" : "Before it can be listed"),
                    h("ul", { class: "as-reqs" }, reqs.map((r) => h("li", { "data-req": r.id, "data-ok": String(r.ok) }, h("span", { class: "as-tick", "aria-hidden": "true" }, r.ok ? "✓" : "✕"), h("span", {}, h("b", {}, r.says), !r.ok && h("small", {}, r.fix))))),
                    ui.form.refused && h("p", { class: "as-refused", role: "alert" }, ui.form.refused),
                    same && h("p", { class: "as-lede", id: "as-same" }, "Nothing has changed since it was listed."),
                    h("button", { class: "as-btn pri", type: "button", id: "as-list-it", disabled: !ready || same, onclick: () => startAsk({ kind: "list", via: "App Store", account, folder, category: f.category }) }, was ? "Update listing" : "List it"),
                ),
            ),
        );
    };
    const storeApp = () => {
        const account = ui.route.account;
        const l = S.account(account)?.inStore;
        if (!l) return storeFrame(storeBack("App Store", { page: "store" }), h("p", { class: "as-empty" }, `${account} is not in the App Store.`));
        const may = S.mayManage(ui.person, account);
        const folder = S.account(account).deployed.folder;
        return storeFrame(
            storeBack("App Store", { page: "store" }),
            ui.said && h("p", { class: "as-said", id: "as-listed", role: "status" }, ui.said),
            storeListing({ account, ...S.listingOf(account, folder), category: l.category }, [h("button", { class: "as-btn pri", type: "button", id: "as-open", onclick: () => go({ page: "site", account }) }, "Open"), may && h("button", { class: "as-btn", type: "button", id: "as-update", onclick: () => go({ page: "store", sub: "preview", account, folder }) }, "Update listing")]),
        );
    };
    // =====================================================================================================
    // SETTING A PROGRAM. HOME APPROVES NOTHING HERE: it is a router to the apps that know what is up.
    //  1. The app that was pressed (Files, App Store) puts the send together. Where it sets a program, the service
    //     that owns programs asks its own question, on its own page, in a window of Home's whose title bar says who
    //     asks. Its client side has looked at the program already: each check is said in words.
    //  2. Each client side declared, with the action it added, how fresh the passkey must be. JUST BEFORE SIGNING
    //     Home takes the strictest, and only if the passkey was used longer ago than that shows its one small step,
    //     "Confirm it's you": once for the whole send, never per action.
    //  3. Files and the App Store ask no question of their own (README: a decision to confirm).
    // =====================================================================================================
    const PROGRAMS = "Programs";
    const AGES = [[20, "just now", "20 s ago"], [120, "2 min ago", "2 min ago"], [600, "10 min ago", "10 min ago"], [86400, "yesterday", "a day ago"]];
    const startAsk = (ask) => {
        ui.form.refused = "";
        ask.sets = S.setsProgram(ask.kind, ask.account);
        // (No program is set: the program service has nothing to ask. Allowed before, and the checks pass: not asked again.)
        if (!ask.sets) return sign(ask, {});
        if (S.allowedAlways(ask.via, ask.account) && S.checkProgram(ask.account, ask.folder).checks.every((c) => c.ok)) return sign(ask, { remembered: true });
        ui.ask = ask;
        draw();
    };
    /** JUST BEFORE SIGNING: Home enforces the strictest freshness that the actions' own client sides declared. */
    const sign = (ask, how) => {
        ui.ask = null;
        const min = S.strictest(S.freshnessOf(ask.kind, ask.account));
        const age = ui.passkeyAge;
        const asked = min === 0 || (min > 0 && age > min);
        const passkey = { min, age, ageWords: AGES.find((a) => a[0] === age)[2], asked };
        if (!asked) return sendAsk(ask, { ...how, passkey });
        ui.confirm = { ask, then: () => ((ui.confirm = null), (ui.passkeyAge = 20), sendAsk(ask, { ...how, passkey })) };
        draw();
    };
    const sendAsk = (ask, opts) => {
        if (ask.kind === "list") return sent(S.listApp(ui.person, ask.account, ask.folder, ask.category, opts), () => go({ page: "store", sub: "app", account: ask.account }, `${ask.sets ? "Listed" : "Updated"}. ${ask.account} is in the App Store as “${S.account(ask.account).inStore.name}” under ${ask.category}.`));
        sent(S.deploy(ui.person, ask.account, ask.folder, F.code, F.site, opts), () => go({ page: "files", account: ask.account, folder: ask.folder }));
    };
    /** HOME'S ONLY PART: the passkey, when it was last used too long ago. Who asks and why, in the app's own words; nothing else. */
    const confirmSheet = () => {
        const { ask, then } = ui.confirm;
        const why = ask.kind === "list" ? `to ${ask.sets ? "list" : "update"} ${ask.account} in the App Store` : `to deploy ${ask.folder} to ${ask.account}`;
        return h("div", { id: "ax-passkey", class: "home-confirm", role: "dialog", "aria-modal": "true", "aria-labelledby": "home-confirm-title" }, h("div", { class: "card", id: "home-confirm" }, h("div", { class: "ax-pk-ico", "aria-hidden": "true" }, "☝"), h("b", { id: "home-confirm-title" }, "Confirm it’s you"), h("p", { id: "home-confirm-why" }, `${ask.via} asks, ${why}.`), h("small", { class: "dim" }, "It has been a while since you used your passkey."), h("div", { class: "row" }, h("button", { class: "press", type: "button", id: "home-confirm-go", onclick: then }, "Use passkey"), h("button", { class: "press quiet", type: "button", id: "home-confirm-no", onclick: () => ((ui.confirm = null), (ui.form.refused = "Not confirmed, so nothing was sent."), draw()) }, "Cancel"))));
    };
    /** THE PROGRAM SERVICE'S OWN QUESTION, in a window of Home's: the title bar is Home's (who asks), the body is that service's page. */
    const programAsk = () => {
        const ask = ui.ask;
        const { account, folder, via } = ask;
        const p = S.checkProgram(account, folder);
        const ok = p.checks.every((c) => c.ok);
        const c = S.account(account).control;
        const mine = c.kind === "team" && !S.standing(ui.person, account).owner ? c.members.find((m) => m.account === ui.person)?.weight ?? 0 : Infinity;
        const waits = c.kind === "team" && mine < c.threshold;
        const deny = () => ((ui.ask = null), (ui.form.refused = "Not allowed, so nothing was sent."), draw());
        const always = h("input", { type: "checkbox", id: "program-always", onchange: (e) => (ask.always = e.target.checked) });
        always.checked = !!ask.always;
        const allow = () => {
            if (ask.always) S.allowAlways(via, account);
            sign(ask, { remembered: false, always: !!ask.always });
        };
        return h(
            "section",
            { id: "ask", role: "dialog", "aria-modal": "true", "aria-labelledby": "ask-app", "data-own": "" },
            h("header", { tabindex: "-1" }, h("span", { id: "ask-mark" }, mark("programs")), h("div", { class: "grow" }, h("b", { id: "ask-app" }, `${PROGRAMS} asks`), h("small", { id: "ask-why" }, `${ui.person} as ${account} · through ${via}`)), h("button", { class: "ask-x", id: "ask-x", type: "button", "aria-label": "Close", onclick: deny }, "×")),
            h(
                "div",
                { id: "ask-role" },
                h(
                    "div",
                    { class: "ax-program", id: "program-ask" },
                    h("h3", {}, `Allow ${via} to replace the program ${account} runs?`),
                    h("p", { class: "dim", id: "program-changes" }, p.changes),
                    h("ul", { class: "as-reqs ax-checks", id: "program-checks" }, p.checks.map((x) => h("li", { "data-check": x.id, "data-ok": String(x.ok) }, h("span", { class: "as-tick", "aria-hidden": "true" }, x.ok ? "✓" : "✕"), h("span", {}, h("b", {}, x.says), !x.ok && h("small", {}, x.fix), x.id === "match" && h("details", { class: "ax-more" }, h("summary", {}, "Details"), h("code", {}, `${p.file} · fingerprint ${p.fingerprint}`)))))),
                    !ok && h("p", { class: "ax-blocked", id: "program-blocked", role: "alert" }, "This program cannot be set, so nothing will be sent."),
                    waits && ok && h("p", { class: "dim", id: "program-waits" }, `${account} is managed by a team: it waits for the team, and yours is the first approval. ${meaning(c.members, c.threshold).words}`),
                    ok && h("label", { class: "ax-always" }, always, h("span", {}, h("b", {}, `Always allow ${via} to do this for ${account}`), h("small", {}, "You will not be asked again on this device. The checks above are still made every time."))),
                    h("div", { class: "row ax-program-foot" }, h("button", { class: "press", type: "button", id: "program-allow", disabled: !ok, onclick: allow }, "Allow"), h("button", { class: "press quiet", type: "button", id: "program-deny", onclick: deny }, "Don’t allow")),
                ),
            ),
        );
    };
    const passkeySheet = () => h("div", { id: "ax-passkey", role: "dialog", "aria-modal": "true", "aria-label": "Passkey" }, h("div", { class: "card" }, h("div", { class: "ax-pk-ico", "aria-hidden": "true" }, "☝"), h("b", {}, "Use your passkey"), h("p", {}, ui.passkey.why), h("small", { class: "dim" }, "Stand-in for your device’s own passkey prompt."), h("div", { class: "row" }, h("button", { class: "press", type: "button", id: "pk-go", onclick: () => { const then = ui.passkey.then; ui.passkey = null; then(); } }, "Continue"), h("button", { class: "press quiet", type: "button", id: "pk-no", onclick: () => ((ui.passkey = null), draw()) }, "Cancel"))));

    // =====================================================================================================
    // THE MOCK'S OWN STRIP: the steps, who you are, the scheme, and Details (what was sent, what changed).
    // =====================================================================================================
    const COLS = { accounts: ["account", "ownerToken", "authService", "recovery", "pendingRecovery"], nft: ["id", "holder", "pendingTo"], "auth-delg": ["account", "manager"], "auth-multi": ["account", "members", "threshold"], proposals: ["id", "account", "by", "does", "approved"], files: ["path", "root"], setcode: ["account", "codeHash"], market: ["nft", "listingOwner", "price"], profiles: ["account", "displayName", "line"], "app-store": ["account", "name", "line", "category", "path"] };
    const KEY_COLS = ["account", "verifier", "type", "keyFingerprint"];
    const cell = (v) => (v === null || v === undefined ? "—" : Array.isArray(v) ? `[${v.map((x) => (x && typeof x === "object" ? `{ ${x.account ?? `key ${x.fingerprint}`}, ${x.weight} }` : x)).join(", ")}]` : typeof v === "object" ? `{ newOwner: ${v.newOwner}, in: ${v.in} }` : String(v));
    const changeTable = (c, with_) => {
        const cols = with_ ?? COLS[c.table];
        const row = (label, r, other) => h("tr", {}, h("th", {}, label), r ? cols.map((k) => h("td", { class: other && cell(r[k]) !== cell(other[k]) ? "mk-ch" : !other ? "mk-ch" : "" }, cell(r[k]))) : h("td", { colspan: String(cols.length), class: "mk-none" }, "(no row)"));
        return h("div", { class: "mk-table" }, h("div", { class: "mk-tname" }, h("code", {}, c.table), ` row `, h("code", {}, c.key)), h("table", {}, h("thead", {}, h("tr", {}, h("th", {}), cols.map((k) => h("th", {}, k)))), h("tbody", {}, row("before", c.before, c.after && c.before ? c.after : null), row("after", c.after, c.before))));
    };
    const stateNow = () => {
        const st = S.state();
        const tables = Object.keys(COLS).filter((t) => Object.keys(st[t]).length);
        if (!tables.length) return [h("p", { class: "mk-dim" }, "Nothing yet: no account has been created.")];
        return tables.map((t) => h("div", { class: "mk-table" }, h("div", { class: "mk-tname" }, h("code", {}, t)), h("table", {}, h("thead", {}, h("tr", {}, COLS[t].map((k) => h("th", {}, k)))), h("tbody", {}, Object.values(st[t]).map((r) => h("tr", {}, COLS[t].map((k) => h("td", {}, cell(r[k])))))))));
    };
    /** "Freshness asked": one row per action (who declared it, T), and what Home enforced just before signing. */
    const tWords = (t) => (t < 0 ? "-1 (no requirement: any session age)" : t === 0 ? "0 (confirm with the passkey now)" : `${t} s`);
    const freshTable = (f) => [
        h("h3", { id: "mk-fresh-head" }, "Freshness asked (each action carries `freshness: T` when its plugin adds it)"),
        h("div", { class: "mk-table" }, h("table", { id: "mk-fresh" }, h("thead", {}, h("tr", {}, h("th", {}, "action"), h("th", {}, "declared by"), h("th", {}, "T"))), h("tbody", {}, f.rows.map((r) => h("tr", {}, h("td", {}, r.action), h("td", {}, r.by), h("td", {}, tWords(r.T))))))),
        h("p", { id: "mk-enforced" }, `Enforced by Home just before signing: min = ${f.min < 0 ? "none" : `${f.min} s`} · passkey last used ${f.ageWords} → ${f.asked ? "asked (once, for the whole transaction)" : "not asked"}`),
    ];
    const drawDetails = () => {
        const step = steps[ui.step];
        // (A change of key is the other mock's hooks': shown here while it is the last thing sent.)
        const tx = ui.keyTx ?? S.last();
        $("mk-details").classList.toggle("open", ui.details);
        $("mk-details-sum").setAttribute("aria-expanded", String(ui.details));
        $("mk-details-sum").replaceChildren(h("span", { class: "mk-tri", "aria-hidden": "true" }, ui.details ? "▾" : "▸"), h("b", {}, "Details"), h("span", { class: "mk-dim" }, tx ? ` last sent: #${tx.no} ${tx.title} · ${tx.changes.length} row${tx.changes.length === 1 ? "" : "s"} changed` : " nothing sent yet"));
        if (!ui.details) return $("mk-details-body").replaceChildren();
        $("mk-details-body").replaceChildren(
            h(
                "div",
                { class: "mk-col" },
                h("h3", {}, "Sent"),
                step.will && !step.done?.(ui) && h("div", { class: "mk-will" }, h("div", { class: "mk-dim" }, "This step will send (proposed):"), h("pre", {}, step.will.join("\n"))),
                tx
                    ? [h("div", { class: "mk-dim" }, `Last sent — transaction #${tx.no}: ${tx.title}`), h("pre", { id: "mk-actions" }, tx.actions.join("\n")), h("table", { class: "mk-kv" }, h("tbody", {}, h("tr", {}, h("th", {}, "Signs"), h("td", {}, tx.signer)), h("tr", {}, h("th", {}, "Pays"), h("td", {}, tx.payer)), h("tr", {}, h("th", {}, "Key"), h("td", {}, tx.key)))), h("ul", { class: "mk-notes" }, tx.notes.map((n) => h("li", {}, n))), tx.freshness && freshTable(tx.freshness)]
                    : h("p", { class: "mk-dim" }, "Nothing has been sent yet."),
            ),
            h("div", { class: "mk-col" }, h("h3", {}, "Changed"), tx ? tx.changes.map((c) => changeTable(c, ui.keyTx ? KEY_COLS : undefined)) : h("p", { class: "mk-dim" }, "—"), h("h3", {}, "Chain state now (proposed tables)"), stateNow(), ui.route.page === "account" && !ui.route.sub && [h("h3", { id: "mk-about-head" }, "Where the About block’s facts come from today"), h("div", { class: "mk-table" }, h("table", { id: "mk-about" }, h("thead", {}, h("tr", {}, h("th", {}, "fact"), h("th", {}, "source"), h("th", {}, "today"))), h("tbody", {}, ABOUT_SOURCES.map(([fact, source, today]) => h("tr", {}, h("th", {}, fact), h("td", {}, source), h("td", { class: /NOT RECORDED/.test(today) ? "mk-ch" : "" }, today))))))]),
        );
    };
    const jump = (index) => {
        const step = steps[index];
        S.reset();
        K.reset();
        ui.keyTx = null;
        step.prep();
        Object.assign(ui, { about: undefined, step: index, finished: false, person: step.who, role: step.role || null, route: { ...step.at }, panel: step.panel || null, ask: null, confirm: null, passkeyAge: step.age ?? 20, passkey: null, form: { ...(step.form || {}) }, said: null, steps: false });
        S.programFails(!!step.bad);
        if (step.asking) return startAsk({ account: SHOP, folder: F.name, ...step.asking });
        draw();
        $("stage").scrollTop = 0;
    };
    const switchPerson = (person) => {
        if (person === ui.person) return;
        Object.assign(ui, { person, role: null, route: { page: "home" }, panel: null, ask: null, confirm: null, passkey: null, form: {}, said: null });
        // (The switch stands for signing in as that person. Where the walk's next step is that person's, it opens there.)
        const step = steps[ui.step], next = steps[ui.step + 1];
        if (step.done?.(ui) && next && next.flow === step.flow && next.who === person) ui.route = { ...next.at };
        draw();
    };
    /** The walk moves on when what the step asked for was done on the screen. */
    const advance = () => {
        for (;;) {
            const step = steps[ui.step], next = steps[ui.step + 1];
            if (!step.done || !step.done(ui)) return (ui.finished = !!step.end);
            if (!next || next.flow !== step.flow || next.aside || step.aside) return (ui.finished = true);
            ui.step++;
        }
    };
    const drawChrome = () => {
        const step = steps[ui.step];
        const flow = flows.find((f) => f.id === step.flow);
        document.documentElement.dataset.mkSteps = ui.steps ? "1" : "";
        $("mk-steps").replaceChildren(
            ...flows.map((f) =>
                h(
                    "div",
                    { class: "mk-flow" },
                    h("div", { class: "mk-flow-name" }, `${f.id}. ${f.name}`),
                    steps.map((s, i) => s.flow === f.id && h("button", { class: `mk-step${i === ui.step ? " on" : ""}${s.aside ? " aside" : ""}`, type: "button", "data-step": s.id, "aria-current": i === ui.step ? "step" : null, onclick: () => jump(i) }, h("span", { class: "mk-no" }, s.id), h("span", {}, s.title), h("span", { class: "mk-as" }, short(s.who)))),
                ),
            ),
        );
        $("mk-hint").replaceChildren(h("div", { class: "mk-hint-words" }, h("b", { id: "mk-step-title" }, `${step.id} · ${flow.name}: ${step.title}`), h("span", { id: "mk-press" }, ui.finished && !step.end ? "Done. Pick another step, or press Next." : step.press)), h("div", { class: "mk-nav" }, h("button", { class: "mk-btn", type: "button", id: "mk-back", disabled: ui.step === 0, onclick: () => jump(ui.step - 1) }, "‹ Back"), h("button", { class: "mk-btn pri", type: "button", id: "mk-next", disabled: ui.step === steps.length - 1, onclick: () => jump(ui.step + 1) }, "Next ›")));
        $("mk-people").replaceChildren(h("span", { class: "mk-lab" }, "You are"), ...S.PEOPLE.map((p) => h("button", { class: "mk-seg", type: "button", id: `mk-as-${short(p)}`, "aria-pressed": String(ui.person === p), title: `Stands for signing in as ${p}`, onclick: () => switchPerson(p) }, short(p))));
        $("mk-scheme").replaceChildren(...["dark", "auto", "light"].map((s) => h("button", { class: "mk-seg", type: "button", id: `mk-scheme-${s}`, "aria-pressed": String(ui.scheme === s), onclick: () => ((ui.scheme = s), draw()) }, s.charAt(0).toUpperCase() + s.slice(1))));
        const choose = (id, label, value, options, onchange) => {
            const sel = h("select", { class: "mk-sel", id, "aria-label": label, onchange: (e) => (onchange(e.target.value), draw()) }, options.map(([v, words]) => h("option", { value: String(v) }, words)));
            sel.value = String(value);
            return [h("span", { class: "mk-lab keep" }, label), sel];
        };
        $("mk-passkey").replaceChildren(...choose("mk-passkey-age", "Passkey last used", ui.passkeyAge, AGES, (v) => (ui.passkeyAge = Number(v))));
        $("mk-program").replaceChildren(...choose("mk-program-state", "The program", S.checkProgram(SHOP, F.name).checks.every((c) => c.ok) ? "ok" : "bad", [["ok", "passes"], ["bad", "fails a check"]], (v) => S.programFails(v === "bad")));
        if (ui.scheme === "auto") delete document.documentElement.dataset.scheme;
        else document.documentElement.dataset.scheme = ui.scheme;
        drawDetails();
        $("mk-steps").querySelector(".mk-step.on")?.scrollIntoView({ block: "nearest" });
    };

    const PAGES = { home: homePage, new: newPage, account: accountPage, accounts: accountsPage, files: filesPage, site: sitePage, store: () => storePage() };
    const draw = () => {
        advance();
        // (Which of the dock's two layouts: by the width the product has, as desk.ts `widthClass` does by the window's.)
        document.body.dataset.width = $("device").clientWidth <= 700 ? "narrow" : "wide";
        document.body.dataset.signed = "in";
        document.body.dataset.view = ui.route.page === "home" || ui.route.page === "new" ? "desk" : "app";
        if (ui.panel) document.body.dataset.panel = ui.panel;
        else delete document.body.dataset.panel;
        drawTop();
        $("panel-me").classList.toggle("open", ui.panel === "me");
        $("panel-me").replaceChildren(...(ui.panel === "me" ? mePanel() : []));
        const stage = $("stage");
        const keep = stage.scrollTop;
        stage.replaceChildren(PAGES[ui.route.page](), ...(ui.ask ? [programAsk()] : []), ...(ui.confirm ? [confirmSheet()] : []), ...(ui.passkey ? [passkeySheet()] : []));
        stage.scrollTop = keep;
        drawChrome();
    };

    const start = () => {
        $("me").addEventListener("click", () => ((ui.panel = ui.panel === "me" ? null : "me"), draw()));
        $("scrim").addEventListener("click", () => ((ui.panel = null), draw()));
        $("net").addEventListener("click", () => go({ page: "home" }));
        $("mk-details-sum").addEventListener("click", () => ((ui.details = !ui.details), draw()));
        $("mk-steps-open").addEventListener("click", () => ((ui.steps = !ui.steps), draw()));
        $("mk-steps-veil").addEventListener("click", () => ((ui.steps = false), draw()));
        window.addEventListener("resize", draw);
        const at = steps.findIndex((s) => s.id === decodeURIComponent(location.hash.slice(1)));
        jump(at < 0 ? 0 : at);
    };
    /** For the walk (walk.mjs): the store, the steps, where the screen is. */
    root.Mock = { ui, jump, hooks: S, flows, steps, goal: (id) => flows.find((f) => f.id === id).goal() };
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
    else start();
})(window);
