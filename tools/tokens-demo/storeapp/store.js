// A demo of the two ways an app is paid through the token wallet
// (packages/user/Tokens/README.md, "Payment requests"):
//
//   1. One payment: the app sends the visitor to the wallet's /invoice
//      page. The wallet shows who is paid, how much and what for; the
//      visitor pays or declines there and comes back.
//   2. Without asking each time: the app sends the visitor to the wallet's
//      /permission-request page once. After the visitor allows it there,
//      the app calls the wallet plugin's `standing.pay`, and the plugin
//      makes the payment if it is within what was allowed.
//
// The app is whatever account this page is served from, and is the one
// that is paid. Nothing here is trusted by the wallet: it reads the
// request from the address and decides for itself what to show.
import { getSupervisor, siblingUrl } from "/common/common-lib.js";

const COFFEE = { price: "1.25", name: "a coffee" };
const CRATE = { price: "25.00", name: "a crate of coffee" };
const ASKED = { each: "2.00", total: "10.00", days: 30 };

const supervisor = getSupervisor();
/** This app's account: the first label of the host it is served from. */
const me = window.location.hostname.split(".")[0];
const $ = (id) => document.getElementById(id);
const said = (e) => String(e?.message ?? e);

const call = (service, plugin, intf, method, params = []) =>
    supervisor.functionCall({ service, plugin, intf, method, params });
const wallet = (intf, method, params) =>
    call("tokens", "plugin", intf, method, params);
/** A page of the wallet, with what is asked in its address. */
const walletPage = (path, asked) =>
    siblingUrl(null, "tokens", `${path}?${new URLSearchParams(asked)}`);
/** Where the wallet sends the visitor back to: this site, saying why. */
const backHere = (why) =>
    `${window.location.origin}/?${new URLSearchParams(why)}`;

const note = (text, bad = false) => {
    $("note").textContent = text;
    $("note").classList.toggle("bad", bad);
    $("note").hidden = false;
};
const log = (text) => {
    $("log").querySelector(".empty")?.remove();
    const line = document.createElement("li");
    line.textContent = `${new Date().toLocaleTimeString()}: ${text}`;
    $("log").prepend(line);
};
const show = (id, shown) => ($(id).hidden = !shown);

let user;
let token;
/** What the token is called: the wallet's word for it (`label`). */
let unit = "";

/** Asks the wallet what this store may take, and shows the buttons for it. */
const showStanding = async () => {
    let mine;
    try {
        mine = await wallet("standing", "mine", [token.id]);
    } catch (e) {
        $("standing").textContent = `Your wallet could not be asked: ${said(e)}`;
        return;
    }
    $("standing").textContent = mine
        ? `You let this store take up to ${mine.each} ${unit} in one payment and ${mine.total} in any ${mine.days} days. It has taken ${mine.taken}, and ${mine.left} is left for now.`
        : "This store asks you at your wallet each time. You can let it take small payments without sending you there.";
    show("quick", !!mine);
    show("quick-large", !!mine);
    show("give-up", !!mine);
    show("ask", !mine);
};

/** Takes a payment within the permission; the wallet is not opened. */
const buyNow = (item) => async (event) => {
    event.target.disabled = true;
    try {
        // The fourth argument is who this page shows as signed in: the
        // wallet refuses if the app is somebody else's by now.
        await wallet("standing", "pay", [token.id, item.price, item.name, user]);
        note(`Paid ${item.price} ${unit} for ${item.name}. Your wallet was not opened.`);
        log(`Bought ${item.name} for ${item.price} ${unit}, without the wallet's page.`);
    } catch (e) {
        note(`Not paid. Your wallet says: ${said(e)}`, true);
        log(`${item.name} was not bought: ${said(e)}`);
    }
    event.target.disabled = false;
    await showStanding();
};

/** What the wallet put in the address when it sent the visitor back. */
const readReturn = () => {
    const back = new URLSearchParams(window.location.search);
    const status = back.get("status");
    if (!status) return;
    const what = back.get("for") ?? "your order";
    if (back.get("kind") === "permission") {
        if (status === "allowed") {
            note("You let this store take payments. Try Buy now.");
            log("The wallet says you allowed payments without asking.");
        } else {
            note("You did not let this store take payments. It goes on asking you each time.");
            log("The wallet says you declined to allow payments without asking.");
        }
    } else if (status === "paid") {
        note(`Your wallet says you paid for ${what}. A real store looks at the chain before it hands anything over.`);
        log(`The wallet says you paid for ${what}.`);
    } else {
        note(`You declined to pay for ${what}.`);
        log(`The wallet says you declined to pay for ${what}.`);
    }
    window.history.replaceState(null, "", "/");
};

const start = async () => {
    $("wallet").href = siblingUrl(null, "tokens", "/");
    user = await call("host", "accounts", "api", "getCurrentUser");
    if (!user) {
        $("who").textContent = "Not signed in";
        note("Sign in to buy anything.");
        const link = document.createElement("a");
        link.href = siblingUrl(
            null,
            "supervisor",
            `/sign-in.html?${new URLSearchParams({ app: me, path: "/" })}`,
        );
        link.textContent = " Sign in";
        $("note").append(link);
        return;
    }
    $("who").textContent = `Signed in as ${user}`;
    // The token this store is paid in, by its number: the file store.sh
    // put in this site.
    const paidIn = await fetch("/token.json").then((r) => (r.ok ? r.json() : null)).catch(() => null);
    token = paidIn ? await wallet("queries", "token", [paidIn.token]) : null;
    if (!token) {
        note("This store names no token of this network to pay with.", true);
        return;
    }
    unit = token.label;
    for (const el of document.querySelectorAll(".unit")) el.textContent = unit;
    readReturn();

    $("buy-invoice").disabled = false;
    $("buy-invoice").onclick = () => {
        const order = `order ${1000 + Math.floor(Math.random() * 9000)}`;
        window.location.assign(
            walletPage("/invoice", {
                to: me,
                token: String(token.id),
                amount: COFFEE.price,
                memo: `Coffee, ${order}`,
                return: backHere({ kind: "invoice", for: order }),
            }),
        );
    };
    $("ask").onclick = () =>
        window.location.assign(
            walletPage("/permission-request", {
                app: me,
                token: String(token.id),
                each: ASKED.each,
                total: ASKED.total,
                days: String(ASKED.days),
                user,
                return: backHere({ kind: "permission" }),
            }),
        );
    $("buy-now").onclick = buyNow(COFFEE);
    $("buy-large").onclick = buyNow(CRATE);
    $("give-up").onclick = async () => {
        await wallet("standing", "giveUp", [token.id]).catch((e) =>
            note(`Could not give it up: ${said(e)}`, true),
        );
        log("Gave up the permission to take payments.");
        await showStanding();
    };
    await showStanding();
};

start().catch((e) => note(`This page could not start: ${said(e)}`, true));
