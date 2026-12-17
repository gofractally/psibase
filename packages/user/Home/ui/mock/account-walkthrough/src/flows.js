// THE WALK: the flows and their steps. A step is a PREPARED STATE (built from an empty store through the same hooks
// the screens press: `prep`), the one thing to press there (`press`, words for the mock's own strip), and how the mock
// knows the person did it (`done`, read from the store and from where the screen is). Pressing the real controls on
// the screen moves the walk on; the step list only jumps to a prepared state.
(function (root) {
    "use strict";
    const S = root.AccountHooks;
    const A = "alice-2026", B = "bob-2026", C = "carol-2026", SHOP = "shop-2026";
    const F = S.SHOP_SITE;

    // ---- prepared states, each on top of the one before ----
    const created = () => S.create(A, SHOP);
    const managed = () => (created(), S.setManager(A, SHOP, B));
    const uploaded = () => (managed(), S.upload(B, SHOP, F));
    const deployed = () => (uploaded(), S.deploy(B, SHOP, F.name, F.code, F.site));
    const offered = () => (deployed(), S.offerOwnership(A, SHOP, C, { dropRecovery: true }));
    const accepted = () => (offered(), S.acceptOwnership(C, SHOP));
    const BOBS_KEY = "PUB_K1_6MRyAjQq8ud7hVNYcfnVPJqcVpscN5So8BhtHuGYqET5GDW5CV";
    const TEAM = { kind: "team", members: [{ account: C, weight: 1 }, { account: B, weight: 1 }, { account: A, weight: 1 }, { key: BOBS_KEY, label: "Bob’s laptop key", fingerprint: S.fingerprintOf(BOBS_KEY), weight: 1 }], threshold: 2 };
    const team = () => (accepted(), S.setControl(C, SHOP, TEAM));
    const contact = () => (team(), S.setRecovery(C, SHOP, A));
    const resetting = () => (contact(), S.startRecovery(A, SHOP, A));
    const proposed = () => (contact(), S.deploy(B, SHOP, F.name, F.code, F.site));
    const approved = () => (proposed(), S.approve(C, S.proposals(SHOP)[0].id));
    const listed = () => (deployed(), S.listOnMarket(A, SHOP, 50));
    const unlisted = () => (listed(), S.cancelListing(A, SHOP));
    const relisted = () => (unlisted(), S.listOnMarket(A, SHOP, 50));
    const bought = () => (relisted(), S.buy(C, SHOP));

    const K = root.KeyHooks;
    const profiled = () => (created(), S.setProfile(A, SHOP, { displayName: "Shop 2026", line: "Mugs, posters and tote bags." }));
    const listedInStore = () => (uploaded(), S.listApp(B, SHOP, F.name, "Shopping"));
    const store = (sub, more) => ({ page: "store", ...(sub ? { sub } : {}), ...(more || {}) });
    const home = { page: "home" };
    const page = (sub) => ({ page: "account", account: SHOP, ...(sub ? { sub } : {}) });
    const files = (folder) => ({ page: "files", account: SHOP, ...(folder ? { folder } : {}) });
    const acc = () => S.account(SHOP);
    const lastIs = (title) => S.last()?.title === title;

    const flows = [
        { id: "1", name: "Create an account", goal: () => !!acc() && acc().owner === A && acc().control.manager === A && acc().recovery === A },
        { id: "1b", name: "The Accounts app: Profile · Security · Authority", goal: () => S.profile(SHOP).line === "Mugs, posters and tote bags." && S.last()?.title === "Change the profile" && K.inUse(A) === "r1" && K.log().length === 1 },
        { id: "2", name: "Appoint a manager", goal: () => acc()?.owner === A && acc().control.kind === "one" && acc().control.manager === B },
        { id: "3", name: "The manager deploys", goal: () => acc()?.deployed?.address === `${SHOP}.${S.NETWORK}` && lastIs("Deploy") && S.last().signer === B },
        { id: "3b", name: "List your app in the App Store", goal: () => acc()?.inStore?.name === "Shop" && acc().inStore.category === "Shopping" && !!acc().deployed && lastIs("List the app") && S.last().signer === B && S.last().actions.length === 5 },
        { id: "4", name: "Hand over ownership", goal: () => acc()?.owner === C && !acc().offeredTo && acc().recovery === C && acc().control.manager === B },
        { id: "4b", name: "On the market (side road)", goal: () => acc()?.owner === C && !acc().listing && lastIs("Buy the account") && S.log().filter((t) => t.title === "Put the account on the market").length === 2 },
        { id: "5", name: "Change how it is controlled", goal: () => acc()?.control.kind === "team" && acc().control.threshold === 2 && acc().control.members.length === 4 && acc().control.members.every((m) => m.weight === 1) && acc().control.members.some((m) => m.key && m.label === "Bob’s laptop key") && acc().recovery === A && !acc().pendingRecovery && lastIs("Cancel the owner reset") },
        { id: "5b", name: "A team deploys (2 must approve)", goal: () => !S.proposals(SHOP).length && lastIs("Approve, and it runs") && S.last().signer === C && S.log().some((t) => t.title === "Propose the deploy" && t.signer === B) },
    ];

    const steps = [
        // ---- 1. create ----
        { id: "1.1", flow: "1", title: "Open the account menu", press: "Press “＋ Create a new account” in alice’s menu.", who: A, at: home, panel: "me", prep: () => {}, done: (u) => u.route.page === "new" },
        { id: "1.2", flow: "1", title: "Name it", press: "Type a name (try “Shop  2026” — it is put right as you type), then press “Create account”.", who: A, at: { page: "new" }, prep: () => {}, will: [`${A} → accounts::newAccount(${SHOP})`], done: () => !!acc() },
        { id: "1.3", flow: "1", title: "It is yours", press: "Press “See how it is controlled”.", who: A, at: { page: "new", made: SHOP }, prep: created, done: (u) => u.route.page === "account" },
        { id: "1.4", flow: "1", title: "The account’s page", press: "End of the flow: alice is owner, manager and recovery contact. (Also reached from her menu: “Accounts you own”.)", who: A, at: page(), prep: created, end: true },

        // ---- 1b. the Accounts app: psinet / Accounts, then the account's name and its tabs on the app's own page ----
        { id: "1b.1", flow: "1b", title: "Open Accounts", press: "Press “Open” on Accounts.", who: A, at: home, prep: created, done: (u) => u.route.page === "accounts" },
        { id: "1b.2", flow: "1b", title: "You, and the accounts you own", press: "Press “shop-2026”.", who: A, at: { page: "accounts" }, prep: created, done: (u) => u.route.page === "account" && u.route.account === SHOP },
        { id: "1b.3", flow: "1b", title: "Profile", press: "Type a name and one line, then press “Save”.", who: A, at: { page: "account", account: SHOP, tab: "profile" }, prep: created, will: [`${A} → auth-delg::actAs(${SHOP}, [`, `    ${SHOP} → profiles::setProfile("…", "…")`, `])`], done: () => !!S.profile(SHOP).line },
        { id: "1b.4", flow: "1b", title: "Profile, saved", press: "Press the “Security” tab.", who: A, at: { page: "account", account: SHOP, tab: "profile" }, prep: profiled, done: (u) => u.route.tab === "security" },
        { id: "1b.5", flow: "1b", title: "Security of an account with no sign-in of its own", press: "Press “See Authority”.", who: A, at: { page: "account", account: SHOP, tab: "security" }, prep: profiled, done: (u) => u.route.tab === "authority" },
        { id: "1b.6", flow: "1b", title: "Authority", press: "Owner, Manager, Recovery contact: flows 2, 4 and 5 start here. Now press “‹ Accounts”.", who: A, at: page(), prep: profiled, done: (u) => u.route.page === "accounts" },
        { id: "1b.7", flow: "1b", title: "Back at the list", press: "Press your own account, “alice-2026”, then its “Security” tab.", who: A, at: { page: "accounts" }, prep: profiled, done: (u) => u.route.account === A && u.route.tab === "security" },
        { id: "1b.8", flow: "1b", title: "Your own Security: sign-in and key type", press: "Choose “Standard, passkey-style”, press “Apply”, then “Continue” on the passkey stand-in. (The cards are the key-type mock’s.)", who: A, at: { page: "account", account: A, tab: "security" }, prep: profiled, will: [`${A} → auth-sig::setKey(<the r1 key from the same secret>)`], done: () => K.inUse(A) === "r1" },
        { id: "1b.9", flow: "1b", title: "Saved", press: "End of the flow.", who: A, at: { page: "account", account: A, tab: "security" }, prep: profiled, end: true },

        // ---- 2. appoint a manager ----
        { id: "2.1", flow: "2", title: "From the menu to the account", press: "Press “shop-2026” under “Accounts you own”.", who: A, at: home, panel: "me", prep: created, done: (u) => u.route.page === "account" },
        { id: "2.2", flow: "2", title: "The owner’s view", press: "Press “Change” in the Manager line.", who: A, at: page(), prep: created, done: (u) => u.route.sub === "control" },
        { id: "2.3", flow: "2", title: "Choose the manager", press: "Type “bob-2026”, then press “Save”.", who: A, at: page("control"), prep: created, will: [`${A} → accounts::actAsOwner(${SHOP}, [`, `    ${SHOP} → auth-delg::setManager(${B})`, `])`], done: () => acc().control.manager === B },
        { id: "2.4", flow: "2", title: "Bob manages it, alice still owns it", press: "End of the flow.", who: A, at: page(), prep: managed, end: true },

        // ---- 3. the manager deploys ----
        { id: "3.1", flow: "3", title: "Bob takes the role", press: "Press “shop-2026” under “Roles” in bob’s menu.", who: B, at: home, panel: "me", prep: managed, done: (u) => u.role === SHOP },
        { id: "3.2", flow: "3", title: "Home, as shop-2026", press: "The bar says who bob is acting as. Press “Open” on Files.", who: B, role: SHOP, at: home, prep: managed, done: (u) => u.route.page === "files" },
        { id: "3.3", flow: "3", title: "Upload a folder", press: "Press “Upload folder”. (The mock picks the folder “shop-site” for you: there is no file chooser here.)", who: B, role: SHOP, at: files(), prep: managed, will: F.files.map((f) => `${B} → files::upload(${SHOP}/${F.name}/${f.path})`), done: () => acc().folders.includes(F.name) },
        { id: "3.4", flow: "3", title: "Deploy the folder", press: "Press “Deploy”.", who: B, role: SHOP, at: files(F.name), prep: uploaded, done: (u) => !!u.ask },
        { id: "3.5", flow: "3", title: "Programs asks, on its own page", press: "The window is Home’s; the question and its checks are the program app’s. Press “Allow”. (The passkey was used just now, so Home asks nothing.)", who: B, role: SHOP, at: files(F.name), asking: { kind: "deploy", via: "Files" }, prep: uploaded, will: [`${B} → auth-delg::actAs(${SHOP}, [`, `    ${SHOP} → files::deploy(${SHOP}/${F.name}, code: ${F.code}, site: ${F.site}/)        freshness: 3600 (Files), 60 (setcode)`, `])`], done: () => !!acc().deployed },
        { id: "3.6", flow: "3", title: "Deployed", press: "Press “Open” to see it live.", who: B, role: SHOP, at: files(F.name), prep: deployed, done: (u) => u.route.page === "site" },
        { id: "3.7", flow: "3", title: "Live at its address", press: "End of the flow.", who: B, role: SHOP, at: { page: "site", account: SHOP }, prep: deployed, end: true },
        { id: "3.8", flow: "3", title: "What a manager may not do", press: "Bob’s view of the account’s page: no “Change” for the owner or the recovery contact, and why. Nothing to press.", who: B, role: SHOP, at: page(), prep: deployed, aside: true },

        // ---- 3b. list your app, in the App Store ----
        { id: "3b.1", flow: "3b", title: "The App Store", press: "Press “Open” on App Store, then “List your app” at the foot of its page.", who: B, at: home, prep: uploaded, done: (u) => u.route.sub === "choose" },
        { id: "3b.2", flow: "3b", title: "Which account, which folder", press: "shop-2026 is chosen (bob manages no other). Press “shop-site/”, then “Preview the listing”.", who: B, at: store("choose"), prep: uploaded, done: (u) => u.route.sub === "preview" },
        { id: "3b.3", flow: "3b", title: "The preview, and what is missing", press: "One requirement fails, and says how to put it right. Press “Shopping” under the preview.", who: B, at: store("preview", { account: SHOP, folder: F.name }), prep: uploaded, done: (u) => !!u.form.category },
        { id: "3b.4", flow: "3b", title: "Ready to list", press: "Press “List it”.", who: B, at: store("preview", { account: SHOP, folder: F.name }), form: { category: "Shopping" }, prep: uploaded, done: (u) => !!u.ask },
        { id: "3b.5", flow: "3b", title: "Programs asks, on its own page", press: "Home only routes: the program app asks, with its checks. Press “Allow”.", who: B, at: store("preview", { account: SHOP, folder: F.name }), form: { category: "Shopping" }, asking: { kind: "list", via: "App Store", category: "Shopping" }, prep: uploaded, will: [`${B} → auth-delg::actAs(${SHOP}, [`, `    ${SHOP} → setcode::authCode(${SHOP}, <sha-256 of ${F.code}>, 0, 0)        freshness: 60`, `    ${SHOP} → ipfs::deploy("${F.name}", [${F.code}], site: true)        freshness: 3600`, `    ${SHOP} → app-store::list("/${F.site}", "Shop", "…", "Shopping")        freshness: -1`, `])`], done: () => !!acc().inStore },
        { id: "3b.6", flow: "3b", title: "Listed", press: "End of the flow. “Open” shows it live; “Update listing” is for next time.", who: B, at: store("app", { account: SHOP }), prep: listedInStore, end: true },
        { id: "3b.7", flow: "3b", title: "Or: the passkey was used 10 minutes ago", press: "Press “Allow”. Then, just before it is sent, Home’s only part: “Confirm it’s you”. Press “Use passkey”.", who: B, at: store("preview", { account: SHOP, folder: F.name }), form: { category: "Shopping" }, age: 600, asking: { kind: "list", via: "App Store", category: "Shopping" }, prep: uploaded, aside: true, will: [`strictest freshness of the three: 60 s · passkey last used 10 min ago → Home asks, once`], done: () => !!acc().inStore },
        { id: "3b.8", flow: "3b", title: "Or: the program fails a check", press: "“Allow” cannot be pressed, and the words say what to do. Press “Don’t allow”: nothing is sent.", who: B, at: store("preview", { account: SHOP, folder: F.name }), form: { category: "Shopping" }, bad: true, asking: { kind: "list", via: "App Store", category: "Shopping" }, prep: uploaded, aside: true, done: (u) => !u.ask },
        { id: "3b.9", flow: "3b", title: "Later: an update of the listing only", press: "The program is the same, so nobody asks anything, even 10 minutes after the passkey. Press “Update listing”.", who: B, at: store("preview", { account: SHOP, folder: F.name }), form: { category: "Tools" }, age: 600, prep: listedInStore, aside: true, will: [`${B} → auth-delg::actAs(${SHOP}, [`, `    ${SHOP} → ipfs::deploy("${F.name}", [${F.code}], site: true)        freshness: 3600`, `    ${SHOP} → app-store::list("/${F.site}", "Shop", "…", "Tools")        freshness: -1`, `])`], done: () => acc().inStore?.category === "Tools" },

        // ---- 4. hand over ----
        { id: "4.1", flow: "4", title: "The owner’s view", press: "Press “Hand over” in the Owner line.", who: A, at: page(), prep: deployed, done: (u) => u.route.sub === "handover" },
        { id: "4.2", flow: "4", title: "To whom, and what goes with it", press: "Type “carol-2026”, then press “Continue”.", who: A, at: page("handover"), prep: deployed, done: (u) => u.route.sub === "confirm" },
        { id: "4.3", flow: "4", title: "Stop and read", press: "Press “Hand over with passkey”, then “Continue” on the passkey stand-in.", who: A, at: page("confirm"), form: { to: C, drop: true }, prep: deployed, will: [`${A} → accounts::actAsOwner(${SHOP}, [`, `    ${SHOP} → accounts::setRecovery(${C})`, `])`, `${A} → nft::credit(1041, ${C})`], done: () => acc().offeredTo === C },
        { id: "4.4", flow: "4", title: "Waiting for carol", press: "Alice still owns it, and could “Take it back”. Now switch to carol: press “carol” after “You are” in the mock’s strip.", who: A, at: page(), prep: offered, done: (u) => u.person === C },
        { id: "4.5", flow: "4", title: "Carol is asked", press: "Press “Accept”.", who: C, at: home, prep: offered, will: [`${C} → nft::debit(1041)`], done: () => acc().owner === C },
        { id: "4.6", flow: "4", title: "Carol owns it", press: "End of the flow. Bob still manages it; carol can change that.", who: C, at: page(), prep: accepted, end: true },
        { id: "4.7", flow: "4", title: "Or: alice takes it back", press: "Press “Take it back”.", who: A, at: page(), prep: offered, aside: true, will: [`${A} → nft::uncredit(1041)`, `${A} → accounts::actAsOwner(${SHOP}, [`, `    ${SHOP} → accounts::setRecovery(${A})`, `])`], done: () => lastIs("Take the offer back") },

        // ---- 4b. the market ----
        { id: "4b.1", flow: "4b", title: "Instead of naming someone", press: "Press “Offer it on the market instead”.", who: A, at: page("handover"), prep: deployed, done: (u) => u.route.sub === "market" },
        { id: "4b.2", flow: "4b", title: "What listing means", press: "Press “Put it on the market”, then “Continue” on the passkey stand-in.", who: A, at: page("market"), prep: deployed, will: [`${A} → nft::credit(1041, market)`, `${A} → market::list(1041, 50 PSI)`], done: () => !!acc().listing },
        { id: "4b.3", flow: "4b", title: "Listed: the market holds it", press: "Press “Take it off the market”.", who: A, at: page(), prep: listed, will: [`${A} → market::cancel(1041)`], done: () => lastIs("Take it off the market") },
        { id: "4b.4", flow: "4b", title: "Back with alice — list it again", press: "Press “Hand over”, “Offer it on the market instead”, “Put it on the market”, “Continue”.", who: A, at: page(), prep: unlisted, will: [`${A} → nft::credit(1041, market)`, `${A} → market::list(1041, 50 PSI)`], done: () => !!acc().listing },
        { id: "4b.5", flow: "4b", title: "Listed again", press: "Switch to carol: press “carol” after “You are” in the mock’s strip. (She arrives from the market’s list, which is not built.)", who: A, at: page(), prep: relisted, done: (u) => u.person === C },
        { id: "4b.6", flow: "4b", title: "Carol looks at the listing", press: "Press “Buy for 50 PSI”, then “Continue” on the passkey stand-in.", who: C, at: page(), prep: relisted, will: [`${C} → tokens::credit(market, 50 PSI)`, `${C} → market::buy(1041)`, `${C} → nft::debit(1041)`], done: () => acc().owner === C },
        { id: "4b.7", flow: "4b", title: "The buyer’s first screen", press: "End of the side road: it came as it was, and the page says who manages it and who could ask to take it over.", who: C, at: page(), prep: bought, end: true },

        // ---- 5. control ----
        { id: "5.1", flow: "5", title: "The owner’s view (carol now)", press: "Press “Change” in the Manager line.", who: C, at: page(), prep: accepted, done: (u) => u.route.sub === "control" },
        { id: "5.2", flow: "5", title: "One manager, a team, or only the owner", press: "Press “A team”: add bob-2026, alice-2026 and a pasted key, set 2 to approve, “Save”. “Advanced” has weights.", who: C, at: page("control"), prep: accepted, will: [`${C} → accounts::actAsOwner(${SHOP}, [`, `    ${SHOP} → accounts::setAuthServ(auth-multi)`, `    ${SHOP} → auth-multi::setRecord({ members: [ { ${C}, 1 }, { ${B}, 1 }, { ${A}, 1 }, { key …, 1 } ], threshold: 2 })`, `])`], done: () => acc().control.kind === "team" },
        { id: "5.3", flow: "5", title: "A team manages it", press: "Press “Change” in the Recovery contact line.", who: C, at: page(), prep: team, done: (u) => u.route.sub === "recovery" },
        { id: "5.4", flow: "5", title: "The recovery contact", press: "Type “alice-2026”, then press “Save”.", who: C, at: page("recovery"), prep: team, will: [`${C} → accounts::actAsOwner(${SHOP}, [`, `    ${SHOP} → accounts::setRecovery(${A})`, `])`], done: () => acc().recovery === A },
        { id: "5.5", flow: "5", title: "Saved", press: "Now see a reset: switch to alice (press “alice” after “You are”).", who: C, at: page(), prep: contact, done: (u) => u.person === A },
        { id: "5.6", flow: "5", title: "Alice, the recovery contact", press: "Press “Start an owner reset”.", who: A, at: page(), prep: contact, done: (u) => u.route.sub === "reset" },
        { id: "5.7", flow: "5", title: "Starting a reset", press: "Press “Start the 7-day wait”, then “Continue” on the passkey stand-in.", who: A, at: page("reset"), prep: contact, will: [`${A} → accounts::startRecovery(${SHOP}, ${A})`], done: () => !!acc().pendingRecovery },
        { id: "5.8", flow: "5", title: "The wait has begun", press: "Nothing has changed yet. Switch to carol (press “carol” after “You are”).", who: A, at: page(), prep: resetting, done: (u) => u.person === C },
        { id: "5.9", flow: "5", title: "The owner is told at once", press: "Press “Cancel the reset”.", who: C, at: home, prep: resetting, will: [`${C} → accounts::cancelRecovery(${SHOP})`], done: () => !acc().pendingRecovery },
        { id: "5.10", flow: "5", title: "Cancelled", press: "End of the flow.", who: C, at: page(), prep: () => (resetting(), S.cancelRecovery(C, SHOP)), end: true },

        // ---- 5b. a team deploys ----
        { id: "5b.1", flow: "5b", title: "Bob, one of the team, deploys", press: "Press “Deploy again”, then “Allow” on the program app’s page (it says that it waits for the team).", who: B, role: SHOP, at: files(F.name), prep: contact, will: [`${B} → auth-multi::propose(${SHOP}, [`, `    ${SHOP} → files::deploy(${SHOP}/${F.name}, code: ${F.code}, site: ${F.site}/)`, `])`], done: () => S.proposals(SHOP).length === 1 },
        { id: "5b.2", flow: "5b", title: "Waiting for 1 more approval", press: "Nothing has changed yet. Switch to carol (press “carol” after “You are”).", who: B, role: SHOP, at: files(F.name), prep: proposed, done: (u) => u.person === C },
        { id: "5b.3", flow: "5b", title: "Carol is asked", press: "Press “Approve”.", who: C, at: home, prep: proposed, will: [`${C} → auth-multi::approve(${SHOP}, 1)`, `    ⤷ runs: ${SHOP} → files::deploy(…)`], done: () => lastIs("Approve, and it runs") },
        { id: "5b.4", flow: "5b", title: "It went through", press: "End of the flow.", who: C, at: page(), prep: approved, end: true },
    ];

    root.Walk = { flows, steps, A, B, C, SHOP };
})(typeof window !== "undefined" ? window : globalThis);
