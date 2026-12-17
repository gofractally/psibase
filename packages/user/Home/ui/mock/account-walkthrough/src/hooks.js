// THE DUMMY HOOKS of the account walk-through mock: the one module that "reads and sends". Nothing here is on a
// chain. The screens (ui.js) call ONLY the `AccountHooks` interface below; the store is a small in-memory picture of
// the PROPOSED chain state, and every hook that changes it records the PROPOSED transaction it stands for (who signs,
// who pays, the ordered actions) and the rows it changed (before and after). The Details panel draws that record.
//
//   AccountHooks {
//     create(as, name)                                  accounts::newAccount
//     setManager(as, account, manager)                  accounts::actAsOwner [ auth-delg::setManager ]
//     upload(as, account, folder)                       files::upload            (the manager's own sends)
//     deploy(as, account, folder, code, site)           auth-delg::actAs [ files::deploy ]
//     offerOwnership(as, account, to, { dropRecovery }) nft::credit (+ accounts::setRecovery)
//     acceptOwnership(as, account)                      nft::debit
//     takeBack(as, account)                             nft::uncredit (+ accounts::setRecovery back)
//     setControl(as, account, control)                  accounts::actAsOwner [ accounts::setAuthServ, <service>::set… ]
//                                                       a team: members [{ account | key, weight }] and a threshold
//     approve(as, proposalId)                           auth-multi::approve (the one that reaches the threshold runs it)
//     setRecovery(as, account, contact)                 accounts::actAsOwner [ accounts::setRecovery ]
//     startRecovery(as, account, newOwner)              accounts::startRecovery
//     cancelRecovery(as, account)                       accounts::cancelRecovery
//     finishRecovery(as, account)                       accounts::finishRecovery (after the waiting time)
//     // reads
//     exists(name) · account(name) · standing(person, account) · offersFor(person) · resetsFor(person)
//     owned(person) · managed(person) · state() · last() · reset()
//   }
//   Every send answers { ok: true, tx } or { ok: false, why } — `why` is a sentence a person can read.
(function (root) {
    "use strict";
    const PEOPLE = ["alice-2026", "bob-2026", "carol-2026"];
    const WAIT_DAYS = 7;
    const NETWORK = "psinet.example";
    /** What the mock's folder chooser "picks": there is no real file chooser here. */
    const SHOP_SITE = {
        name: "shop-site",
        code: "service.wasm",
        site: "site",
        files: [
            { path: "service.wasm", size: "212 KB", kind: "app" },
            { path: "site/index.html", size: "4.1 KB", kind: "web page" },
            { path: "site/style.css", size: "2.3 KB", kind: "style sheet" },
            { path: "site/logo.svg", size: "1.2 KB", kind: "picture" },
            { path: "site/shop.js", size: "38 KB", kind: "script" },
            { path: "listing/icon.svg", size: "1.9 KB", kind: "store icon" },
            { path: "listing/about.md", size: "1.1 KB", kind: "store description" },
            { path: "listing/terms.md", size: "0.8 KB", kind: "terms" },
            { path: "listing/screen-1.png", size: "96 KB", kind: "screenshot" },
            { path: "listing/screen-2.png", size: "88 KB", kind: "screenshot" },
        ],
        /** What the App Store reads out of the folder for a listing. The category is NOT in the folder: it is chosen in the store. */
        listing: { name: "Shop", line: "Mugs, posters and tote bags, made to order.", description: "A small shop. Pick a thing, pay in PSI, and it is made and sent within the week.\n\nOrders and their state are kept by the shop’s own account; nothing is kept about you beyond the order.", icon: true, shots: 2, terms: true },
    };

    const clone = (x) => JSON.parse(JSON.stringify(x));
    const MARKET = "market";
    const fresh = () => ({ accounts: {}, nft: {}, "auth-delg": {}, "auth-multi": {}, proposals: {}, files: {}, setcode: {}, market: {}, profiles: {}, "app-store": {} });
    let state = fresh();
    let log = [];
    let nextNft = 1041;
    let fakeHash = 0;
    /** Who made each account. NOT IN ANY TABLE: the chain does not record it today (README, questions). */
    let madeBy = {};
    /** "Always allow <app> to do this for <account>": kept by the program service's CLIENT side, on this device. Not a table. */
    let allows = {};
    /** The mock's own switch: the program in the folder fails one of the client-side checks. */
    let badProgram = false;
    /**
     * PASSKEY FRESHNESS. The client side of each service declares, with the action it adds, how long ago at most the
     * passkey may have been used: T > 0 seconds; 0 = confirm with the passkey now; -1 = no requirement (any session age).
     * Nothing is asked while the transaction is put together. JUST BEFORE SIGNING Home takes the strictest of them and,
     * only if the passkey was used longer ago than that, asks for it: once for the whole transaction.
     */
    const FRESH = { setcode: 60, files: 3600, store: -1 };
    /** What is said under a send of how the person consented. */
    const consentNotes = (opts, sets) => [
        sets
            ? `consent: setcode's client plugin${opts?.remembered ? " (its page was NOT shown: allowed before)" : ", on its own page in a window of Home's"}, remembered: ${opts?.remembered ? "yes" : "no"}${opts?.always ? " (kept from now on: “Always allow”)" : ""}`
            : "consent: none asked. No program is set, so setcode's client plugin adds no action and asks no question.",
        `Pages shown: ${sets && !opts?.remembered ? "the program service's own page (its question and its checks), in a window whose title bar is Home's" : "no service's page"}; Home's own passkey step: ${opts?.passkey?.asked ? "shown" : "not shown"}. Home approves no program: it routes, and enforces the freshness asked.`,
    ];
    const withFreshness = (answer, rows, opts) => {
        if (answer.ok) log[log.length - 1].freshness = { rows, ...(opts?.passkey ?? { min: hooks.strictest(rows), age: 20, ageWords: "20 s ago", asked: false }) };
        return answer;
    };
    const hash = (tag) => `${tag}…${(0xa1c3 + 7919 * ++fakeHash).toString(16).slice(-4)}`;

    /** Rows that differ between two pictures of the state: [{ table, key, before, after }]. */
    const diff = (before, after) => {
        const out = [];
        for (const table of Object.keys(after)) {
            const keys = new Set([...Object.keys(before[table] || {}), ...Object.keys(after[table])]);
            for (const key of keys) {
                const b = (before[table] || {})[key] ?? null;
                const a = after[table][key] ?? null;
                if (JSON.stringify(b) !== JSON.stringify(a)) out.push({ table, key, before: b, after: a });
            }
        }
        return out;
    };
    /** One proposed transaction: changes the state through `change`, and is recorded with what it changed. */
    const send = (tx, change) => {
        const before = clone(state);
        change(state);
        const record = { no: log.length + 1, ...tx, changes: diff(before, state) };
        log.push(record);
        return { ok: true, tx: record };
    };
    const no = (why) => ({ ok: false, why });

    const acct = (name) => state.accounts[name];
    const token = (name) => (acct(name) ? state.nft[acct(name).ownerToken] : undefined);
    const ownerOf = (name) => token(name)?.holder;
    /** Who the account's own rule lets act as it (the owner apart: the owner always may). */
    const managersOf = (name) => {
        const a = acct(name);
        if (!a) return [];
        if (a.authService === "auth-delg") return [state["auth-delg"][name].manager];
        if (a.authService === "auth-multi") return state["auth-multi"][name].members.filter((m) => m.account).map((m) => m.account);
        return [];
    };
    const weightOf = (name, person) => state["auth-multi"][name]?.members.find((m) => m.account === person)?.weight ?? 0;
    /** A member as Details writes one: { account | key, weight }. */
    const memberText = (m) => `{ ${m.account ?? `key ${m.fingerprint}`}, ${m.weight} }`;
    /** A KEY AS IT WAS PASTED, in any usual form: spaces, line breaks and a PEM's header lines are dropped. Never handed back to be fixed. */
    const cleanKey = (text) => String(text).replace(/-----[^-]*-----/g, "").replace(/\s+/g, "");
    const fingerprintOf = (text) => {
        let x = 2166136261;
        for (const c of cleanKey(text)) x = Math.imul(x ^ c.charCodeAt(0), 16777619) >>> 0;
        return `${x.toString(16).padStart(8, "0").slice(0, 4)}…${((x * 2654435761) >>> 0).toString(16).padStart(8, "0").slice(-4)}`;
    };
    const controlOf = (name) => {
        const a = acct(name);
        if (!a) return undefined;
        if (a.authService === "auth-delg") return { kind: "one", manager: state["auth-delg"][name].manager };
        if (a.authService === "auth-multi") return { kind: "team", members: clone(state["auth-multi"][name].members), threshold: state["auth-multi"][name].threshold };
        return { kind: "owner" };
    };
    const known = (name) => PEOPLE.includes(name) || !!acct(name);
    const ownerOnly = (as, account, what) => {
        if (!acct(account)) return `There is no account named ${account}.`;
        const listing = state.market[acct(account).ownerToken];
        if (listing) return listing.listingOwner === as ? `${account} is on the market, and the market holds it until it is sold or you take it off. Take it off the market before you ${what}.` : `${account} is on the market. Nobody can ${what} until it is sold or taken off.`;
        if (token(account).pendingTo && ownerOf(account) === as) return `${account} is being handed to ${token(account).pendingTo}. Take the offer back before you ${what}.`;
        if (ownerOf(account) !== as) return `Only the owner of ${account} can ${what}. The owner is ${ownerOf(account)}.`;
        return "";
    };
    /** The inner actions of a change of control, as the owner sends them. */
    const controlActions = (account, control, was) => {
        const service = control.kind === "one" ? "auth-delg" : control.kind === "team" ? "auth-multi" : "auth-owner";
        const actions = [];
        if (was !== service) actions.push(`${account} → accounts::setAuthServ(${service})`);
        if (control.kind === "one") actions.push(`${account} → auth-delg::setManager(${control.manager})`);
        if (control.kind === "team") actions.push(`${account} → auth-multi::setRecord({ members: [ ${control.members.map(memberText).join(", ")} ], threshold: ${control.threshold} })`);
        return { service, actions };
    };
    const applyControl = (s, account, control) => {
        const { service } = controlActions(account, control, s.accounts[account].authService);
        s.accounts[account].authService = service;
        delete s["auth-delg"][account];
        delete s["auth-multi"][account];
        if (control.kind === "one") s["auth-delg"][account] = { account, manager: control.manager };
        if (control.kind === "team") s["auth-multi"][account] = { account, members: clone(control.members), threshold: control.threshold };
    };

    const hooks = {
        PEOPLE,
        MARKET,
        WAIT_DAYS,
        NETWORK,
        SHOP_SITE,

        // ---- reads ----
        exists: (name) => known(name),
        account: (name) => {
            const a = acct(name);
            if (!a) return undefined;
            const t = token(name);
            return {
                account: name,
                owner: t.holder,
                offeredTo: t.pendingTo,
                listing: state.market[t.id] ? { listingOwner: state.market[t.id].listingOwner, price: state.market[t.id].price } : null,
                control: controlOf(name),
                recovery: a.recovery,
                pendingRecovery: a.pendingRecovery ? { ...a.pendingRecovery } : null,
                inStore: state["app-store"][name] ? { ...state["app-store"][name] } : null,
                deployed: state.setcode[name] ? { address: `${name}.${NETWORK}`, folder: state.setcode[name].folder } : null,
                folders: Object.values(state.files)
                    .filter((f) => f.path.startsWith(`${name}/`) && !f.path.endsWith("(site)"))
                    .map((f) => f.path.slice(name.length + 1)),
            };
        },
        /** What `person` is to `account`: any of owner, manager, recovery contact, the one it is offered to. */
        standing: (person, account) => ({
            owner: ownerOf(account) === person,
            manager: managersOf(account).includes(person),
            recovery: acct(account)?.recovery === person,
            offered: token(account)?.pendingTo === person,
            lister: !!acct(account) && state.market[acct(account).ownerToken]?.listingOwner === person,
        }),
        /** What waits for approval at an account: who asked, who approved, how far it is, who else can approve. */
        proposals: (account) =>
            Object.values(state.proposals)
                .filter((p) => p.account === account)
                .map((p) => {
                    const team = state["auth-multi"][account];
                    const have = p.approved.reduce((sum, m) => sum + weightOf(account, m), 0);
                    const rest = team.members.filter((m) => !p.approved.includes(m.account));
                    return { id: p.id, account, by: p.by, folder: p.args.folder, approved: p.approved.slice(), have, need: team.threshold, plain: team.members.every((m) => m.weight === 1), rest: rest.map((m) => m.account ?? m.label) };
                }),
        /** What waits for THIS person's approval. */
        proposalsFor: (person) => Object.keys(state.accounts).flatMap((name) => hooks.proposals(name)).filter((p) => weightOf(p.account, person) > 0 && !p.approved.includes(person)),
        cleanKey,
        fingerprintOf,
        /**
         * THE PROGRAM SERVICE'S CLIENT-SIDE CHECKS of the program about to be set, each in a person's words, and what
         * setting it will change. (setcode's client plugin: it looks at the file before anything is sent.)
         */
        checkProgram: (account, folder) => {
            const was = state.setcode[account];
            return {
                file: `${folder}/${SHOP_SITE.code}`,
                fingerprint: "9f2e…dfa1",
                changes: was ? `It replaces the program ${account} runs now (set today).` : `${account} runs no program yet.`,
                checks: [
                    { id: "valid", says: "It is a valid program", ok: true },
                    { id: "allowed", says: badProgram ? "It uses something the network does not allow" : "It only uses what the network allows", ok: !badProgram, fix: "It asks for a way to reach outside the network. Build it without that, upload the folder again, and try again." },
                    { id: "size", says: "Size 212 KB — within the limit", ok: true },
                    { id: "match", says: `It matches the file in ${folder}`, ok: true },
                ],
            };
        },
        programFails: (on) => (badProgram = !!on),
        /** The store's send sets the program only when the folder's differs from what the account runs. (In this mock: when it runs none.) */
        setsProgram: (kind, account) => kind !== "list" || !state.setcode[account],
        allowedAlways: (app, account) => !!allows[`${app}/${account}`],
        allowAlways: (app, account) => (allows[`${app}/${account}`] = true),
        /** One row per action of the send: which client side declared it, and the freshness it asks. */
        freshnessOf: (kind, account) =>
            kind === "list"
                ? [...(hooks.setsProgram(kind, account) ? [{ action: "setcode::authCode", by: "setcode's plugin (it looked at the action the App Store added)", T: FRESH.setcode }] : []), { action: "ipfs::deploy", by: "Files' plugin", T: FRESH.files }, { action: "app-store::list", by: "the App Store's plugin", T: FRESH.store }]
                : [{ action: "files::deploy", by: "Files' plugin", T: FRESH.files }, { action: "files::deploy (the program it sets)", by: "setcode's plugin (asked by Files')", T: FRESH.setcode }],
        /** THE STRICTEST: the least of those that ask anything; 0 = the passkey now; -1 = nobody asks. */
        strictest: (rows) => {
            const asked = rows.map((r) => r.T).filter((t) => t >= 0);
            return asked.length ? Math.min(...asked) : -1;
        },
        /**
         * THE "ABOUT" FACTS of an account, as its page says them. Dummy numbers; what a real page would read is in
         * the mock's Details (where each fact comes from today, and what is not recorded at all).
         */
        about: (name) => {
            const person = PEOPLE.includes(name);
            const a = person ? undefined : hooks.account(name);
            if (!person && !a) return undefined;
            const mine = log.filter((t) => t.signer === name || t.actions.some((x) => x.includes(`${name} →`)));
            const changed = [...log].reverse().find((t) => !person && t.changes.some((c) => ["accounts", "nft", "auth-delg", "auth-multi", "market"].includes(c.table)));
            return {
                person,
                by: person ? "dana-2026" : madeBy[name],
                when: person ? "12 Mar 2026" : "today",
                status: "Active",
                app: a?.deployed ? { updated: "today", listed: !!a.inStore } : null,
                website: a?.deployed ? a.deployed.address : null,
                storage: `${a?.folders.length ? "258 KB" : "0 KB"} of 1.0 GB`,
                signed: (person ? 42 : 0) + mine.length,
                changed: person ? "2 days ago" : changed ? "today" : "never",
                owns: person ? hooks.owned(name).length : 0,
                manages: person ? hooks.managed(name).filter((n) => !hooks.owned(name).includes(n)).length : 0,
            };
        },
        /** The name, picture and one line others see for an account (a person's too). */
        profile: (name) => ({ displayName: state.profiles[name]?.displayName ?? "", line: state.profiles[name]?.line ?? "" }),
        mayManage: (person, name) => person === name || ownerOf(name) === person || managersOf(name).includes(person),
        /** What the App Store finds in a folder for a listing, or undefined where there is no such folder. */
        listingOf: (account, folder) => (state.files[`${account}/${folder}`] && folder === SHOP_SITE.name ? { ...SHOP_SITE.listing, program: SHOP_SITE.code, pages: SHOP_SITE.site } : undefined),
        /** EVERY REQUIREMENT OF A LISTING, each passed or not, with how to put it right in a person's words. */
        requirements: (listing, category) => [
            { id: "icon", says: "Has an icon", ok: !!listing?.icon, fix: "Add a square picture named icon to the folder’s listing folder." },
            { id: "name", says: "A name of 40 characters or fewer", ok: !!listing?.name && listing.name.length <= 40, fix: "Shorten the name to 40 characters." },
            { id: "line", says: "One line of 100 characters or fewer", ok: !!listing?.line && listing.line.length <= 100, fix: "Say it in one line of 100 characters." },
            { id: "category", says: "A category is chosen", ok: !!category, fix: "Choose a category under the preview." },
            { id: "shot", says: "At least one screenshot", ok: (listing?.shots ?? 0) >= 1, fix: "Add a screenshot to the folder’s listing folder." },
            { id: "description", says: "A description", ok: !!listing?.description, fix: "Add a description to the folder’s listing folder." },
            { id: "terms", says: "Terms", ok: !!listing?.terms, fix: "Add your terms to the folder’s listing folder." },
            { id: "program", says: "The app’s program is in the folder", ok: !!listing?.program, fix: "Put the app’s program in the folder." },
            { id: "pages", says: "Its pages are in the folder", ok: !!listing?.pages, fix: "Put the app’s pages in a folder named site." },
        ],
        listings: () => Object.keys(state.accounts).filter((name) => state.market[acct(name).ownerToken]).map((name) => ({ account: name, ...state.market[acct(name).ownerToken] })),
        owned: (person) => Object.keys(state.accounts).filter((name) => ownerOf(name) === person),
        managed: (person) => Object.keys(state.accounts).filter((name) => managersOf(name).includes(person) || ownerOf(name) === person),
        offersFor: (person) => Object.keys(state.accounts).filter((name) => token(name).pendingTo === person).map((name) => ({ account: name, from: ownerOf(name) })),
        /** Owner resets under way that `person` should be told of: as the owner (may cancel) or as the one who asked. */
        resetsFor: (person) =>
            Object.keys(state.accounts)
                .filter((name) => acct(name).pendingRecovery && (ownerOf(name) === person || acct(name).pendingRecovery.by === person))
                .map((name) => ({ account: name, ...acct(name).pendingRecovery, mine: ownerOf(name) === person })),
        state: () => clone(state),
        last: () => (log.length ? log[log.length - 1] : undefined),
        log: () => log.slice(),
        reset: () => {
            state = fresh();
            log = [];
            madeBy = {};
            allows = {};
            badProgram = false;
            nextNft = 1041;
            fakeHash = 0;
        },

        // ---- sends ----
        create: (as, name) => {
            if (known(name)) return no("That one is taken. Try another.");
            if (name.length < 4 || !/\d/.test(name)) return no("A free name has at least 4 characters and one digit.");
            const id = nextNft++;
            return send({ title: "Create the account", signer: as, payer: as, key: `${as}'s own key (no extra prompt)`, actions: [`${as} → accounts::newAccount(${name})`], notes: [`accounts mints the ownership token (nft ${id}) to ${as}, sets auth-delg with manager ${as}, and recovery ${as}.`] }, (s) => {
                s.nft[id] = { id, holder: as, pendingTo: null };
                s.accounts[name] = { account: name, ownerToken: id, authService: "auth-delg", recovery: as, pendingRecovery: null };
                madeBy[name] = as;
                s["auth-delg"][name] = { account: name, manager: as };
            });
        },
        setManager: (as, account, manager) => hooks.setControl(as, account, { kind: "one", manager }),
        setControl: (as, account, control) => {
            const refused = ownerOnly(as, account, "change how it is controlled");
            if (refused) return no(refused);
            if (control.kind === "one" && !PEOPLE.includes(control.manager)) return no(`There is no person named ${control.manager || "that"}.`);
            if (control.kind === "team") {
                if (control.members.length < 2) return no("A team has at least two members.");
                if (control.members.some((m) => !(m.weight >= 1) || (!m.key && !PEOPLE.includes(m.account)))) return no("Every member is a person here or a key, and counts for at least 1.");
                if (control.threshold < 1) return no("At least one approval is needed.");
                if (control.threshold > control.members.reduce((sum, m) => sum + m.weight, 0)) return no("That can never be met: raise a weight or lower what is needed.");
            }
            const { actions } = controlActions(account, control, acct(account).authService);
            const title = control.kind === "one" ? "Appoint the manager" : control.kind === "team" ? "Hand the managing to a team" : "Only the owner acts";
            return send({ title, signer: as, payer: as, key: `${as}'s own key (no extra prompt)`, actions: [`${as} → accounts::actAsOwner(${account}, [`, ...actions.map((a) => `    ${a}`), `])`], notes: [`accounts checks that ${as} holds nft ${acct(account).ownerToken} before it runs the inner actions as ${account}.`, `${as} stays the owner.`] }, (s) => applyControl(s, account, control));
        },
        upload: (as, account, folder) => {
            if (!acct(account)) return no(`There is no account named ${account}.`);
            if (!managersOf(account).includes(as) && ownerOf(account) !== as) return no(`You do not manage ${account}, so you cannot add files to it.`);
            const path = `${account}/${folder.name}`;
            return send({ title: "Upload the folder", signer: as, payer: as, key: `${as}'s own key (no extra prompt)`, actions: folder.files.map((f) => `${as} → files::upload(${path}/${f.path})`), notes: [`${as}'s OWN sends (not as ${account}): Files lets the account's manager write under ${account}/. Shown as one batch; a real upload may be several.`, "Open question: who pays for the storage (see README)."] }, (s) => {
                s.files[path] = { path, root: hash("bafy") };
            });
        },
        deploy: (as, account, folder, code, site, opts) => {
            if (!acct(account)) return no(`There is no account named ${account}.`);
            if (badProgram) return no("The program in the folder cannot be used: it uses something the network does not allow.");
            const control = controlOf(account);
            const isOwner = ownerOf(account) === as;
            if (!isOwner && !managersOf(account).includes(as)) return no(`You do not manage ${account}, so you cannot deploy to it.`);
            if (!state.files[`${account}/${folder}`]) return no(`Upload the folder ${folder} first.`);
            const inner0 = `${account} → files::deploy(${account}/${folder}, code: ${code}, site: ${site}/)`;
            // A TEAM, and this member's weight alone is not enough: it becomes a proposal that waits for the others.
            if (!isOwner && control.kind === "team" && weightOf(account, as) < control.threshold) {
                if (Object.values(state.proposals).some((p) => p.account === account)) return no(`A deploy of ${account} is already waiting for approval.`);
                const id = Object.keys(state.proposals).length + log.filter((t) => t.title === "Propose the deploy").length + 1;
                const answer = send({ title: "Propose the deploy", signer: as, payer: as, key: `${as}'s own key`, actions: [`${as} → auth-multi::propose(${account}, [`, `    ${inner0}`, `])`], notes: [...consentNotes(opts, true), `${as} counts for ${weightOf(account, as)} of the ${control.threshold} needed, so nothing runs yet: the proposal waits. Proposing counts as ${as}'s own approval.`, "The inner action runs, as ONE transaction with the approval that completes it, when the weights of those who approved reach the threshold."] }, (s) => {
                    s.proposals[id] = { id, account, by: as, does: `files::deploy(${folder})`, approved: [as], args: { folder, code, site } };
                });
                return { ...withFreshness(answer, hooks.freshnessOf("deploy", account), opts), waiting: hooks.proposals(account)[0] };
            }
            const inner = `${account} → files::deploy(${account}/${folder}, code: ${code}, site: ${site}/)`;
            const wrap = isOwner && !managersOf(account).includes(as) ? `accounts::actAsOwner` : `${acct(account).authService}::actAs`;
            return withFreshness(send({ title: "Deploy", signer: as, payer: as, key: `${as}'s own key`, actions: [`${as} → ${wrap}(${account}, [`, `    ${inner}`, `])`], notes: [...consentNotes(opts, true), `ONE transaction. ${wrap} checks that ${as} may act as ${account}; files::deploy then sets the code and the site in the same transaction, so both change or neither.`] }, (s) => {
                s.setcode[account] = { account, codeHash: hash("sha256:9f2e"), folder };
                s.files[`${account}/ (site)`] = { path: `${account}/ (site)`, root: hash("bafy") };
            }), hooks.freshnessOf("deploy", account), opts);
        },
        /** A member approves what waits. The approval that reaches the threshold runs it, in the same transaction. */
        approve: (as, id) => {
            const p = state.proposals[id];
            if (!p) return no("That is no longer waiting.");
            if (!weightOf(p.account, as)) return no(`You are not a member of the team that manages ${p.account}.`);
            if (p.approved.includes(as)) return no("You have approved it already.");
            const need = state["auth-multi"][p.account].threshold;
            const have = [...p.approved, as].reduce((sum, m) => sum + weightOf(p.account, m), 0);
            const runs = have >= need;
            const inner = `${p.account} → files::deploy(${p.account}/${p.args.folder}, code: ${p.args.code}, site: ${p.args.site}/)`;
            return send({ title: runs ? "Approve, and it runs" : "Approve", signer: as, payer: as, key: `${as}'s own key (no extra prompt)`, actions: [`${as} → auth-multi::approve(${p.account}, ${id})`, ...(runs ? [`    ⤷ runs: ${inner}`] : [])], notes: [`Weights of those who approved: ${have} of ${need} needed.`, runs ? `Reached: auth-multi runs the proposed action as ${p.account} inside this same transaction, and the proposal is gone.` : "Not reached yet: it keeps waiting."] }, (s) => {
                if (!runs) return void s.proposals[id].approved.push(as);
                delete s.proposals[id];
                s.setcode[p.account] = { account: p.account, codeHash: hash("sha256:9f2e"), folder: p.args.folder };
                s.files[`${p.account}/ (site)`] = { path: `${p.account}/ (site)`, root: hash("bafy") };
            });
        },
        setProfile: (as, account, profile) => {
            if (!hooks.mayManage(as, account)) return no(`Only somebody who manages ${account} can change its profile.`);
            const own = as === account;
            const inner = `${account} → profiles::setProfile(${JSON.stringify(profile.displayName)}, ${JSON.stringify(profile.line)})`;
            const wrap = own ? [inner] : [`${as} → ${ownerOf(account) === as && !managersOf(account).includes(as) ? "accounts::actAsOwner" : `${acct(account).authService}::actAs`}(${account}, [`, `    ${inner}`, `])`];
            return send({ title: "Change the profile", signer: as, payer: as, key: `${as}'s own key (no extra prompt)`, actions: wrap, notes: [own ? "A person's own profile: their own send." : `Whoever manages ${account} may: the account's own rule lets ${as} act as it.`] }, (s) => {
                s.profiles[account] = { account, displayName: profile.displayName, line: profile.line };
            });
        },
        /**
         * "LIST YOUR APP", sent by the App Store: ONE transaction that sets the program the account runs, makes the
         * folder its site, and lists it. Refused unless every requirement of a listing passes.
         */
        listApp: (as, account, folder, category, opts) => {
            if (!acct(account)) return no(`There is no account named ${account}.`);
            if (!managersOf(account).includes(as) && ownerOf(account) !== as) return no(`You do not manage ${account}, so you cannot list it.`);
            const listing = hooks.listingOf(account, folder);
            if (!listing) return no(`There is no app in the folder ${folder}.`);
            const failed = hooks.requirements(listing, category).filter((r) => !r.ok);
            if (failed.length) return no(`Not ready to list yet. ${failed.map((r) => r.fix).join(" ")}`);
            const control = controlOf(account);
            if (control.kind === "team" && ownerOf(account) !== as && weightOf(account, as) < control.threshold) return no(`${account} is managed by a team. Listing by a team’s proposal is not part of this mock.`);
            const code = hash("sha256:9f2e");
            const sets = hooks.setsProgram("list", account);
            if (sets && badProgram) return no("The program in the folder cannot be used: it uses something the network does not allow.");
            const rows = hooks.freshnessOf("list", account);
            const wrap = ownerOf(account) === as && !managersOf(account).includes(as) ? "accounts::actAsOwner" : `${acct(account).authService}::actAs`;
            return withFreshness(send({ title: sets ? "List the app" : "Update the listing", signer: as, payer: as, key: `${as}'s own key`, actions: [`${as} → ${wrap}(${account}, [`, ...(sets ? [`    ${account} → setcode::authCode(${account}, ${code}, 0, 0)`] : []), `    ${account} → ipfs::deploy("${folder}", [${listing.program}], site: true)`, `    ${account} → app-store::list("/${listing.pages}", "${listing.name}", "…", "${category}")`, `])`], notes: ["ONE transaction, issued by the App Store's side (its client plugin asks Files' to deploy): the program, the site and the listing change together or not at all.", ...consentNotes(opts, sets), "Making the folder the site (Files) and listing it (App Store) are the manager's ordinary acts in the app they pressed the button in: neither asks a question of its own (a decision to confirm, README).", sets ? "An update that changes only pages carries no setcode::authCode line: the strictest freshness is then Files' looser one." : "Only pages and the listing change: no setcode::authCode line, so the strictest freshness is Files'."] }, (s) => {
                if (sets) s.setcode[account] = { account, codeHash: code, folder };
                s.files[`${account}/ (site)`] = { path: `${account}/ (site)`, root: hash("bafy") };
                s["app-store"][account] = { account, name: listing.name, line: listing.line, category, path: `/${listing.pages}` };
            }), rows, opts);
        },
        offerOwnership: (as, account, to, opts) => {
            const refused = ownerOnly(as, account, "hand it over");
            if (refused) return no(refused);
            if (!PEOPLE.includes(to)) return no(`There is no person named ${to || "that"}.`);
            if (to === as) return no("You already own it.");
            const id = acct(account).ownerToken;
            const drop = !!opts?.dropRecovery && acct(account).recovery === as;
            const actions = [...(drop ? [`${as} → accounts::actAsOwner(${account}, [`, `    ${account} → accounts::setRecovery(${to})`, `])`] : []), `${as} → nft::credit(${id}, ${to})`];
            return send({ title: "Offer the ownership", signer: as, payer: as, key: `${as}'s PASSKEY (asked for: this is the one step that stops the person)`, actions, notes: ["Two-sided: the token only moves when the receiver accepts (nft::debit). Until then the holder, and so the owner, is unchanged.", ...(drop ? [`Recovery contact moved from ${as} to ${to} in the same transaction, so the former owner cannot take the account back by a reset. Taking the offer back puts it back.`] : [`${acct(account).recovery} stays the recovery contact and could later start an owner reset.`]), "The manager is not touched: whoever manages the account keeps working."] }, (s) => {
                s.nft[id].pendingTo = to;
                if (drop) {
                    s.accounts[account].recoveryBefore = s.accounts[account].recovery;
                    s.accounts[account].recovery = to;
                }
            });
        },
        takeBack: (as, account) => {
            if (!acct(account)) return no(`There is no account named ${account}.`);
            const t = token(account);
            if (t.holder !== as) return no(`Only the owner of ${account} can take an offer back.`);
            if (!t.pendingTo) return no("There is no offer to take back.");
            const back = acct(account).recoveryBefore;
            return send({ title: "Take the offer back", signer: as, payer: as, key: `${as}'s own key (no extra prompt)`, actions: [`${as} → nft::uncredit(${t.id})`, ...(back ? [`${as} → accounts::actAsOwner(${account}, [`, `    ${account} → accounts::setRecovery(${back})`, `])`] : [])], notes: ["Possible at any time before the receiver accepts."] }, (s) => {
                s.nft[t.id].pendingTo = null;
                if (back) s.accounts[account].recovery = back;
                delete s.accounts[account].recoveryBefore;
            });
        },
        acceptOwnership: (as, account) => {
            if (!acct(account)) return no(`There is no account named ${account}.`);
            const t = token(account);
            if (t.pendingTo !== as) return no(`${account} has not been offered to you.`);
            const from = t.holder;
            return send({ title: "Accept the ownership", signer: as, payer: as, key: `${as}'s own key (no extra prompt)`, actions: [`${as} → nft::debit(${t.id})`], notes: [`Rides the token service's own accept step: nobody can be made the owner of an account without accepting. A receiver who has never accepted account tokens sees the offer first, never the account.`, `The holder changes from ${from} to ${as}: ${as} is the owner from this transaction on. Manager and recovery contact are not touched by it.`] }, (s) => {
                s.nft[t.id].holder = as;
                s.nft[t.id].pendingTo = null;
                delete s.accounts[account].recoveryBefore;
            });
        },
        // THE MARKET IS AN ESCROW AGENT (the owner's ruling): listing moves the ownership token to the market, which
        // "owns" the account until it is sold or taken off. The manager keeps working exactly as before.
        listOnMarket: (as, account, price) => {
            const refused = ownerOnly(as, account, "put it on the market");
            if (refused) return no(refused);
            if (!(Number(price) > 0)) return no("Say a price above zero.");
            const id = acct(account).ownerToken;
            return send({ title: "Put the account on the market", signer: as, payer: as, key: `${as}'s PASSKEY (asked for)`, actions: [`${as} → nft::credit(${id}, ${MARKET})`, `${as} → market::list(${id}, ${price} PSI)`], notes: [`market::list takes the token (nft::debit) in the same transaction: the holder is now ${MARKET}, an escrow. While it holds the token the market's code can do anything an owner can — see the README's questions.`, `${as} can no longer use an owner's powers; ${as} → market::cancel(${id}) returns the token; only the listing owner the market recorded may cancel.`, "The account's own rule (its manager) and its recovery contact are not touched."] }, (s) => {
                s.nft[id].holder = MARKET;
                s.market[id] = { nft: id, listingOwner: as, price: `${price} PSI` };
            });
        },
        cancelListing: (as, account) => {
            const id = acct(account)?.ownerToken;
            const listing = state.market[id];
            if (!listing) return no(`${account} is not on the market.`);
            if (listing.listingOwner !== as) return no(`Only ${listing.listingOwner}, who put ${account} on the market, can take it off.`);
            return send({ title: "Take it off the market", signer: as, payer: as, key: `${as}'s own key (no extra prompt)`, actions: [`${as} → market::cancel(${id})`], notes: [`Only the listing owner the market recorded (${as}) may cancel. The market returns the token: the holder is ${as} again, with an owner's powers back, and ${as} may list it again.`] }, (s) => {
                s.nft[id].holder = as;
                delete s.market[id];
            });
        },
        buy: (as, account) => {
            const id = acct(account)?.ownerToken;
            const listing = state.market[id];
            if (!listing) return no(`${account} is not on the market.`);
            if (listing.listingOwner === as) return no("You put it on the market yourself. Take it off instead.");
            return send({ title: "Buy the account", signer: as, payer: as, key: `${as}'s PASSKEY (asked for: it spends ${listing.price})`, actions: [`${as} → tokens::credit(${MARKET}, ${listing.price})`, `${as} → market::buy(${id})`, `${as} → nft::debit(${id})`], notes: [`The market pays ${listing.listingOwner} and credits the token to ${as}, who accepts it in the same transaction.`, `The buyer receives the account AS IT IS: its manager and its recovery contact are unchanged, so the buyer's first screen names both and offers to change them.`] }, (s) => {
                s.nft[id].holder = as;
                delete s.market[id];
            });
        },
        setRecovery: (as, account, contact) => {
            const refused = ownerOnly(as, account, "change its recovery contact");
            if (refused) return no(refused);
            if (!PEOPLE.includes(contact)) return no(`There is no person named ${contact || "that"}.`);
            return send({ title: "Change the recovery contact", signer: as, payer: as, key: `${as}'s own key (no extra prompt)`, actions: [`${as} → accounts::actAsOwner(${account}, [`, `    ${account} → accounts::setRecovery(${contact})`, `])`], notes: ["A change of recovery contact also cancels a reset that is under way (proposed)."] }, (s) => {
                s.accounts[account].recovery = contact;
                s.accounts[account].pendingRecovery = null;
            });
        },
        startRecovery: (as, account, newOwner) => {
            if (!acct(account)) return no(`There is no account named ${account}.`);
            if (acct(account).recovery !== as) return no(`Only the recovery contact of ${account} can start an owner reset. That is ${acct(account).recovery}.`);
            if (acct(account).pendingRecovery) return no("An owner reset is already under way.");
            if (state.market[acct(account).ownerToken]) return no(`${account} is on the market. An owner reset cannot start while the market holds it.`);
            if (!PEOPLE.includes(newOwner)) return no(`There is no person named ${newOwner || "that"}.`);
            return send({ title: "Start an owner reset", signer: as, payer: as, key: `${as}'s PASSKEY (asked for)`, actions: [`${as} → accounts::startRecovery(${account}, ${newOwner})`], notes: [`Recovery is NOT a second door: the token's holder is the only truth. This only sets pendingRecovery; nothing about who owns or acts as ${account} changes for ${WAIT_DAYS} days.`, `After ${WAIT_DAYS} days: anyone → accounts::finishRecovery(${account}) moves nft ${acct(account).ownerToken} to ${newOwner}.`, `Before that: ${ownerOf(account)} → accounts::cancelRecovery(${account}).`] }, (s) => {
                s.accounts[account].pendingRecovery = { newOwner, by: as, in: `${WAIT_DAYS} days` };
            });
        },
        cancelRecovery: (as, account) => {
            if (!acct(account)) return no(`There is no account named ${account}.`);
            if (ownerOf(account) !== as) return no(`Only the owner of ${account} can cancel an owner reset.`);
            if (!acct(account).pendingRecovery) return no("No owner reset is under way.");
            return send({ title: "Cancel the owner reset", signer: as, payer: as, key: `${as}'s own key (no extra prompt)`, actions: [`${as} → accounts::cancelRecovery(${account})`], notes: ["The owner proved they still hold the account: the reset is dropped, the recovery contact stays as it is."] }, (s) => {
                s.accounts[account].pendingRecovery = null;
            });
        },
        /** After the waiting time. In the mock the time is not waited: the caller says it has passed. */
        finishRecovery: (as, account) => {
            const pending = acct(account)?.pendingRecovery;
            if (!pending) return no("No owner reset is under way.");
            const t = token(account);
            return send({ title: "Finish the owner reset", signer: as, payer: as, key: `${as}'s own key`, actions: [`${as} → accounts::finishRecovery(${account})`], notes: [`Anyone may send it once the ${WAIT_DAYS} days have passed. accounts moves nft ${t.id} from ${t.holder} to ${pending.newOwner}.`] }, (s) => {
                s.nft[t.id].holder = pending.newOwner;
                s.nft[t.id].pendingTo = null;
                s.accounts[account].pendingRecovery = null;
            });
        },
    };
    root.AccountHooks = hooks;
})(typeof window !== "undefined" ? window : globalThis);
