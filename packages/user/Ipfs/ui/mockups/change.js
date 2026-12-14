// FILES: SHARING A FOLDER OR A FILE, as a layout to look at (change-hooks.js: every answer is made up, nothing
// is sent, none of it is built).
//
// ONE SHEET, ONE MODEL, on the folder or file itself, as people know it from the share dialogs of their other
// file stores: the people it is shared with (each "Can edit" or "Can view"; a share that comes from a folder
// above is shown as that and changed there), and what everybody else may do (nothing, view when signed in,
// public). The other side is "Shared with you": what others shared, whose it is, and what you can do with it.
// The page holds no rule: what the owner's send becomes (done at once, or a proposal that waits for a shared
// account's approvers) is the answer's kind, as for every app in a role.
//
// WORDS. On the screen: folder, file, share, view, edit, approve, provider, storage, sealed. Never: grant,
// writer, root, session, signature, multi-sig, auth service, read level; R and RW only behind Details.
import { hooks, me, scheme, terminal } from "./change-hooks.js";

if (scheme === "dark" || scheme === "light") document.documentElement.dataset.scheme = scheme;
const here = new URLSearchParams(location.search);
const page = document.getElementById("page");

const h = (tag, attrs = {}, ...children) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
        if (k === "text") e.textContent = v;
        else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
        else if (v !== false && v != null) e.setAttribute(k, v === true ? "" : v);
    }
    for (const c of children.flat(Infinity)) if (c != null && c !== false) e.append(c);
    return e;
};
const COLOURS = ["#b0413e", "#2f6fb3", "#3d8a5a", "#8a5fb0", "#b07a2f", "#2f8f96"];
const face = (name) => h("span", { class: "face", style: `background:${COLOURS[[...name].reduce((n, c) => n + c.charCodeAt(0), 0) % COLOURS.length]}`, text: name[0].toUpperCase(), "aria-hidden": "true" });
const ico = (item) => h("span", { class: `ico ${item.kind}`, "aria-hidden": "true" });
const list = (names) => (names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`);
const nameOf = (path) => path.split("/").at(-1);
const LEVEL = { edit: "Can edit", view: "Can view" };
const can = (level) => (level === "edit" ? "can edit" : "can view");
const whose = (account) => (account === me ? "your" : `${account}'s`);
const link = (changes) => {
    const q = new URLSearchParams(here);
    for (const [k, v] of Object.entries(changes)) v == null ? q.delete(k) : q.set(k, v);
    return `?${q}`;
};

/** What just happened: `done`, `proposed` (it waits for the account's approvers) or `bad` (nothing was sent). */
let said;
const saidLine = () => said && h("p", { id: "said", class: `said ${said.kind}`, role: "status", "data-kind": said.kind, text: said.text });
const sayOf = (answer, account, done) => (said = answer.kind === "proposed" ? { kind: "proposed", text: `Proposed for ${account} — waiting for approval` } : { kind: "done", text: done });
/** One sentence for a change, the same on the sheet and for an approver. */
const sentence = (p, kind = "folder") =>
    p.everyone
        ? p.everyone === "public"
            ? `Make the ${kind} ${p.path} public`
            : p.everyone === "signed"
              ? `Let anyone signed in view the ${kind} ${p.path}`
              : `Stop everybody else viewing the ${kind} ${p.path}`
        : p.level
          ? `Share the ${kind} ${p.path} with ${p.who} (${can(p.level)})`
          : `Unshare the ${kind} ${p.path} with ${p.who}`;

// ------------------------------------------------------------------ an account's files, and the Share sheet on one of them

const sheet = (account, path) => {
    const how = hooks.sends(account);
    const item = hooks.item(account, path);
    const people = hooks.people(account, path);
    const waiting = hooks.waiting(account, path);
    const everyone = hooks.everyone(account, path);
    const space = hooks.space(account);
    const name = nameOf(path);
    const input = h("input", { name: "person", placeholder: "Add a person", autocomplete: "off", autocapitalize: "none", maxlength: "18", "aria-label": "Add a person" });
    if (here.get("typed")) input.value = here.get("typed");
    const level = h("select", { name: "level", "aria-label": "What they can do" }, h("option", { value: "edit", text: "Can edit" }), h("option", { value: "view", text: "Can view" }));
    if (item.sealed) level.value = "view";
    const add = () => {
        const who = input.value.trim().toLowerCase();
        if (!who) return;
        here.delete("typed");
        if (!hooks.exists(who)) said = { kind: "bad", text: `There is no account ${who}. Nothing was sent.` };
        else if (who === account) said = { kind: "bad", text: `${name} is ${whose(account)} already.` };
        else if (people.some((g) => g.who === who && !g.from && g.level === level.value)) said = { kind: "bad", text: `${who} ${can(level.value)} ${name} already.` };
        else sayOf(hooks.share(account, path, who, level.value), account, `Shared with ${who}. ${who} ${can(level.value)} ${name} now.`);
        draw();
    };
    const set = (who, to) => {
        if (!to) return (said = undefined), here.set("un", who), draw();
        sayOf(hooks.share(account, path, who, to), account, `${who} ${can(to)} ${name} now.`);
        draw();
    };
    const un = here.get("un");
    const everybody = (value, label, hint) =>
        h(
            "label",
            { class: "radio" },
            h("input", { type: "radio", name: "everyone", value, checked: everyone === value, disabled: item.sealed && value !== "none", onchange: () => (sayOf(hooks.setEveryone(account, path, value), account, value === "none" ? `Only the people above can view ${name} now.` : value === "signed" ? `Anyone signed in can view ${name} now.` : `${name} is public now.`), draw()) }),
            h("span", {}, label, hint ? h("small", { text: hint }) : null),
        );
    return h(
        "div",
        { class: "share", role: "dialog", "aria-label": `Share ${name}` },
        h("a", { class: "btn plain close", href: link({ path: null, typed: null, un: null }), text: "Done" }),
        h("p", { class: "crumbs", text: [account, ...path.split("/").slice(0, -1)].join(" › ") }),
        h("h1", { text: `Share “${name}”` }),
        // (WHERE IT IS KEPT is the one line that differs between a folder at a provider and one on the network itself.)
        h("p", { class: "crumbs", "data-where": item.kept ?? "provider", text: item.kept === "network" ? "Kept on the network itself" : `Kept at ${whose(account)} provider, ${space.provider}` }),
        saidLine(),
        un
            ? h(
                  "div",
                  { class: "card sheet", role: "alertdialog" },
                  h("p", {}, h("b", { text: `Unshare “${name}” with ${un}?` })),
                  h("p", { class: "lead", text: `${un} will no longer be able to open ${item.kind === "file" ? "it" : "what is in it"}${people.find((g) => g.who === un)?.level === "edit" ? ` or change it. What ${un} put there stays` : ""}.` }),
                  h("p", { class: "lead", "data-kept": "", text: item.sealed ? `This ${item.kind} is sealed, and sharing it gave ${un} the means to open it. Whatever ${un} already opened or copied stays with ${un}: unsharing cannot take that back.` : `Whatever ${un} already opened or copied stays with ${un}: unsharing cannot take that back.` }),
                  h("div", { class: "acts" }, h("button", { class: "btn", type: "button", onclick: () => (here.delete("un"), draw()), text: "Cancel" }), h("button", { class: "btn pri", type: "button", "data-do": "unshare", onclick: () => (here.delete("un"), sayOf(hooks.share(account, path, un, ""), account, `Unshared. ${un} can no longer open ${name}.`), draw()), text: "Unshare" })),
              )
            : null,
        h("h2", { text: "Shared with" }),
        h(
            "div",
            { class: "card" },
            h("div", { class: "row", "data-owner": account }, face(account), h("div", { class: "who" }, h("b", { text: account === me ? "You" : account }), h("small", { text: how.shared ? `Owner · ${list(how.approvers)} see everything; a change here needs ${how.needed} of them` : "Owner" }))),
            people.map((g) => {
                const off = waiting.find((p) => p.who === g.who && !p.from);
                return h(
                    "div",
                    { class: "row", "data-person": g.who, "data-level": g.level },
                    face(g.who),
                    h("div", { class: "who" }, h("b", { text: g.who }), h("small", { text: g.from ? `${LEVEL[g.level]} · because “${nameOf(g.from)}” is shared with ${g.who}` : `Since ${g.since}${how.shared ? ` · approved by ${list(g.by)}` : ""}` })),
                    g.from
                        ? h("span", { class: "from", text: `Change it on “${nameOf(g.from)}”` })
                        : off
                          ? h("span", { class: "chip", text: off.level ? "Change waiting for approval" : "Unshare waiting for approval" })
                          : h("select", { "aria-label": `What ${g.who} can do`, "data-set": g.who, onchange: (e) => set(g.who, e.target.value) }, h("option", { value: "edit", selected: g.level === "edit", text: "Can edit" }), h("option", { value: "view", selected: g.level === "view", text: "Can view" }), h("option", { value: "", text: "Unshare…" })),
                );
            }),
            waiting
                .filter((p) => p.who && !people.some((g) => g.who === p.who && !g.from))
                .map((p) => h("div", { class: "row", "data-waiting": p.who }, face(p.who), h("div", { class: "who" }, h("b", { text: p.who }), h("small", { text: `${LEVEL[p.level]} · proposed by ${p.by} · ${p.approved.length} of ${how.needed} approvals` })), h("span", { class: "chip", text: "Waiting for approval" }))),
            h("form", { class: "add row", onsubmit: (e) => (e.preventDefault(), add()) }, input, level, h("button", { class: "btn pri", type: "submit", "data-do": "add", text: "Share" })),
        ),
        h("p", {
            class: "foot",
            "data-uses": account,
            text: `${item.kind === "file" ? "Somebody who can edit can replace this file." : "Somebody who can edit can add, replace and delete what is in this folder and the folders inside it."} What they put there uses ${whose(account)} storage${item.kept === "network" ? " on the network" : ` (${space.used} of ${space.limit} used)`}, never more than ${whose(account)} limit. They cannot share it further.`,
        }),
        h(
            "p",
            { class: "foot", "data-sealed": item.sealed ? "yes" : "no" },
            item.sealed ? `This ${item.kind} is sealed: only you and the people it is shared with can open it. Sharing it gives a person the means to open it.` : item.kept === "network" ? `This ${item.kind} is not sealed: the people who run the network's nodes could read it.` : `This ${item.kind} is not sealed: the people who run ${whose(account)} provider could read it.`,
        ),
        h("h2", { text: "Everybody else" }),
        h("div", { class: "card" }, everybody("none", "Cannot view it", null), everybody("signed", "Anyone signed in can view it", "They pay for what they read"), everybody("public", "Public: anyone can view it", `${account === me ? "You pay" : `${account} pays`} for what they read`)),
        item.sealed ? h("p", { class: "foot", "data-sealed-line": "", text: `Sealed: only people ${account === me ? "you share" : `${account} shares`} it with can open it.` }) : null,
        waiting.filter((p) => p.everyone).map((p) => h("p", { class: "foot", "data-waiting-everyone": p.everyone }, h("span", { class: "chip", text: "Waiting for approval" }), ` ${sentence(p, item.kind)} · proposed by ${p.by} · ${p.approved.length} of ${how.needed} approvals`)),
        h(
            "details",
            { class: "foot", open: here.get("details") === "1" },
            h("summary", { text: "Details" }),
            h("p", { text: `Path: /${path} in ${account}'s files, kept at ${space.provider}.` }),
            h("p", { text: `Can view is R (read). Can edit is RW (read and write), for this ${item.kind}${item.kind === "folder" ? " and everything under it" : ""}.` }),
            h("p", { text: `Everybody else: ${everyone === "public" ? "public" : everyone === "signed" ? "anyone signed in" : "only the list above"}.` }),
        ),
    );
};

const files = () => {
    const account = hooks.account();
    const open = here.get("path");
    const theirs = account === me ? hooks.sharedWith(me) : [];
    return [
        h("p", { class: "crumbs", text: "Files" }),
        h("h1", { text: account === me ? "Your files" : `${account}'s files` }),
        open ? null : saidLine(),
        h(
            "div",
            { class: "card", style: "margin-top:16px" },
            account === me
                ? h(
                      "div",
                      { class: "row", "data-shared-with-you": theirs.length },
                      h("span", { class: "ico folder people", "aria-hidden": "true" }),
                      h("div", { class: "who" }, h("b", { text: "Shared with you" }), h("small", { text: theirs.length ? `${theirs.length} ${theirs.length === 1 ? "item" : "items"} from ${list([...new Set(theirs.map((g) => g.account))])}` : "Nothing yet" })),
                      h("a", { class: "btn plain", href: link({ view: "mine", path: null }), text: "Open" }),
                  )
                : null,
            hooks
                .items(account)
                .filter((f) => !f.path.includes("/"))
                .map((f) => {
                    const people = hooks.people(account, f.path);
                    const all = hooks.everyone(account, f.path);
                    const shared = [f.sealed ? "Sealed" : "", people.length ? `Shared with ${list(people.map((g) => g.who))}` : "", all === "public" ? "Public" : all === "signed" ? "Anyone signed in" : ""].filter(Boolean).join(" · ");
                    return h(
                        "div",
                        { class: "row", "data-item": f.path },
                        ico(f),
                        h("div", { class: "who" }, h("b", { text: f.path }), h("small", { text: `${f.kind === "folder" ? `${f.items} items · ` : ""}${f.size}${shared ? ` · ${shared}` : ""}` })),
                        h("a", { class: "btn plain", href: link({ path: f.path, un: null, typed: null }), "data-share": f.path, text: "Share" }),
                    );
                }),
        ),
        open ? [h("div", { class: "shade" }), sheet(account, open)] : null,
    ];
};

// ------------------------------------------------------------------ the other side: Shared with you

const mine = () => {
    const shared = hooks.sharedWith(me);
    const key = (g) => `${g.account}/${g.path}`;
    const asked = shared.find((g) => key(g) === here.get("ask"));
    return [
        h("p", { class: "crumbs", text: "Files" }),
        h("h1", { text: "Shared with you" }),
        h("p", { class: "lead", text: "What other people and accounts shared with you. You open it as yourself." }),
        saidLine(),
        asked
            ? h(
                  "div",
                  { class: "card sheet", role: "alertdialog" },
                  h("p", {}, h("b", { text: `Remove “${nameOf(asked.path)}” from your list?` })),
                  h("p", { class: "lead", text: `You will no longer be able to ${asked.level === "edit" ? "edit" : "open"} ${asked.account}'s ${asked.kind} ${asked.path}. This takes effect at once and needs nobody's approval. To get it back, ${asked.account} has to share it with you again.` }),
                  h(
                      "div",
                      { class: "acts" },
                      h("button", { class: "btn", type: "button", onclick: () => (here.delete("ask"), draw()), text: "Cancel" }),
                      h("button", { class: "btn pri", type: "button", "data-do": "leave", onclick: () => (hooks.leave(asked.account, asked.path), here.delete("ask"), (said = { kind: "done", text: `Removed. ${asked.account}'s ${asked.kind} ${asked.path} is no longer shared with you.` }), draw()), text: "Remove" }),
                  ),
              )
            : null,
        h(
            "div",
            { class: "card", style: "margin-top:16px" },
            shared.length
                ? shared.map((g) =>
                      h(
                          "div",
                          { class: "row", "data-shared": key(g) },
                          ico(g),
                          h(
                              "div",
                              { class: "who" },
                              h("b", { text: nameOf(g.path) }),
                              h("small", { "data-from": g.account, text: `From ${g.account} · ${g.level === "edit" ? `You can edit · Uses ${g.account}'s storage` : "You can view"}${g.sealed ? " · Sealed" : ""}` }),
                          ),
                          h(
                              "span",
                              { class: "pair" },
                              g.first
                                  ? h("button", { class: "btn plain", type: "button", "data-open": key(g), onclick: () => (hooks.openAt(g.provider), (said = { kind: "done", text: `Opened from ${g.account}'s provider. You will not be asked again for what ${g.account} shares.` }), draw()), text: `Open from ${g.account}'s provider` })
                                  : h("a", { class: "btn plain", "data-open": key(g), href: link({ view: "open", of: key(g) }), text: "Open" }),
                              h("button", { class: "btn danger", type: "button", "data-leave": key(g), onclick: () => ((said = undefined), here.set("ask", key(g)), draw()), text: "Remove from my list" }),
                          ),
                      ),
                  )
                : h("p", { class: "empty", text: "Nothing is shared with you." }),
        ),
    ];
};

/** A folder of somebody else's, opened by a person who can edit it. */
const opened = () => {
    const g = hooks.sharedWith(me).find((x) => `${x.account}/${x.path}` === here.get("of"));
    if (!g) return [h("h1", { text: "Shared with you" }), h("p", { class: "empty", text: "This is not shared with you." })];
    const space = hooks.space(g.account);
    const inside = [
        { path: "lisbon.jpg", kind: "file", size: "4.1 MB" },
        { path: "plan.txt", kind: "file", size: "2 KB" },
    ];
    if (here.get("added")) inside.push({ path: here.get("added"), kind: "file", size: "3.3 MB", by: me });
    return [
        h("p", { class: "crumbs", text: `Files › Shared with you › ${g.account}` }),
        h("h1", { text: nameOf(g.path) }),
        h("p", { class: "lead", "data-uses": g.account, text: g.level === "edit" ? `You can edit this ${g.kind}. What you add uses ${g.account}'s storage, up to ${g.account}'s limit (${space.used} of ${space.limit} used).` : `You can view this ${g.kind}.` }),
        saidLine(),
        h(
            "div",
            { class: "card", style: "margin-top:16px" },
            inside.map((f) => h("div", { class: "row", "data-item": f.path }, ico(f), h("div", { class: "who" }, h("b", { text: f.path }), h("small", { text: `${f.size}${f.by ? ` · added by you · uses ${g.account}'s storage` : ""}` })))),
        ),
        g.level === "edit" ? h("div", { class: "acts" }, h("button", { class: "btn pri", type: "button", "data-do": "addfile", onclick: () => (hooks.add(g.account, g.path, "beach.jpg"), here.set("added", "beach.jpg"), (said = { kind: "done", text: `beach.jpg added. It uses ${g.account}'s storage.` }), draw()), text: "Add a file" })) : null,
    ];
};

// ------------------------------------------------------------------ what an approver is shown (Shared accounts' page)

const approval = () => {
    const p = hooks.waiting("larimerllc")[0];
    const how = hooks.sends("larimerllc");
    return [
        h("h1", { text: "What an approver sees" }),
        h("p", { class: "lead", text: `${me} opens larimerllc's waiting list in Shared accounts. The sentence and the lines under it are Files' own words for what would be sent.` }),
        h(
            "div",
            { class: "frame" },
            h("small", { text: "Shared accounts · larimerllc · Waiting" }),
            saidLine(),
            p
                ? h(
                      "div",
                      { class: "card sheet" },
                      h("p", {}, h("b", { text: sentence(p) })),
                      h("p", {
                          class: "lead",
                          text: p.level === "edit" ? `${p.who} will be able to add, replace and delete what is in larimerllc's folder ${p.path} and the folders inside it, as ${p.who}. Nothing outside ${p.path}. What ${p.who} adds uses larimerllc's storage.` : p.level === "view" ? `${p.who} will be able to open what is in larimerllc's folder ${p.path}.` : `${p.who} will no longer be able to edit larimerllc's folder ${p.path}. What ${p.who} put there stays.`,
                      }),
                      h("p", { class: "foot", style: "margin:10px 0 0", text: `Proposed by ${p.by} · ${p.approved.length} of ${how.needed} approvals (${list(p.approved)})` }),
                      h("div", { class: "acts" }, h("button", { class: "btn", type: "button", text: "Not now" }), h("button", { class: "btn pri", type: "button", "data-do": "approve", onclick: () => ((said = hooks.approve(p.id).kind === "sent" ? { kind: "done", text: "Approved and sent." } : { kind: "done", text: "Approved. It waits for one more." }), draw()), text: "Approve and send" })),
                  )
                : h("p", { class: "empty", text: "Nothing waits for you." }),
        ),
    ];
};

// ------------------------------------------------------------------ somebody who may not change the folder

const refusal = () => {
    const path = here.get("path") ?? "finance";
    return [
        h("p", { class: "crumbs", text: `Files › larimerllc › ${path}` }),
        h("h1", { text: path }),
        h("p", { id: "said", class: "said bad", role: "alert", "data-kind": "bad", text: `${me} cannot change /${path} for larimerllc. Ask for it in Files.` }),
        h("div", { class: "card sheet" }, h("p", { class: "lead", text: `Nothing was uploaded. An approver of larimerllc can open Share on “${nameOf(path)}” and add you; it needs larimerllc's approvals.` })),
    ];
};

const term = () => [h("h1", { text: here.get("path") ? "The same list in a terminal" : "Shared with you, in a terminal" }), h("pre", { class: "term", text: terminal(hooks.account(), here.get("path")) })];

function draw() {
    const view = here.get("view") ?? "files";
    page.replaceChildren(...(view === "approve" ? approval() : view === "refused" ? refusal() : view === "mine" ? mine() : view === "open" ? opened() : view === "terminal" ? term() : files()).flat(Infinity).filter(Boolean));
}
draw();
