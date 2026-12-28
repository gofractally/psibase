// THE LOG OF WHAT THIS BROWSER SENT (src/host/signed-log.ts, signed-rows.ts, signed-reader.ts; ../../SIGNED-LOG.md),
// walked on a node: Chromium with a virtual passkey, one visitor, one window size.
//
//   1. A signs up by passkey on the way to the wallet. EVERY transaction the browser pushes, from the first page on,
//      is heard where it leaves the browser (the POST to /push_transaction): its bytes, the document that sent it and
//      the node's answer. THE SIGN-UP LANDS IN HOME, and the tab then goes on to the wallet's own page: before it
//      does, this program waits, for a state and not a time, until Home says whether a welcome applies to the
//      arrival (the invite's record has answered by then, and a welcome that waits is kept). The step's line says
//      what Home held then: a welcome that waits, or none. Nothing is held of it; step 15 meets it.
//   2. A sends 1.5 psi from a page of the wallet (the wallet's client plugin, `send`): one transaction.
//   3. THE DECIDING STEP. The log, read in the supervisor's own frame, has that transaction:
//        - the row's id is the id THE NODE answered, and the SHA-256 this program takes of the transaction's bytes as
//          they left the browser (a reader of its own, not the supervisor's);
//        - the row holds those bytes, byte for byte;
//        - it says what was sent (the sender, the service, the method), for which app, by which path, to which
//          address, and when (between the press and the answer, by this program's clock);
//        - its answer is the node's: the level, the outcome, the block's number and the block's id; its state is
//          "in-block" (or "final");
//        - THE ANSWER'S TRACE is as src/host/answers.ts reads it (a plugin is handed what its own actions answered):
//          at its top stands ONE action trace that is nobody's call of `transact`, and what that one returned is hex
//          text (the packed list of what each action of the transaction returned). The line says the counts.
//   4. PROVEN TO THE SENDER (gofractally/psibase#3278). The node's answer carries its proof that the block holds the
//      transaction. THIS PROGRAM'S OWN READER of that proof (proof-reader.mjs beside this file: Node's SHA-256 and
//      the rule as the vector file states it, nothing of the supervisor's) comes to the block the node named, from
//      the id this program took of the bytes; and the row says PROVEN in that block. What is proven is the sender's
//      own assurance that the block of that id holds the transaction; that the block is final stays the node's word.
//   5. A PROOF CHANGED ON THE WAY. A second transfer, and this program changes ONE BIT of the proof in the node's
//      answer before the browser has it (a route, for the length of this step only; the line says which byte). The
//      row says the proof DID NOT HOLD and at which step, says nothing proven, and keeps the node's word beside it.
//      (A question the browser puts to the node for the proof while this step looks is not let through, and is
//      counted: asked again, the node would give the proof as it is, and the row would rightly say proven.)
//   6. EVERY push heard since the first page, whoever sent it: one sent by a document of the supervisor's origin has
//      a row with the node's id. One that a page of another origin sent by itself has none, and is SAID. A sign-up has
//      two such: the invite's own page sends the transaction that makes the account (signed with the invite's key)
//      and THE NEW ACCOUNT'S FIRST TRANSACTION, which takes the invite's gift and which the vault signed with the
//      account's own key (the invite service's own page, its accept.ts). That second one is the person's and is not in the
//      log: ../../SIGNED-LOG.md, "Not built".
//   7. A push the node refuses is a row too: its state is "not-in" and it keeps the node's words. (Asked of the node
//      with a transfer of more than the account holds. If the wallet's plugin refuses before anything is sent, the
//      step says so and holds only that nothing was sent and no row was written.) Of the refusal's own trace the line
//      SAYS the same counts as step 3's; nothing is held of them.
//   8. THE LOG OUTLIVES THE PAGE: read from a new tab, after the first is closed, it has the same rows.
//   9. WHAT IS PROVEN OUTLIVES IT TOO: in the new tab the transfer's row says proven in the same block, checked at the
//      same time. It is read from the store; nothing was in the new document's memory.
//  10. ON THE WIRE (gofractally/psibase#3278). The browser asks the node ITSELF for the proof, by `POST /tx_proof`:
//      once a push's answer is folded, and when a new document first knows who is signed in (src/host/
//      signed-proofs.ts). THIS PROGRAM ONLY LISTENS: the browser's own events of a request, of its answer and of its
//      failure, and nothing is routed for it. For every request to /tx_proof since the first page a line says the
//      method, the body's length and which form of the question that length is, the content type, whether an
//      `Authorization` header was there (yes or no, NEVER what it holds: it is the session's token), the status,
//      and the answer's length (this program's reader reads a proof, not the packed answer: which answer it was is
//      not read), and whether the request left the browser before or after the node's answer to the push of the
//      transaction it names (SAID of each request, NOT HELD: see "not covered" below). And whether the browser's
//      events show the browser's own question before a request to another origin (OPTIONS), or do not. HELD: the
//      transfer's row comes to say that its block is FINAL, which only the node's answer to such a question says;
//      and a question about the transfer was answered 200 before the row first said so.
//  11. NO APP READS IT WITHOUT LEAVE. The wallet's own page asks (`clientPlugin().signedLog`) and is refused,
//      "no-leave", and nobody is asked anything (a page at its own address is not carried by Home, and only Home
//      asks). Another account's log is refused as "another-account".
//  12. WITH LEAVE the same call gives the rows: the transfer, with the node's id, its state and its block, and the
//      bytes only when one row is asked for. Taken back, the call is refused again.
//      THE LEAVE IS WRITTEN BY THIS PROGRAM, in the supervisor's own frame (`signedLog.setReader`, which no page of an
//      app can reach), STANDING IN FOR HOME'S SWITCH: Home asks, and shows a switch, only for an app it carries, and
//      this page is at its own address. Steps 14 and 16 press Home's own question and Home's own switch.
//  13. WITH LEAVE, THE APP IS TOLD WHAT IS PROVEN AND NEVER THE PROOF. The transfer's row says proven in the node's
//      block. And EVERY member of what the page was given, at every depth, in the list and in the one row with its
//      bytes, is looked through IN THE PAGE for the proof the node sent: the header, `proofHash`, the path and each
//      item of what was billed (16 bytes and more), as hex in either case, as bytes, as a list of numbers or as a
//      string of characters; and for anything as long as the packed proof. The search is first seen to find each of
//      those forms where this program puts them.
//  14. AN APP SHOWN INSIDE HOME, AND HOME'S QUESTION. Activity's own address takes the tab to Home (an app is used in
//      Home). HOW ACTIVITY COMES INTO HOME THERE IS ONE OF TWO, by where the chain says its account stands, and the
//      step's line says which it met; NEITHER IS HELD AS THE RIGHT ONE. Home frames Activity's page at once (a page
//      of the network's own); or Home frames nothing and says in its own line that the account is not on the
//      person's Home, and the app is added as a person adds one: its account's name typed under "Add an app", that
//      row's "Add", then its icon on the home screen. Activity then reads the log. It has no line
//      yet, so HOME ASKS THE PERSON, in its own frame and its own words ("Let @activity see your activity?"), and
//      says where the switch is (Home / Settings / Apps). "Not now" is pressed, once Home draws its two answers whole
//      (it takes neither before). Activity then says it has not been given leave, and shows nothing of the log.
//  15. HOME'S FIRST PAGE, BEFORE SETTINGS (gofractally/psibase#3293). Home may hold a WELCOME for a new account that
//      waits for the next time the person is at Home's own first page: it waits where the account was on its way
//      somewhere when it signed up, as this one was (to the wallet). Step 1 left Home only once Home had decided it,
//      so this step meets the same in every run: the welcome that waits, on a chain whose sign-up gives one (where
//      Home held none, step 1's line said so, and this step's says "no welcome waited"). While one waits, a press on
//      "Settings" shows the welcome's first page and not Settings: that is the issue named, and Home's to mend
//      (mended there, the welcome still waits, and this step goes through it all the same). So the walk does here
//      what a person in that state does: the bar's network button, then "Home". There it waits for one of two states
//      of Home, never for a time: the landing page, or a step of the welcome in front. A step in front is answered
//      by its own page's answer that skips it ("Not now"), each pressed by the rules of a press, until the landing
//      page stands. The step's line says which it was: "a welcome had waited: N steps skipped" or "no welcome
//      waited". HELD: that the landing page stands at the end, and nothing else of the welcome.
//  16. THE SWITCH, WHERE THE QUESTION SAID IT IS. Home's account menu, "Settings", "Apps": Activity's switch "Can see
//      your activity" is off; pressed, it is on. By Home's bar (the network button, and Activity's row among the open
//      apps) Activity is in front again and lists what was sent: the transfer, by what a person reads of it (the
//      service and the method, the block). Where its page still says it has no leave (it
//      reads again when its tab is shown again, or by a press), its own "Ask me again" is pressed, and the step's
//      line says so. OF WHAT IS PROVEN ACTIVITY'S PAGE SHOWS NOTHING YET (its rows say the node's word): nothing is
//      held of it here.
//  17. Signed out, the log is not read (a page with nobody signed in is refused), and it is still there: the rows are
//      the person's own and are kept.
//
// A PRESS IN HOME (steps 14 to 16) is made where the thing is drawn, once it is at rest, by the rules Home's own
// walks press by (packages/system/MultiAuth/ui/e2e/press.mjs); a thing that is not in the window, or has something
// drawn over it, fails the step.
//
// A STEP WHOSE LABEL ENDS "(NOT RUN (written by reading))" (14 and 16) is written from Home's source as it stands and
// has been run on no chain.
//
// NOT COVERED HERE (unit tests hold them; ../../SIGNED-LOG.md says what each is):
//   - THE ROW OF A TRANSACTION THAT AN APP SHOWN INSIDE HOME SENT (the row names that app, and Home as the page that
//     showed it, not Home as the app): no step here has such an app send one. Given what the signer says the
//     transaction is for, the note and the row are held by signed-push.test.ts ("A PAGE SHOWN INSIDE HOME") and
//     signed-log.test.ts ("a push for an app shown inside Home"). THE WHOLE WAY ON A NODE (a page Home shows sends a
//     transaction, and its row says so) is held by neither of the two, and by no step here;
//   - of the question Home puts: "Allow", a question closed with nothing pressed, an answer pressed too soon, and its
//     one-a-minute bound; of the switch: a press that comes too soon, and the switch turned off again
//     (signed-ask.test.ts, frame-signed-ask.test.ts, and Home's own walks). Steps 14 and 16 press "Not now" once and
//     the switch once;
//   - THE WELCOME ITSELF (which pages it has, what each asks, when it waits and when it is over): Home's to test
//     (packages/user/Home/ui/e2e/home.mjs). Step 15 goes to Home's first page, and skips a welcome that waited for
//     it, only because of gofractally/psibase#3293 (while a welcome waits, "Settings" shows the welcome): it holds
//     that the landing page stands afterwards and nothing else. That "Settings" opens Settings while a welcome
//     waits is NOT walked here, and neither is the browser's own Back out of Settings: step 16 comes back to
//     Activity by Home's bar, since Back from Settings ends at the first page step 15 went to;
//   - what the Activity app shows of a row that is proven (packages/user/Activity): its page shows the node's word;
//   - WHICH ANSWER a node gave to the browser's question (`proof`, `unchanged` and the others), and a fork
//     (signed-proofs.test.ts, signed-kept-replies.test.ts): step 10 hears the question and the answer's status and
//     length, and reads of the row that the node has said final;
//   - THAT NO QUESTION LEAVES BEFORE THE NODE HAS ANSWERED THE PUSH of the transaction it names: step 10 says it of
//     each request and holds nothing of it. It is no promise of the page: a note with no answer is folded too, its
//     row says "sent", and such a row is asked about by its id alone (src/host/signed-rows.ts `foldNoted`,
//     src/host/signed-proofs.ts `requestFor`). And in this walk it does not come out otherwise: a plugin's push is a
//     request its sender waits in (src/plugin/plugin-host.ts), so nothing that sender folds can ask in between;
//   - every other way a proof is refused, and a header that is not exactly its own packing (inclusion-proof.test.ts,
//     signed-proof.test.ts): step 5 changes one bit of the path;
//   - a page that ends between the note and the answer, a store that refuses the note, more notes than are kept
//     (signed-log.test.ts);
//   - Safari and Firefox: this walk is Chromium's;
//   - the sign-in pages' own pushes (a key added or replaced, an owner's transaction), each noted by the same call.
//
// THE CHAIN is any that bills and whose sign-up is open with the development sign-in, with the wallet installed:
// tools/page-load/boot-chain.sh boots one. AND THE ACTIVITY PACKAGE, which is in no default set yet:
// `psibase install Activity` on that chain. Its certificate is the developer CA's, which the system trusts, and so
// the browser does. NODE DOES NOT, and step 5 sends a push on to the node FROM THIS PROGRAM (Playwright's
// `route.fetch` is Node's own request, not the browser's): so NODE_EXTRA_CA_CERTS names that CA's certificate, as for
// the other walks that ask the node themselves (signin-lib.mjs). This program asks the node once from Node before it
// starts anything; where Node does not trust the node's certificate it says so in one line and does not start.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//   [SHOTS=<dir>] [PSIBASE_CA=<a CA's directory>] [LAST_STEP=<n>] [REPLIES=<dir>]
//       node signed-log.mjs <https-port> [name]
//
// A CHAIN WHOSE CERTIFICATE IS OF A CA THAT IS IN NO KEYCHAIN (one made for a run; a chain made by the admin page's
// Create, packages/local/XAdmin/ui/e2e/production-walk.mjs): PSIBASE_CA names that CA's DIRECTORY (the one that holds
// ca.pem), as it does for every tool here. The node's own certificate is then asked of the node and checked against
// that CA by Node's TLS, and this headless browser alone is told that certificate's public key, and that every name
// under the network's is this machine (as packages/user/Home/ui/e2e/lib.mjs does). NODE_EXTRA_CA_CERTS names that
// CA's ca.pem all the same: it is for this program's own requests.
//
// LAST_STEP=<n>: the walk ends after its step n has passed, as it ends after its last, and says in a line that every
// step after it was NOT RUN. For a chain that cannot have what the later steps need (13: one without the Activity
// package, which a chain made by Create cannot be given). No step is left out in between.
//
// REPLIES=<dir>: the node's answer to the transfer's push (step 3) and to the refused push (step 7) are written there,
// each whole, as push-reply-applied.json and push-reply-refused.json (the JSON as this program read it; never over a
// file that is there). They are what a test of src/host/answers.ts stands on: THIS PROGRAM DOES NOT RUN THAT FILE
// (plain Node cannot load it: the sources of the packing library under it are written for the bundler) and does not
// unpack the list the root returned. It says how the trace is shaped, and holds of the transfer's what is said above.
//
// WHAT THE NODE REFUSED, IN A FAILED STEP'S LINES: every answer of 400 or more, heard since that step began, to a
// request for /login, /push_transaction, /common/tapos/head or /tx_proof: the method, the host and the path, the
// status and the first 200 characters of the answer (a refusal's words). Never a header of either, and never an
// answer under 400 (a sign-in's is the session's token).
//
// (with signup-steps.mjs beside it: the way through a sign-up is that file's; and proof-reader.mjs: this program's own
// reader of a proof, held to doc/consensus/vectors/inclusion-proof.json by `node --test proof-reader.test.mjs`).
// Every step prints "ok" or "FAIL"; the first failure ends the run with what the pages said and "N passed, M failed".
// NOTHING ENDS THIS PROGRAM WITHOUT A LINE: what fails inside a route of this program's (step 5) is that step's FAIL,
// and a rejection that nobody awaited is said in a line of its own and counted as a failure.
import { createHash } from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import tls from "node:tls";
import { menuDrawnForGood, press, reds } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { blockOf, changedMember, lookFor, packedLength, planted, soughtOf } from "./proof-reader.mjs";
import { carryOn } from "./signup-steps.mjs";
import { kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";

const port = process.argv[2];
const host = process.env.PSIBASE_HOST;
if (!/^\d+$/.test(port ?? "") || !host) {
    console.error("usage: PSIBASE_HOST=<host> node signed-log.mjs <https-port> [name]   (the chain to test against; there are no defaults)");
    process.exit(2);
}
/** The step the walk ends after (LAST_STEP); undefined: its last. */
const lastStep = process.env.LAST_STEP === undefined ? undefined : Number(process.env.LAST_STEP);
if (lastStep !== undefined && !(Number.isInteger(lastStep) && lastStep >= 1)) {
    console.error(`signed-log.mjs: LAST_STEP is ${JSON.stringify(process.env.LAST_STEP)}: it is the number of the step the walk ends after, 1 or more. Nothing was started.`);
    process.exit(2);
}
// NOTHING ENDS THIS PROGRAM WITHOUT A LINE. A rejection that nobody awaited (Playwright calls a route's handler and
// nobody hears what becomes of it) is said in a line of its own and counted as a failure. ONLY THE FIRST LINE of what
// such a thing says is printed: under it Playwright's "Call log" repeats the request's headers, the session's token
// among them.
const firstLine = (e) => String(e?.message ?? e).split("\n")[0].slice(0, 300);
let stray = 0;
process.on("unhandledRejection", (e) => {
    stray += 1;
    console.log(`FAIL a rejection that nobody awaited — ${firstLine(e)}`);
});
const { chromium } = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const A = process.argv[3] ?? readableName("log1");
console.log(`names: A = ${kindOf(A)}`);
const root = `${host}:${port}`;
const WALLET = "tokens";
const origin = (app) => `https://${app}.${root}`;
// THIS PROGRAM'S OWN REQUEST TO THE NODE, made once before anything is started. Step 5 makes one like it (the header
// says why), and a run that Node's own trust would end there does not start. Any answer will do: what is asked about
// is the connection.
const unanswered = await new Promise((done) => {
    const request = https.get(`${origin("transact")}/common/chainid`, { agent: false, timeout: 10000 }, (answer) => {
        answer.resume();
        done(undefined);
    });
    request.on("timeout", () => request.destroy(new Error("no answer in 10 s")));
    request.on("error", done);
});
if (unanswered) {
    const why = unanswered.code ?? firstLine(unanswered);
    const named = process.env.NODE_EXTRA_CA_CERTS ? "NODE_EXTRA_CA_CERTS is set, and Node still does not trust" : "NODE_EXTRA_CA_CERTS is not set, and Node does not trust";
    console.error(
        /CERT|LEAF_SIGNATURE/.test(String(unanswered.code ?? ""))
            ? `signed-log.mjs: ${named} the certificate of ${origin("transact")} (${why}): name the ca.pem of the CA that signed it (step 5 sends a push on to the node from this program). Nothing was started.`
            : `signed-log.mjs: this program's own request to ${origin("transact")} was not answered (${why}). Nothing was started.`,
    );
    process.exit(2);
}
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
// A NODE WHOSE CERTIFICATE IS OF A CA THAT IS IN NO KEYCHAIN (PSIBASE_CA: that CA's directory; the header says more).
// The node's own certificate is asked of the node and CHECKED AGAINST THAT CA here (Node's TLS: a certificate the CA
// did not sign ends the run before a browser is started); the browser is then told that certificate's public key,
// and that every name under the network's is this machine and no other name is anywhere.
const pinned = async () => {
    const dir = process.env.PSIBASE_CA;
    if (!dir) return [];
    const ca = path.join(dir, "ca.pem");
    if (!fs.existsSync(ca) || !fs.statSync(ca).isFile()) throw new Error(`PSIBASE_CA is ${dir}, and there is no certificate at ${ca}: PSIBASE_CA names the DIRECTORY of the certificate authority (the one that holds ca.pem), not a file`);
    const der = await new Promise((resolve, reject) => {
        const socket = tls.connect({ host: "127.0.0.1", port: Number(port), servername: `supervisor.${host}`, ca: fs.readFileSync(ca) }, () => {
            const key = socket.getPeerX509Certificate().publicKey.export({ type: "spki", format: "der" });
            socket.end();
            resolve(key);
        });
        socket.on("error", (e) => reject(new Error(`the node's certificate is not of the CA ${ca} for supervisor.${host}: ${e.message}`)));
    });
    return [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, `--host-resolver-rules=MAP ${host} 127.0.0.1, MAP *.${host} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`];
};
const pins = await pinned().catch((e) => {
    console.error(`signed-log.mjs: ${firstLine(e)}. Nothing was started.`);
    process.exit(2);
});
const browser = await chromium.launch({ executablePath: exe, headless: true, args: ["--disable-features=LocalNetworkAccessChecks", ...pins] });
const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
let page = await context.newPage();

// ------------------------------------------------------------------ ears
const log = [];
const at = () => new Date().toISOString().slice(11, 23);
const short = (url) => {
    try {
        const u = new URL(url);
        return `${u.host.split(".")[0]}${u.pathname}`;
    } catch {
        return String(url).slice(0, 60);
    }
};
/** Where the browser says a console line is from (for "Failed to load resource": the resource), as host and path; "" where it says none. */
const fromOf = (m) => (m.location()?.url ? ` <${short(m.location().url)}>` : "");
const watch = (p) => {
    p.on("console", (m) => (m.type() === "error" || m.type() === "warning") && log.push(`${at()} [console.${m.type()} at ${short(p.url())}] ${m.text().slice(0, 300)}${fromOf(m)}`));
    p.on("pageerror", (e) => log.push(`${at()} [page error at ${short(p.url())}] ${String(e?.message ?? e).slice(0, 300)}`));
};
watch(page);
context.on("page", watch);

// THE PUSHED TRANSACTION, read from the bytes that leave the browser by a reader of its own (not
// src/host/signed-rows.ts, which is what is under test): the packed `SignedTransaction` of rust/psibase/src/block.rs.
// A record is the u32 size of its fixed part, then the fixed part (a member of no fixed size is a u32 offset from the
// fixed part's start), then the members' bytes; `transaction` is the first member and `proofs` the second, so the
// packed `Transaction` lies between their two offsets. ITS SHA-256 IS THE TRANSACTION'S ID.
const idOf = (body) => {
    const u32 = (i) => body.readUInt32LE(i);
    return createHash("sha256").update(body.subarray(4 + u32(4), 4 + u32(8))).digest("hex");
};
/**
 * THE ORDER THINGS WERE HEARD IN: one count over every push, every question to the node for a proof, and the answer
 * to each, as the browser's events came to this program (`heard` of a request, `answered` of its answer).
 */
let heard = 0;
/** The origin of the document that sent a request; "(a worker)" where no frame did. */
const senderOf = (request) => {
    try {
        return new URL(request.frame().url()).origin;
    } catch {
        return "(a worker)";
    }
};
/** Every transaction pushed by any page, frame or worker of this browser, in order. */
const pushes = [];
const pushOf = new Map();
context.on("request", (request) => {
    if (request.method() !== "POST" || !new URL(request.url()).pathname.endsWith("/push_transaction")) return;
    const body = request.postDataBuffer();
    const from = senderOf(request);
    const entry = { to: new URL(request.url()).origin, from, body, id: undefined, heardAt: Date.now(), heard: ++heard, answered: undefined, status: undefined, reply: undefined };
    try {
        if (body) entry.id = idOf(body);
    } catch {
        // (Bytes this reader cannot read have no id here: the step that needs it says so.)
    }
    pushes.push(entry);
    pushOf.set(request, entry);
    request
        .response()
        .then(async (response) => {
            // The reply is a PushReply (packages/system/Transact/PUSH-LEVELS.md).
            entry.reply = await response?.json().catch(() => undefined);
            entry.status = response?.status() ?? 0;
        })
        .catch(() => (entry.status = 0));
});
// EVERY QUESTION TO THE NODE FOR A PROOF (a request to `/tx_proof`, whatever its method), as the browser's own events
// show it: the request, its answer, its failure. THIS PROGRAM ONLY LISTENS HERE, and routes nothing (step 5 alone
// routes, for its own length; a question it stops is heard here as a request that failed). OF THE `Authorization`
// HEADER ONLY WHETHER IT WAS THERE IS KEPT: what it holds is the session's token, and is looked at nowhere.
const asks = [];
const askOf = new Map();
context.on("request", (request) => {
    if (!new URL(request.url()).pathname.endsWith("/tx_proof")) return;
    const headers = request.headers();
    const entry = {
        heard: ++heard,
        method: request.method(),
        to: new URL(request.url()).origin,
        from: senderOf(request),
        body: request.postDataBuffer(),
        type: headers["content-type"],
        authorized: "authorization" in headers,
        answered: undefined,
        status: undefined,
        answerType: undefined,
        bytes: undefined,
        failed: undefined,
    };
    asks.push(entry);
    askOf.set(request, entry);
});
context.on("response", (response) => {
    const request = response.request();
    const push = pushOf.get(request);
    if (push) push.answered = ++heard;
    const ask = askOf.get(request);
    if (!ask) return;
    ask.answered = ++heard;
    ask.status = response.status();
    ask.answerType = response.headers()["content-type"];
    // (Every header the browser sent, once it says them: whether that one is among them, and no more.)
    request.allHeaders().then(
        (all) => (ask.authorized ||= "authorization" in all),
        () => {},
    );
    response.body().then(
        (bytes) => (ask.bytes = bytes.length),
        () => {},
    );
});
context.on("requestfailed", (request) => {
    const ask = askOf.get(request);
    if (ask) ask.failed = request.failure()?.errorText ?? "it failed";
});
// WHAT THE NODE REFUSED, for a failed step's lines: every answer of 400 or more to a request for one of these paths,
// as the browser's own events show it. Of each, the method, where it went, the status and the first 200 characters of
// the answer are kept (a refusal's words). NO HEADER IS READ HERE, of the request or of the answer, and an answer
// under 400 is not read at all (a sign-in's is the session's token).
const REFUSAL_PATHS = ["/login", "/push_transaction", "/common/tapos/head", "/tx_proof"];
const refusals = [];
context.on("response", (response) => {
    const status = response.status();
    if (status < 400 || !REFUSAL_PATHS.includes(new URL(response.url()).pathname)) return;
    const entry = { at: at(), method: response.request().method(), to: short(response.url()), status, said: undefined, read: undefined };
    refusals.push(entry);
    entry.read = response.text().then(
        (text) => (entry.said = text.replace(/\s+/g, " ").trim().slice(0, 200)),
        () => (entry.said = "(the answer could not be read)"),
    );
});
/** The pushes made while `act` ran, once the node has answered each. */
const pushedBy = async (act) => {
    const from = pushes.length;
    const result = await act();
    for (const end = Date.now() + 30000; pushes.slice(from).some((p) => p.status === undefined) && Date.now() < end; ) await new Promise((next) => setTimeout(next, 100));
    return { result, sent: pushes.slice(from) };
};
const where = (p) => `${p.from === origin("supervisor") ? "the supervisor's" : new URL(p.from).host.split(".")[0] + "'s page"} -> ${new URL(p.to).host.split(".")[0]}`;
// THE TRACE OF THE NODE'S ANSWER TO A PUSH, for what src/host/answers.ts reads of it: the action traces at its top;
// those of them that are NOBODY'S call of `transact` (the root: the node's own call of the transaction service, whose
// return value is the packed list of what each action of the transaction returned); what the root returned.
const traceOf = (reply) => {
    const top = Array.isArray(reply?.trace?.actionTraces) ? reply.trace.actionTraces : undefined;
    const roots = (top ?? []).filter((t) => t?.action?.sender === "" && t?.action?.service === "transact");
    return { top: top?.length, roots: roots.length, returned: roots.length === 1 ? roots[0].rawRetval : undefined };
};
const traceWords = (t, actions) =>
    `the answer's trace: ${t.top === undefined ? "no action traces" : `${t.top} action trace(s) at its top, ${t.roots} of them nobody's call of transact`}${t.roots === 1 ? `, which returned ${typeof t.returned === "string" ? `${t.returned.length / 2} bytes` : "no text"}` : ""}; the pushed transaction has ${actions} action(s)`;
/** REPLIES=<dir>: the node's answer to a push is written there whole, never over a file that is there. Says what became of it. */
const keptReply = (name, reply) => {
    const dir = process.env.REPLIES;
    if (!dir) return "";
    const file = path.join(dir, `push-reply-${name}.json`);
    try {
        fs.mkdirSync(dir, { recursive: true });
        fs.writeFileSync(file, `${JSON.stringify(reply)}\n`, { flag: "wx" });
        return `; the answer is kept as ${path.basename(file)}`;
    } catch (e) {
        return `; the answer was NOT kept (${e.code ?? firstLine(e)})`;
    }
};

// ------------------------------------------------------------------ steps
let passed = 0;
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
/** The walk's end: after its last step, or after the step LAST_STEP names (`notRun`: the line that says so). */
const finish = async (notRun) => {
    if (notRun) console.log(`\n${notRun}`);
    console.log(`\n${passed} passed, ${stray} failed`);
    console.log(`account: ${A}; ${pushes.length} transactions pushed by the browser`);
    await browser.close();
    process.exit(stray ? 1 : 0);
};
const step = async (label, fn) => {
    const from = log.length;
    const fromRefused = refusals.length;
    try {
        const out = await fn();
        passed += 1;
        console.log(`ok   ${label}${out ? ` — ${out}` : ""}`);
    } catch (e) {
        console.log(`FAIL ${label} — ${String(e?.message ?? e).slice(0, 2000)}`);
        let n = 0;
        for (const p of context.pages()) {
            if (shots) await p.screenshot({ path: `${shots}/fail-${n++}.png` }).catch(() => {});
            console.log(`     at ${p.url().replace(/#.*/, "#<fragment>").slice(0, 200)}: "${(await p.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300)}"`);
        }
        for (const line of log.slice(from).slice(-25)) console.log(`     ${line}`);
        // (What the node refused since this step began. An answer still on its way is waited for, 3 s at most.)
        const refused = refusals.slice(fromRefused);
        await Promise.race([Promise.allSettled(refused.map((r) => r.read)), new Promise((waited) => setTimeout(waited, 3000))]);
        for (const r of refused) console.log(`     ${r.at} [the node refused] ${r.method} ${r.to}: ${r.status} "${r.said ?? "(the answer was not read in 3 s)"}"`);
        console.log(`\n${passed} passed, ${1 + stray} failed`);
        await browser.close();
        process.exit(1);
    }
    // (LAST_STEP: the walk ends after the step it names, and says that the rest was not run.)
    if (passed === lastStep) await finish(`LAST_STEP=${lastStep}: the walk ends after its step ${lastStep}. EVERY STEP AFTER IT WAS NOT RUN.`);
};

// ------------------------------------------------------------------ the passkey, and the wallet's page
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
});
// A HARNESS PAGE is a small document the node serves at every app's origin to anybody, with no script and no
// policy of its own (`/common/chainid`: a line of JSON); the script below is run in it as the document is made.
// It loads the node's `/common/common-lib.js` and uses `clientPlugin()`, as any page of that app does. Nothing is
// routed (client-host.mjs says why a route must not be), BUT FOR THE LENGTH OF ONE STEP, "A PROOF CHANGED ON THE WAY":
// no page moves on during it, and its routes are taken off before the step ends, however it ends.
const HARNESS_PATH = "/common/chainid";
await context.addInitScript((harnessPath) => {
    if (window.top !== window || window.location.pathname !== harnessPath) return;
    const run = async () => {
        const lib = await import("/common/common-lib.js");
        const plugin = lib.clientPlugin();
        window.plugin = plugin;
        window.live = () =>
            new Promise((resolve) => {
                const stop = plugin.onState((s) => {
                    if (s.status !== "starting") {
                        resolve(s);
                        setTimeout(() => stop(), 0);
                    }
                });
            });
        /** A reading of the log, as a value: the rows, or the refusal's code and words. */
        window.readLog = (account, query) =>
            plugin.signedLog(account, query).then(
                (said) => ({ ok: true, rows: said.rows, more: said.more }),
                (e) => ({ ok: false, code: e?.code, message: String(e?.message ?? e) }),
            );
        /**
         * A reading of the log, LOOKED THROUGH for a proof HERE IN THE PAGE, on the value as the page has it and
         * before anything else is done with it (`lookFor`, proof-reader.mjs: its text is put in this document below).
         */
        window.readLooking = (account, query, sought, size, own) =>
            plugin.signedLog(account, query ?? undefined).then(
                (said) => ({ ok: true, rows: said.rows, more: said.more, looked: window.lookFor(said, sought, size, own) }),
                (e) => ({ ok: false, code: e?.code, message: String(e?.message ?? e) }),
            );
        window.ready = true;
    };
    const start = () => run().catch((e) => console.error("harness:", e));
    if (document.body) start();
    else document.addEventListener("DOMContentLoaded", start);
}, HARNESS_PATH);
// (The search for a proof in what a page is given is proof-reader.mjs's `lookFor`, and the answer it is first seen
// to find one in is its `planted`; the reader's test holds both. The same functions, by their text, in the harness
// page and in no other document.)
await context.addInitScript(`if (window.top === window && window.location.pathname === ${JSON.stringify(HARNESS_PATH)}) { window.lookFor = ${lookFor}; window.planted = ${planted}; }`);
const harness = async (app, p = page) => {
    await p.goto(`${origin(app)}${HARNESS_PATH}`);
    await p.waitForFunction(() => window.ready === true, null, { timeout: 30000 });
};
/** The supervisor's own frame in a page: the only place the log's own calls can be made from. */
const hostFrameOf = (p = page) => {
    const frame = p.frames().find((f) => f !== p.mainFrame() && f.url().startsWith(`${origin("supervisor")}/host.html`));
    check(frame, `the page has no frame of the supervisor's host: ${p.frames().map((f) => short(f.url())).join(", ")}`);
    return frame;
};
const hex = (bytes) => Buffer.from(bytes).toString("hex");
/** An id as the log keeps it: small letters, in whichever case the node wrote it. Every id is compared so. */
const low = (id) => (typeof id === "string" ? id.toLowerCase() : "");
/** The account's rows as the supervisor's frame reads them, newest first; each row's bytes as hex. */
const rowsOf = (account, p = page) =>
    hostFrameOf(p).evaluate(async (who) => {
        if (!globalThis.signedLog) throw new Error("this supervisor keeps no log of what was sent (its frame has no `signedLog`)");
        const rows = await globalThis.signedLog.rows(who);
        return rows.map((row) => ({ ...row, bytes: row.bytes ? Array.from(row.bytes, (b) => b.toString(16).padStart(2, "0")).join("") : undefined }));
    }, account);
const leave = (account, app, allowed, p = page) => hostFrameOf(p).evaluate(([who, name, on]) => globalThis.signedLog.setReader(who, name, on), [account, app, allowed]);
const readersOf = (account, p = page) => hostFrameOf(p).evaluate((who) => globalThis.signedLog.readers(who), account);
const stateOfRow = (row) => {
    const a = row.answer;
    if (!a || a.status === 0) return "sent";
    if (a.status !== 200 || a.outcome !== "ok") return "not-in";
    return a.block ? (a.level === "final" ? "final" : "in-block") : "accepted";
};
const psi = async () => (await page.evaluate(() => window.plugin.call("balances", { page: { first: 20, after: null, last: null, before: null } }))).edges.find((e) => e.node.token.id === 1)?.node.amount;

// ------------------------------------------------------------------ the walk
await step(`${A} signs up by passkey on the way to the wallet`, async () => {
    await page.goto(`${origin(WALLET)}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 60000 });
    await page.click("#start-new:not([hidden]) #start-providers button >> nth=0");
    const visitor = { context, page, cdp, authenticatorId, log: [], visited: [], hasPrf: true };
    // THE SIGN-UP LANDS IN HOME, and the tab then goes on to the wallet's own page. BEFORE IT GOES ON, Home has said
    // whether a welcome applies to this arrival (`window.__home.welcomeKnown`: the invite's record has answered by
    // then, and a welcome that waits is kept): waited for as that state, for no longer than 30 s. What Home held then
    // is this step's line, and what step 15 meets. (Left sooner, whether Home had kept it was a race.)
    let inHomeThen;
    await carryOn(visitor, A, {
        host: `${WALLET}.${root}`,
        atHome: async (tab) => {
            const has = () =>
                tab.evaluate(() => JSON.stringify({ account: window.__home?.account ?? null, welcomeKnown: window.__home?.welcomeKnown ?? null, at: location.host + location.pathname })).catch(() => "(not read)");
            await tab.waitForFunction((who) => window.__home?.account === who && window.__home.welcomeKnown === "decided", A, { timeout: 30000 }).catch(async (e) => {
                throw new Error(`the sign-up landed in Home, and in 30 s Home did not say whether a welcome applies (${firstLine(e)}); it has ${await has()}`);
            });
            inHomeThen = await tab.evaluate(() => {
                const h = window.__home;
                return { front: h.active ?? null, welcome: h.welcome ? { later: h.welcome.later === true, step: h.welcome.step?.app ?? null } : null };
            });
        },
    });
    page = visitor.page;
    await page.waitForURL((u) => u.host === `${WALLET}.${root}` && u.pathname === "/", { timeout: 60000 });
    await harness(WALLET);
    const state = await page.evaluate(() => window.live());
    check(state.status === "live" && state.user === A, `the wallet's page is ${JSON.stringify(state)}`);
    await page.waitForFunction(async () => (await window.plugin.call("balances", { page: { first: 20, after: null, last: null, before: null } })).edges.some((e) => e.node.token.id === 1 && Number(e.node.amount) > 2), null, { timeout: 30000, polling: 500 });
    const welcome = inHomeThen?.welcome;
    const held = !inHomeThen
        ? "the sign-up did not pass through Home: nothing was waited for there"
        : `in Home on the way (${inHomeThen.front ? `${inHomeThen.front} in front` : "no app in front"}), once Home had said whether a welcome applies, it held ${!welcome ? "no welcome" : welcome.later ? "a welcome that waits" : `a welcome under way${welcome.step ? `, at ${welcome.step}` : ""}`}`;
    return `${pushes.length} transaction(s) pushed on the way: ${pushes.map(where).join("; ") || "none"}; ${await psi()} psi; ${held}`;
});

let sent, pressedAt, answeredAt, receipt;
await step("send 1.5 psi from the wallet's page: one transaction leaves the browser, and the node says which block it is in", async () => {
    pressedAt = Date.now();
    const made = await pushedBy(() => page.evaluate(() => window.plugin.call("send", { token: 1, to: "prod", amount: "1.5000", memo: "walked into the log", require_ack: false })));
    answeredAt = Date.now();
    receipt = made.result;
    check(made.sent.length === 1, `${made.sent.length} transactions were pushed for one transfer`);
    sent = made.sent[0];
    check(sent.status === 200 && sent.reply?.outcome === "ok", `the node answered ${sent.status} ${JSON.stringify(sent.reply)?.slice(0, 300)}`);
    check(/^[0-9a-f]{64}$/.test(low(sent.reply.id)), `the node's answer names no transaction id: ${JSON.stringify(sent.reply).slice(0, 300)}`);
    check(sent.id === low(sent.reply.id), `this program reads the id ${sent.id} from the bytes; the node says ${sent.reply.id}`);
    check(Number.isInteger(sent.reply.block?.number) && sent.reply.block.number > 0 && /^[0-9a-f]{64}$/.test(low(sent.reply.block.id)), `the node's answer names no block: ${JSON.stringify(sent.reply.block)}`);
    return `id ${sent.id.slice(0, 16)}…, ${sent.body.length} bytes, sent by ${where(sent)}; the node: level ${sent.reply.level}, block ${sent.reply.block.number}`;
});

let row;
await step("THE LOG HAS IT: the row's id is the node's and this program's own, its bytes are the bytes that left, and its answer is the node's", async () => {
    const rows = await rowsOf(A);
    row = rows.find((r) => r.id === sent.id);
    check(row, `no row has the id ${sent.id}; the log's rows: ${rows.map((r) => `${r.id.slice(0, 12) || "(unread)"} ${r.path}`).join(", ") || "none"}`);
    check(rows.filter((r) => r.id === sent.id).length === 1, "the transaction has more than one row");
    check(row.bytes === hex(sent.body), `the row's bytes are not what left the browser (${row.bytes?.length / 2} bytes kept, ${sent.body.length} sent)`);
    check(row.size === sent.body.length, `the row says ${row.size} bytes; ${sent.body.length} were sent`);
    check(row.account === A, `the row is filed under ${row.account}`);
    check(row.app === WALLET, `the row says it was sent for the app "${row.app}"`);
    check(row.to === sent.to, `the row says it was posted to ${row.to}; it was posted to ${sent.to}`);
    check(row.at >= pressedAt && row.at <= answeredAt, `the row's time ${row.at} is not between the press (${pressedAt}) and the answer (${answeredAt})`);
    const acts = row.actions.map((a) => `${a.sender}:${a.service}/${a.method}`);
    check(row.actionCount === row.actions.length && row.actions.length >= 1 && row.actions.every((a) => a.sender === A), `the row's actions are ${acts.join(", ")}`);
    // (An account's first transaction through the supervisor also publishes its key roots: more actions than the one asked for.)
    check(row.actions.some((a) => a.service === "tokens" && a.method === "transfer"), `the row names no transfer at tokens: ${acts.join(", ")}`);
    check(row.proofs >= 1 && row.claims === row.proofs, `the row says ${row.claims} claims and ${row.proofs} proofs`);
    // (What a person confirms is SEQUENCED, common-lib tapos.ts: the field that is otherwise the expiration carries the
    // sender's sequence, which starts from the head block's time in seconds. Otherwise it is a time just ahead.)
    const sequenced = ((row.tapos?.flags ?? 0) & 2) !== 0;
    check(row.tapos && Math.abs(row.tapos.expiration - pressedAt / 1000) < (sequenced ? 3600 : 60), `the row's ${sequenced ? "sequence" : "expiration"} is ${row.tapos?.expiration} (flags ${row.tapos?.flags}); pressed at ${pressedAt}`);
    const a = row.answer;
    check(a && a.status === 200 && a.outcome === "ok" && a.level === sent.reply.level, `the row's answer is ${JSON.stringify(a)}; the node said level ${sent.reply.level}, outcome ${sent.reply.outcome}`);
    // (The row keeps an id in small letters, in whichever case the node wrote it.)
    check(a.id === low(sent.reply.id), `the row keeps the node's id as ${a.id}`);
    check(a.block?.number === sent.reply.block.number && a.block?.id === low(sent.reply.block.id), `the row's block is ${JSON.stringify(a.block)}; the node said ${JSON.stringify(sent.reply.block)}`);
    check(["in-block", "final"].includes(stateOfRow(row)), `the row's state is ${stateOfRow(row)}`);
    check(receipt?.block === a.block.number, `the wallet's receipt names block ${receipt?.block}; the row ${a.block.number}`);
    // THE ANSWER'S TRACE, as src/host/answers.ts reads it: one root, nobody's call of `transact`, which returned hex text.
    const trace = traceOf(sent.reply);
    check(trace.roots === 1 && typeof trace.returned === "string" && /^(?:[0-9a-fA-F]{2})*$/.test(trace.returned), `${traceWords(trace, row.actions.length)}: what each action answered cannot be read from such an answer (src/host/answers.ts)`);
    return `${acts.join(", ")} for ${row.app}, by the path "${row.path}", ${row.size} bytes, ${sequenced ? "sequence" : "good until"} ${row.tapos.expiration}, ${stateOfRow(row)} ${a.block.number} (${a.block.id.slice(0, 16)}…); ${traceWords(trace, row.actions.length)}${keptReply("applied", sent.reply)}`;
});

/** What the transfer's row said was proven, as the first tab read it: the new tab must read the same. */
let proven;
/**
 * WHEN THIS PROGRAM FIRST READ, OF THE TRANSFER'S ROW, THAT THE NODE HAS SAID ITS BLOCK IS FINAL: how much had been
 * heard on the wire by then (`heard`), and where in the walk that was. Every reading of that row is handed here.
 */
let finalAt;
const noteFinal = (read, where) => {
    if (read?.proven?.final && !finalAt) finalAt = { heard, where };
};
await step("PROVEN TO THE SENDER: the node's answer carries its proof; this program's own reader of it comes to the block the node named; and the row says proven in that block", async () => {
    const proof = sent.reply.proof;
    check(proof && typeof proof === "object", `the node's answer at level ${sent.reply.level} carries no proof (its members: ${Object.keys(sent.reply).join(", ")}): this node gives none with its answer to a push`);
    // THIS PROGRAM'S OWN READING (proof-reader.mjs), from the id it took of the bytes that left the browser.
    const mine = blockOf(proof, sent.id);
    check(!mine.refused, `this program's reader does not take the node's proof: at "${mine.refused}", ${mine.why}`);
    check(mine.blockId === low(sent.reply.block.id) && mine.blockNum === sent.reply.block.number, `this program reads the proof as one of block ${mine.blockNum} ${mine.blockId}; the node named ${sent.reply.block.number} ${low(sent.reply.block.id)}`);
    // THE ROW.
    row = (await rowsOf(A)).find((r) => r.id === sent.id);
    noteFinal(row, "in the first tab, as soon as the push was answered");
    check(row?.proven, `the row says nothing of a proof (it says unchecked: ${JSON.stringify(row?.unchecked)})`);
    check(row.proven.is === "proven", `the row says the node's proof DID NOT HOLD: at "${row.proven.step}", ${row.proven.why}`);
    check(row.proven.block?.number === sent.reply.block.number && row.proven.block.id === mine.blockId, `the row says proven in block ${JSON.stringify(row.proven.block)}; the node named, and this program read, ${sent.reply.block.number} ${mine.blockId}`);
    check(row.proven.at >= pressedAt && row.proven.at <= Date.now(), `the row says its proof was checked at ${row.proven.at}; the transfer was pressed at ${pressedAt}`);
    check(row.unchecked === undefined && row.withdrawn === undefined && row.unplaced === undefined, `beside what is proven the row says ${JSON.stringify({ unchecked: row.unchecked, withdrawn: row.withdrawn, unplaced: row.unplaced })}`);
    proven = row.proven;
    return `place ${proof.place} of ${proof.leaves} leaves, ${mine.steps.length} node(s) over the leaf, a header of ${proof.header.length / 2} bytes: block ${mine.blockNum} (${mine.blockId.slice(0, 16)}…) by the node's word, by this program's reading and by the row${proven.final ? "; the node has also said that block is final" : ""}`;
});

await step("A PROOF CHANGED ON THE WAY: one bit of the proof in the node's answer is changed before the browser has it; the row says the proof did not hold and at which step, says nothing proven, and keeps the node's word", async () => {
    const seen = { pushes: 0, asked: 0 };
    // WHAT FAILS INSIDE ONE OF THIS STEP'S ROUTES IS THIS STEP'S FAILURE. Nobody awaits a route's handler, so what
    // fails there is kept (`seen.failed`: its first line, `firstLine` says why), the request the route held is
    // aborted, so that the page is answered and does not wait, and the step says it before anything else.
    const guarded = (what, handle) => async (route) => {
        try {
            await handle(route);
        } catch (e) {
            seen.failed ??= `${what}: ${firstLine(e)}`;
            await route.abort().catch(() => {});
        }
    };
    // THE NODE'S ANSWER TO THE PUSH, with one bit of its proof changed: in the answer's own text, one hex digit for
    // another, so that nothing else of it is touched. (The browser's own question before a request to another
    // origin is not the push.)
    const onPush = guarded("this program could not send the push on to the node and hand its answer to the browser", async (route) => {
        if (route.request().method() !== "POST") return route.continue();
        const response = await route.fetch();
        const text = await response.text();
        seen.pushes += 1;
        let reply;
        try {
            reply = JSON.parse(text);
        } catch {
            reply = undefined;
        }
        const change = reply?.proof && typeof reply.proof === "object" ? changedMember(reply.proof) : undefined;
        let body = text;
        if (!change) seen.why = `the node's answer carries no proof to change: ${text.slice(0, 200)}`;
        else if (text.split(`"${change.was}"`).length !== 2) seen.why = `the member ${change.member} is not once in the answer's text`;
        else {
            body = text.replace(`"${change.was}"`, `"${change.now}"`);
            seen.change = change;
            seen.reply = reply;
        }
        // (The answer's own status and headers, but for what describes the body's bytes on the wire: this body is plain text.)
        const headers = { ...response.headers() };
        delete headers["content-encoding"];
        delete headers["content-length"];
        await route.fulfill({ status: response.status(), headers, body });
    });
    // A QUESTION TO THE NODE FOR THE PROOF, while this step looks, is not let through: asked again, the node gives the
    // proof as it is, and the row would rightly say proven before this step has read it.
    const onAsk = guarded("this program could not stop a question to the node for a proof", (route) => {
        if (route.request().method() !== "POST") return route.continue();
        seen.asked += 1;
        return route.abort();
    });
    await context.route("**/push_transaction*", onPush);
    await context.route("**/tx_proof*", onAsk);
    try {
        const made = await pushedBy(() => page.evaluate(() => window.plugin.call("send", { token: 1, to: "prod", amount: "0.5000", memo: "its proof changed on the way", require_ack: false }))).catch((e) => {
            // (A push this program's route had to abort fails in the page too: the route's own failure is the reason.)
            check(!seen.failed, seen.failed);
            throw e;
        });
        check(!seen.failed, seen.failed);
        check(made.sent.length === 1 && seen.pushes === 1, `${made.sent.length} transactions were pushed for one transfer, and ${seen.pushes} passed this program's route`);
        check(seen.change, `the answer went to the browser as the node gave it: ${seen.why}`);
        const pushed = made.sent[0];
        const { change, reply } = seen;
        check(pushed.status === 200 && reply.outcome === "ok" && Number.isInteger(reply.block?.number), `the node answered ${pushed.status} ${JSON.stringify(reply).slice(0, 300)}`);
        check(pushed.id === low(reply.id), `this program reads the id ${pushed.id} from the bytes; the node says ${reply.id}`);
        check(pushed.reply?.proof?.[change.member] === change.now, `the browser had the member ${change.member} as ${String(pushed.reply?.proof?.[change.member]).slice(0, 40)}: this program's change did not reach it`);
        // THIS PROGRAM'S OWN READING: as the node gave it, the proof is of the node's block; as the browser had it, of none.
        const whole = blockOf(reply.proof, pushed.id);
        check(!whole.refused && whole.blockId === low(reply.block.id), `this program reads the node's own proof as ${whole.refused ? `refused at "${whole.refused}"` : `one of block ${whole.blockId}`}; the node named ${low(reply.block.id)}`);
        const broken = blockOf({ ...reply.proof, [change.member]: change.now }, pushed.id);
        check(broken.refused === "trxHash", `this program reads the changed proof as ${broken.refused ? `refused at "${broken.refused}"` : `one of block ${broken.blockId}`}`);
        // THE ROW.
        const r = (await rowsOf(A)).find((each) => each.id === pushed.id);
        check(r, `the push ${pushed.id.slice(0, 12)} has no row`);
        check(r.proven?.is !== "proven", `the row says PROVEN in block ${JSON.stringify(r.proven?.block)}: a proof with a changed bit was taken`);
        check(r.proven?.is === "refused", `the row says nothing of the changed proof (it says unchecked: ${JSON.stringify(r.unchecked)})`);
        check(r.proven.step === "trxHash", `the row names the step "${r.proven.step}" (${r.proven.why}); the changed bit is in ${change.member}, which the fold to the header's trxHash refuses`);
        check(typeof r.proven.why === "string" && r.proven.why.length > 0, "the row does not say why the proof did not hold");
        check(r.answer?.block?.number === reply.block.number && r.answer.block.id === low(reply.block.id) && ["in-block", "final"].includes(stateOfRow(r)), `beside it the node's word is ${stateOfRow(r)} ${JSON.stringify(r.answer?.block)}; the node said ${JSON.stringify(reply.block)}`);
        check(r.unchecked === undefined && r.withdrawn === undefined && r.unplaced === undefined, `beside it the row says ${JSON.stringify({ unchecked: r.unchecked, withdrawn: r.withdrawn, unplaced: r.unplaced })}`);
        return `changed: ${change.says}; the row: the proof did not hold at "${r.proven.step}" ("${r.proven.why.slice(0, 90)}"), nothing proven; the node's word beside it: ${stateOfRow(r)} ${r.answer.block.number}${seen.asked ? `; ${seen.asked} question(s) to the node for a proof were not let through while this step looked` : ""}`;
    } finally {
        await context.unroute("**/push_transaction*", onPush).catch(() => {});
        await context.unroute("**/tx_proof*", onAsk).catch(() => {});
    }
});

await step("EVERY push the browser made since the first page: one a document of the supervisor's sent has a row with the node's id; one another page sent by itself has none", async () => {
    const rows = await rowsOf(A);
    const ids = new Set(rows.map((r) => r.id));
    const mine = pushes.filter((p) => p.from === origin("supervisor"));
    const others = pushes.filter((p) => p.from !== origin("supervisor"));
    const missing = mine.filter((p) => !p.id || !ids.has(p.id));
    check(missing.length === 0, `${missing.length} of the supervisor's ${mine.length} pushes have no row: ${missing.map((p) => `${p.id?.slice(0, 12)} to ${p.to}`).join(", ")}`);
    for (const p of mine) {
        const r = rows.find((each) => each.id === p.id);
        check(low(r.answer?.id) === low(p.reply?.id) && r.answer?.block?.number === p.reply?.block?.number, `the row of ${p.id.slice(0, 12)} answers ${JSON.stringify(r.answer)?.slice(0, 200)}; the node said ${JSON.stringify(p.reply)?.slice(0, 200)}`);
    }
    const strays = rows.filter((r) => !pushes.some((p) => p.id === r.id));
    check(strays.length === 0, `the log has ${strays.length} row(s) of nothing this browser pushed: ${strays.map((r) => r.id.slice(0, 12)).join(", ")}`);
    const logged = others.filter((p) => p.id && ids.has(p.id));
    check(logged.length === 0, `a row exists for a push that no document of the supervisor's sent: ${logged.map(where).join("; ")}`);
    return `${mine.length} sent by the supervisor's documents, ${rows.length} rows (paths: ${[...new Set(rows.map((r) => r.path))].join(", ")}); NOT IN THE LOG, sent by another origin's own page: ${others.map(where).join("; ") || "none"}`;
});

await step("a push the node REFUSES is a row too: not-in, with the node's words (a transfer of more than the account holds)", async () => {
    const before = (await rowsOf(A)).length;
    const made = await pushedBy(() => page.evaluate(() => window.plugin.attempt("send", { token: 1, to: "prod", amount: "1000000.0000", memo: "more than there is", require_ack: false })));
    check(made.result?.ok === false, `the transfer of 1,000,000 psi was not refused: ${JSON.stringify(made.result).slice(0, 200)}`);
    const rows = await rowsOf(A);
    if (made.sent.length === 0) {
        check(rows.length === before, `nothing was pushed, and the log grew from ${before} to ${rows.length} rows`);
        return `NOT ASKED OF THE NODE: the wallet's plugin refused first ("${String(made.result.error?.message ?? "").slice(0, 80)}"); nothing was pushed and no row was written`;
    }
    const refused = made.sent.at(-1);
    check(refused.status !== 200 || refused.reply?.outcome !== "ok", `the node took it: ${JSON.stringify(refused.reply).slice(0, 200)}`);
    const r = rows.find((each) => each.id === refused.id);
    check(r, `the refused push ${refused.id?.slice(0, 12)} has no row`);
    check(stateOfRow(r) === "not-in", `the refused push's row is "${stateOfRow(r)}": ${JSON.stringify(r.answer).slice(0, 200)}`);
    check(!r.answer.block, `the refused push's row names a block: ${JSON.stringify(r.answer.block)}`);
    check(typeof r.answer.error === "string" && r.answer.error.length > 0, `the refused push's row keeps no words: ${JSON.stringify(r.answer).slice(0, 200)}`);
    // (SAID, not held: a refusal's trace is the trial's, and src/host/answers.ts reads nothing from an outcome that is not ok.)
    return `status ${refused.status}, outcome ${refused.reply?.outcome}, level ${refused.reply?.level}; the row: not-in, "${r.answer.error.slice(0, 80)}"; ${traceWords(traceOf(refused.reply), r.actions?.length)}${keptReply("refused", refused.reply)}`;
});

await step("THE LOG OUTLIVES THE PAGE: the first tab closed, a new one reads the same rows", async () => {
    const had = (await rowsOf(A)).map((r) => `${r.at} ${r.name} ${r.id} ${JSON.stringify(r.answer)}`);
    const next = await context.newPage();
    await page.close();
    page = next;
    await harness(WALLET);
    const state = await page.evaluate(() => window.live());
    check(state.status === "live" && state.user === A, `the wallet's page is ${JSON.stringify(state)}`);
    const has = (await rowsOf(A)).map((r) => `${r.at} ${r.name} ${r.id} ${JSON.stringify(r.answer)}`);
    check(JSON.stringify(has) === JSON.stringify(had), `the rows changed: ${had.length} before, ${has.length} after`);
    return `${has.length} rows, each as it was`;
});

await step("WHAT IS PROVEN OUTLIVES THE PAGE TOO: in the new tab the transfer's row says proven in the same block, checked at the same time (it is read from the store: nothing was in the new document's memory)", async () => {
    const now = (await rowsOf(A)).find((r) => r.id === sent.id);
    noteFinal(now, "in the new tab, at its first reading");
    check(now, `the new tab's rows do not have the transfer ${sent.id.slice(0, 12)}`);
    check(now.proven?.is === "proven", `in the new tab the row says ${now.proven ? `the proof did not hold at "${now.proven.step}"` : `nothing of a proof (unchecked: ${JSON.stringify(now.unchecked)})`}; the first tab's row said proven in block ${proven.block.number}`);
    check(now.proven.block.number === proven.block.number && now.proven.block.id === proven.block.id, `in the new tab the row says proven in block ${JSON.stringify(now.proven.block)}; the first tab's row said ${JSON.stringify(proven.block)}`);
    // (The time is when the proof was checked. A row whose proof a node gave again would have a later one.)
    check(now.proven.at === proven.at, `in the new tab the row says its proof was checked at ${now.proven.at}; the first tab's row said ${proven.at}: it is not the proof that was kept`);
    return `block ${now.proven.block.number} (${now.proven.block.id.slice(0, 16)}…), checked at ${new Date(now.proven.at).toISOString().slice(11, 23)} by the first tab${now.proven.final ? "; the node has since said that block is final" : ""}`;
});

/**
 * WHAT A QUESTION'S LENGTH SAYS IT HOLDS. Its body is the packed `TxProofQuery` (src/host/signed-proofs.ts,
 * `requestFor`): the transaction's id; then, each there or not, the number of the block the node named, and the id of
 * the block whose proof the asker has (`have`). NOTHING OF THE BODY IS UNPACKED HERE: the four forms have four lengths.
 */
const FORM_OF = { 33: "id", 38: "id + block", 67: "id + have", 71: "id + block + have" };
/** The pushed transactions a question names: those whose id is in its body, byte for byte. */
const namedBy = (ask) => (ask.body ? pushes.filter((p) => p.id && ask.body.includes(Buffer.from(p.id, "hex"))) : []);
/** Whether a question left the browser before the node's answer to the push of a transaction it names had come. SAID in its line; nothing is held of it. */
const leftEarly = (ask) => namedBy(ask).some((p) => p.answered === undefined || ask.heard < p.answered);
/** Whose document sent it, in words. */
const whose = (from) => {
    try {
        return from === origin("supervisor") ? "a document of the supervisor's" : `a document of ${new URL(from).host.split(".")[0]}`;
    } catch {
        return from;
    }
};
/** One request to /tx_proof in a line, as the browser's events showed it. */
const wireLine = (ask) => {
    const named = namedBy(ask);
    const about = named.length ? named.map((p) => `${p.id === sent.id ? "the transfer " : ""}${p.id.slice(0, 12)}…`).join(", ") : "no transaction this program heard pushed";
    const form = ask.body ? `${ask.body.length} bytes (${FORM_OF[ask.body.length] ?? "no form this program knows"}), about ${about}` : "no body";
    // (Of a question that says which block's proof the browser has: whether that block is the one the push's answer named.)
    const block = low(named[0]?.reply?.block?.id);
    const has = ask.body && [67, 71].includes(ask.body.length) && block ? `; the block it says it has the proof of is the one the push's answer named: ${ask.body.includes(Buffer.from(block, "hex")) ? "yes" : "NO"}` : "";
    // (When it left, by the order the browser's events came in. SAID, not held.)
    const left = named.length ? `; it left ${leftEarly(ask) ? "BEFORE the node had answered" : "after the node's answer to"} the push of what it names` : "";
    const answer = ask.failed ? `not answered (${ask.failed})` : ask.status === undefined ? "no answer heard" : `answered ${ask.status}${ask.bytes === undefined ? "" : ` with ${ask.bytes} bytes`}${ask.answerType ? ` of ${ask.answerType}` : ""}`;
    return `[${ask.heard}] ${ask.method} from ${whose(ask.from)} to ${short(`${ask.to}/tx_proof`)}: ${form}${has}${left}; content type ${ask.type ?? "none"}; Authorization: ${ask.authorized ? "yes" : "no"}; ${answer}`;
};
await step("ON THE WIRE: the browser asks the node itself for the proof (POST /tx_proof; this program only listens): the transfer's row comes to say that its block is final, and a question about the transfer was answered 200 before it first said so", async () => {
    // THE ROW COMES TO SAY FINAL. Only the node's answer to such a question says so: its answer to a push does not.
    for (const end = Date.now() + 30000; !finalAt && Date.now() < end; ) {
        noteFinal((await rowsOf(A)).find((r) => r.id === sent.id), "while this step waited for it");
        if (!finalAt) await page.waitForTimeout(250);
    }
    // EVERYTHING HEARD, each request in a line of its own, before anything is held of it.
    console.log(`     requests to /tx_proof since the first page, as the browser's events showed them (in brackets: the order heard in, counted over every push, every such request, and the answer to each):${asks.length ? "" : " none"}`);
    for (const ask of asks) console.log(`       ${wireLine(ask)}`);
    const says = (await rowsOf(A)).find((r) => r.id === sent.id)?.proven;
    check(finalAt, `30 s after this step began to wait, the transfer's row does not say that its block is final (of what is proven it says ${JSON.stringify(says)}); ${asks.length} request(s) to /tx_proof were heard, each in a line above`);
    const posts = asks.filter((ask) => ask.method === "POST");
    const mine = posts.filter((ask) => ask.status === 200 && namedBy(ask).some((p) => p.id === sent.id));
    const before = mine.filter((ask) => ask.answered <= finalAt.heard);
    check(before.length > 0, `the row said final (${finalAt.where}, when ${finalAt.heard} things had been heard), and no POST to /tx_proof about the transfer had been answered 200 by then: ${mine.length} were in all, of ${posts.length} POST(s) heard`);
    // (SAID, NOT HELD: the header's "not covered" says why.)
    const early = asks.filter(leftEarly);
    const options = asks.filter((ask) => ask.method === "OPTIONS").length;
    const stopped = asks.filter((ask) => ask.failed).length;
    return `${asks.length} request(s) to /tx_proof heard, each in a line above: ${posts.length} POST, ${posts.filter((ask) => ask.status === 200).length} of them answered 200${stopped ? `, ${stopped} not answered` : ""}; the browser's own question before a request to another origin (OPTIONS): ${options ? `${options} heard` : "not shown by the browser's events"}. About the transfer: ${mine.length} answered 200, the first of them [${before[0].heard}], before its row first said final (${finalAt.where}, when ${finalAt.heard} things had been heard). Left before the node had answered the push of what they name (said, not held): ${early.length ? early.map((ask) => `[${ask.heard}]`).join(", ") : "none"}. Which answer each was is not read here`;
});

await step("NO APP READS IT WITHOUT LEAVE: the wallet's own page is refused (no-leave) and nobody is asked; another account's log is refused (another-account)", async () => {
    const said = await page.evaluate((who) => window.readLog(who), A);
    check(said.ok === false && said.code === "no-leave", `the wallet's page was answered ${JSON.stringify(said).slice(0, 300)}`);
    const other = await page.evaluate(() => window.readLog("prod"));
    check(other.ok === false && other.code === "another-account", `asked for prod's log, the page was answered ${JSON.stringify(other).slice(0, 300)}`);
    const one = await page.evaluate(([who, r]) => window.readLog(who, { at: r.at, name: r.name }), [A, row]);
    check(one.ok === false && one.code === "no-leave", `asked for one row, the page was answered ${JSON.stringify(one).slice(0, 300)}`);
    const readers = await readersOf(A);
    check(readers.length === 0, `an app is on the list of those that asked, though no Home asked the person: ${JSON.stringify(readers)}`);
    return `"${said.message}"`;
});

await step("WITH LEAVE (written by this program in the supervisor's frame, standing in for Home's switch) the same call gives the rows; taken back, it is refused again", async () => {
    await leave(A, WALLET, true);
    const said = await page.evaluate((who) => window.readLog(who), A);
    check(said.ok === true, `with leave, the wallet's page was answered ${JSON.stringify(said).slice(0, 300)}`);
    const mine = said.rows.find((r) => r.id === sent.id);
    check(mine, `the rows given to the page do not have the transfer: ${said.rows.map((r) => r.id.slice(0, 12)).join(", ")}`);
    check(["in-block", "final"].includes(mine.state) && mine.differs === false, `the page is told the state "${mine.state}", differs ${mine.differs}`);
    check(mine.answer?.block?.number === sent.reply.block.number && mine.answer?.block?.id === low(sent.reply.block.id), `the page is told the block ${JSON.stringify(mine.answer?.block)}`);
    check(mine.bytes === undefined, "a list of rows carries a row's bytes");
    check(said.rows.every((r, i) => i === 0 || r.at <= said.rows[i - 1].at), "the rows are not newest first");
    const one = await page.evaluate(([who, r]) => window.readLog(who, { at: r.at, name: r.name }), [A, mine]);
    check(one.ok === true && one.rows.length === 1 && one.rows[0].id === mine.id, `asked for the one row, the page was answered ${JSON.stringify(one).slice(0, 300)}`);
    check(one.rows[0].bytes === hex(sent.body), "the one row's bytes are not what left the browser");
    const stillNot = await page.evaluate(() => window.readLog("prod"));
    check(stillNot.ok === false && stillNot.code === "another-account", `with leave for ${A}'s log, prod's was answered ${JSON.stringify(stillNot).slice(0, 200)}`);
    await leave(A, WALLET, false);
    const after = await page.evaluate((who) => window.readLog(who), A);
    check(after.ok === false && after.code === "no-leave", `the leave taken back, the page was answered ${JSON.stringify(after).slice(0, 300)}`);
    const readers = await readersOf(A);
    check(readers.length === 1 && readers[0].app === WALLET && readers[0].allowed === false, `the list of apps that asked is ${JSON.stringify(readers)}`);
    return `${said.rows.length} rows to the page, the transfer ${mine.state} ${mine.answer.block.number}; the wallet stays on the list as an app without leave`;
});

await step("WITH LEAVE, THE APP IS TOLD WHAT IS PROVEN AND NEVER THE PROOF: the transfer's row says proven in the node's block; nothing the page is given, at any depth, in the list or in the one row with its bytes, holds the proof the node sent", async () => {
    const proof = sent.reply.proof;
    const sought = soughtOf(proof);
    const size = packedLength(proof);
    const own = hex(sent.body);
    check(sought.length >= 2 && size > 0, `the node's proof has too little to look for: ${JSON.stringify(sought.map(([name]) => name))}, ${size} bytes packed`);
    // THE SEARCH IS FIRST SEEN TO FIND a proof where one is put, in this page, in each form it looks for.
    const put = await page.evaluate(
        ([what, bytes]) => {
            const made = window.planted(what, bytes);
            return { wheres: made.wheres, looked: window.lookFor(made.answer, what, bytes, "") };
        },
        [sought, size],
    );
    const blind = put.wheres.filter((where) => !put.looked.found.some((line) => line.startsWith(`${where} `)));
    check(put.wheres.length >= 7 && blind.length === 0, `this program's search does not find the proof it put at ${blind.join(", ") || "(nowhere was named)"}; it found ${JSON.stringify(put.looked.found).slice(0, 600)}`);
    /** What a row is never given under its own name, whatever it holds. */
    const never = (given) => ["proof", "packed", "proofRefused", "proofUnchecked", "asked"].filter((name) => name in given);
    await leave(A, WALLET, true);
    try {
        const said = await page.evaluate(([who, what, bytes, mine]) => window.readLooking(who, null, what, bytes, mine), [A, sought, size, own]);
        check(said.ok === true, `with leave, the wallet's page was answered ${JSON.stringify(said).slice(0, 300)}`);
        const mine = said.rows.find((r) => r.id === sent.id);
        check(mine, `the rows given to the page do not have the transfer: ${said.rows.map((r) => r.id.slice(0, 12)).join(", ")}`);
        check(mine.proven?.is === "proven" && mine.proven.block?.number === sent.reply.block.number && mine.proven.block.id === low(sent.reply.block.id), `of the transfer the page is told ${JSON.stringify(mine.proven)}; the node named block ${sent.reply.block.number} ${low(sent.reply.block.id)}`);
        check(said.looked.found.length === 0, `THE LIST GIVEN TO THE PAGE HOLDS THE PROOF: ${said.looked.found.join("; ").slice(0, 800)}`);
        check(never(mine).length === 0, `the row given to the page has the member(s) ${never(mine).join(", ")}`);
        const one = await page.evaluate(([who, r, what, bytes, tx]) => window.readLooking(who, r, what, bytes, tx), [A, { at: mine.at, name: mine.name }, sought, size, own]);
        check(one.ok === true && one.rows.length === 1 && one.rows[0].id === sent.id && one.rows[0].bytes === own, `asked for the one row, the page was answered ${JSON.stringify(one).slice(0, 300)}`);
        check(one.rows[0].proven?.is === "proven" && one.rows[0].proven.block.id === low(sent.reply.block.id), `of the one row the page is told ${JSON.stringify(one.rows[0].proven)}`);
        check(one.looked.found.length === 0, `THE ONE ROW GIVEN TO THE PAGE HOLDS THE PROOF: ${one.looked.found.join("; ").slice(0, 800)}`);
        check(never(one.rows[0]).length === 0, `the one row given to the page has the member(s) ${never(one.rows[0]).join(", ")}`);
        return `the page is told: proven in block ${mine.proven.block.number}${mine.proven.final ? " (final, by the node's word)" : ""}. Looked through ${said.looked.members} members of the list (${said.rows.length} rows) and ${one.looked.members} of the one row for ${sought.map(([name, bytes]) => `${name} (${bytes.length / 2} bytes)`).join(", ")}, and for anything ${size} bytes long: nothing. (The search first found all ${put.wheres.length} forms of a proof this program put in an answer.)`;
    } finally {
        await leave(A, WALLET, false);
    }
});

// ------------------------------------------------------------------ Home, as a person uses it
/**
 * A PRESS IN HOME, made where the thing is drawn, once it is at rest: the rules Home's own walks press by
 * (packages/system/MultiAuth/ui/e2e/press.mjs). `scope`: the window's page, or an app's frame in Home. What those
 * rules say of a press in a line of their own (the thing was not in the window, or something else was drawn over it)
 * is the step's failure here. Answers what the thing says.
 */
const inHome = { tag: A, presses: 0 };
const pressSeen = async (scope, selector, what) => {
    const before = reds.length;
    const label = await press(inHome, page, scope, selector, what);
    check(reds.length === before, `a person could not have pressed it as it was drawn: ${reds.at(-1)}`);
    return label;
};
const frameAt = (app) => page.frames().find((f) => f !== page.mainFrame() && f.url().startsWith(`${origin(app)}/`));
/** What a page, a frame or one thing in it says, as a person reads it: its words, a space between them. */
const wordsOf = async (scope, selector = "body") => (await scope.locator(selector).first().innerText()).replace(/\s+/g, " ").trim();
/** A whole number as Activity's page writes one: 4812345 -> "4,812,345". */
const counted = (n) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
/**
 * A LIST IN HOME IS SCROLLED AS A PERSON SCROLLS IT (a wheel, over the middle of what Home shows under its bar) until
 * the thing is whole inside it: the way of Home's own walks (packages/user/Home/ui/e2e/background.mjs). Nothing is
 * held of it here: a thing that did not come into sight is said by the press that follows.
 */
const intoSight = async (selector) => {
    for (let n = 0; n < 12; n += 1) {
        const at = await page.evaluate((one) => {
            const box = document.querySelector(one)?.getBoundingClientRect();
            const stage = document.getElementById("stage").getBoundingClientRect();
            const [top, bottom] = [Math.max(stage.top, 0), Math.min(stage.bottom, innerHeight)];
            return box ? { whole: box.top >= top && box.bottom <= bottom, by: (box.top + box.bottom) / 2 - (top + bottom) / 2, x: innerWidth / 2, y: (top + bottom) / 2 } : null;
        }, selector);
        if (!at || at.whole) return;
        await page.mouse.move(at.x, at.y);
        await page.mouse.wheel(0, at.by);
        await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
    }
};
/** How long Home takes no press on what has only just appeared, in ms (Home's signed-core.ts, `SIGNED_HOLD_MS`). */
const HOLD_MS = 1200;
/**
 * THE THING HAS STOOD WHOLE IN THE WINDOW, AT ONE PLACE, FOR `ms`: counted in the page by its own drawn frames, from
 * the first one it is seen so (a condition of what the page shows, as press.mjs's menu drawn for good is; not a pause
 * of this program's). False: it had not by `most` ms.
 */
const stoodFor = (selector, ms, most = 20000) =>
    page.evaluate(
        ([one, long, last]) =>
            new Promise((done) => {
                const end = performance.now() + last;
                let was, since; // prettier-ignore
                const frame = () => {
                    const box = document.querySelector(one)?.getBoundingClientRect();
                    const at = box && box.width > 0 && box.top >= 0 && box.bottom <= innerHeight ? `${box.x} ${box.y}` : undefined;
                    if (at === undefined || at !== was) since = at === undefined ? undefined : performance.now();
                    was = at;
                    if (since !== undefined && performance.now() - since >= long) done(true);
                    else if (performance.now() >= end) done(false);
                    else requestAnimationFrame(frame);
                };
                requestAnimationFrame(frame);
            }),
        [selector, ms, most],
    );

await step("AN APP SHOWN INSIDE HOME, AND HOME'S QUESTION: Activity's address takes the tab to Home, where Activity's page comes up at once or after the app is added by its name under \"Add an app\" and opened by its icon (the line says which); Activity then reads the log, Home asks the person in its own frame, and after \"Not now\" Activity shows nothing of the log (NOT RUN (written by reading))", async () => {
    const consoleFrom = log.length;
    await page.goto(`${origin("activity")}/`);
    await page.waitForURL((u) => u.host === `home.${root}`, { timeout: 60000 });
    // HOW ACTIVITY COMES INTO HOME: ONE OF TWO, waited for as states of Home's page, and NEITHER IS HELD AS THE RIGHT
    // ONE (it goes by where the chain says Activity's account stands). Home frames its page at its address at once; or
    // Home frames nothing and says so in its own line over the home screen, under which "Add an app" stands.
    const lineSays = async () => ((await page.locator("#stray").isVisible().catch(() => false)) ? wordsOf(page, "#stray").catch(() => "") : "");
    const rowSays = () => wordsOf(page, "#add-app-said").catch(() => "");
    let line = "";
    for (const end = Date.now() + 60000; !frameAt("activity") && !(line = await lineSays()); await page.waitForTimeout(200)) {
        if (Date.now() >= end) throw new Error(`in 60 s Home showed neither Activity's page nor a line of its own about Activity's address; it is at ${page.url()} (is the Activity package installed on this chain?)`);
    }
    let came = "Home framed Activity's page at its address, with nothing added";
    if (!frameAt("activity")) {
        // ADDED AS A PERSON ADDS AN APP: its account's name typed under "Add an app", that row's "Add" (Home asks the
        // chain about the name, and writes the account's own list), and then its icon on the home screen. (A new
        // account's apps are one screen of icons, and the one added stands at its end.)
        await pressSeen(page, "#add-app:not([hidden]) #add-app-field", 'Home: the field under "Add an app"');
        await page.keyboard.type("activity", { delay: 10 });
        await pressSeen(page, "#add-app-go", '"Add an app": "Add", with "activity" typed');
        const ICON = '#track .slot[data-key="activity"] .launch';
        await page
            .locator(ICON)
            .waitFor({ state: "visible", timeout: 60000 })
            .catch(async () => {
                throw new Error(`Home said "${line}"; "activity" was typed under "Add an app" and "Add" pressed, and 60 s later Activity has no icon on the home screen: the row says "${await rowSays()}" (is the Activity package installed on this chain?)`);
            });
        await pressSeen(page, ICON, "Home's home screen: Activity's icon");
        for (const end = Date.now() + 60000; Date.now() < end && !frameAt("activity"); ) await page.waitForTimeout(200);
        came = `Home said "${line}"; "activity" was typed under "Add an app", and "Add" and then its icon were pressed`;
    }
    const activity = frameAt("activity");
    check(activity, `Activity's page did not come up in Home (${came}); Home is at ${page.url()}`);
    // HOME'S QUESTION, in Home's own document (the app's frame has no part in it) and in Home's own words.
    await page.locator("#signed-ask-title").waitFor({ state: "visible", timeout: 30000 });
    const asked = { title: await wordsOf(page, "#signed-ask-title"), body: await wordsOf(page, "#signed-ask-body") };
    check(asked.title === "Let @activity see your activity?", `Home's question is titled "${asked.title}"`);
    check(asked.body.includes("Home / Settings / Apps"), `Home's question does not say where its switch is: "${asked.body.slice(0, 400)}"`);
    // (Something of the log: the first letters of the transfer's id, or the name of the app that sent it.)
    const ofTheLog = (text) => text.toLowerCase().includes(sent.id.slice(0, 8)) || /tokens/.test(text);
    const meanwhile = await wordsOf(activity);
    check(!ofTheLog(meanwhile), `while Home asks, Activity shows something of the log: "${meanwhile.slice(0, 200)}"`);
    // HOME TAKES NEITHER ANSWER UNTIL IT DRAWS BOTH WHOLE (they are dim for the moment it takes no press: Home's
    // signed-core.ts, `SIGNED_HOLD_MS`). A person waits for that, and so does this.
    await page.waitForFunction(() => ["signed-ask-allow", "signed-ask-not-now"].every((id) => document.getElementById(id) && getComputedStyle(document.getElementById(id)).opacity === "1"), null, { timeout: 20000 });
    const answer = await wordsOf(page, "#signed-ask-not-now");
    check(answer === "Not now", `the second answer of Home's question says "${answer}"`);
    await pressSeen(page, "#signed-ask-not-now", 'Home\'s question: "Not now"');
    await page
        .locator("#signed-ask")
        .waitFor({ state: "hidden", timeout: 20000 })
        .catch(async () => {
            throw new Error(`"Not now" was pressed, and 20 s later Home's question is still up: "${(await wordsOf(page, "#signed-ask").catch(() => "")).slice(0, 400)}"`);
        });
    // ACTIVITY, WITHOUT LEAVE: it says so in its own words, and shows nothing of the log.
    await activity.locator("h1", { hasText: "Activity has not been given leave to read what you sent." }).waitFor({ state: "visible", timeout: 30000 });
    const says = await wordsOf(activity);
    check(!ofTheLog(says), `after "Not now", Activity shows something of the log: "${says.slice(0, 200)}"`);
    if (shots) await page.screenshot({ path: `${shots}/activity-not-now.png` });
    // (What the browser's console said was not loaded while this step ran, and from where: said, and nothing is held of it.)
    const unloaded = log.slice(consoleFrom).filter((line) => line.includes("Failed to load resource"));
    const notLoaded = unloaded.length ? `; the browser's console in this step: ${unloaded.length} resource(s) not loaded (${unloaded.map((line) => line.replace(/^.*Failed to load resource: (the server responded with a status of )?/, "")).join("; ")})` : "";
    return `${came}; Home asked "${asked.title}" and said where the switch is (Home / Settings / Apps); while it asked, Activity said "${meanwhile.slice(0, 120)}"; after "Not now", Activity: "${says.slice(0, 240)}"${notLoaded}`;
});

/** What Home has, in its own words (`window.__home`) and as its page is drawn: for a line that says why a wait ran out. */
const homeHas = () =>
    page.evaluate(() => {
        const h = window.__home;
        const first = document.getElementById("desktop");
        return JSON.stringify({ welcome: h?.welcome ?? null, active: h?.active ?? null, frames: h?.frames ?? [], welcomeKnown: h?.welcomeKnown, landing: !!first && !first.hidden && first.getClientRects().length > 0, at: location.pathname + location.hash });
    });
/** A wait that ran out is the step's failure, in a line that says what was waited for and what Home has. */
const orSay = (wait, what) =>
    wait.catch(async (e) => {
        throw new Error(`${what} (${firstLine(e)}); Home has ${await homeHas().catch(() => "(not read)")}`);
    });
/**
 * WHAT STANDS IN FRONT IN HOME, waited for as ONE OF TWO STATES of Home and never as a time. THE LANDING PAGE: no app
 * in front, no welcome held (not one that waits either), Home's own first page drawn at its own address; answered as
 * "". Or A STEP OF THE WELCOME: Home's itinerary stands at an app, and that app is in front with a frame; answered as
 * the app. Neither in 30 s is the step's failure.
 */
const frontInHome = async () => {
    const stands = await orSay(
        page.waitForFunction(
            () => {
                const h = window.__home;
                const first = document.getElementById("desktop");
                const at = h?.welcome?.step?.app;
                if (at) return h.active === at && h.frames.includes(at) ? { step: at } : null;
                return h && !h.welcome && !h.active && h.welcomeKnown === "decided" && location.pathname === "/" && !location.hash && !!first && !first.hidden && first.getClientRects().length > 0 ? { step: "" } : null;
            },
            null,
            { timeout: 30000 },
        ),
        "in 30 s neither Home's landing page nor a step of a welcome stood in front",
    );
    return (await stands.jsonValue()).step;
};

await step('HOME\'S FIRST PAGE, BEFORE SETTINGS (gofractally/psibase#3293): the bar\'s network button, then "Home"; a welcome that had waited for that page is gone through by its own pages\' "Not now"; the landing page stands', async () => {
    // THE BAR'S HOME: the network's button (the bar's first), and "Home" in what drops down, drawn for good.
    if (!(await page.locator("#panel-net.open").count())) await pressSeen(page, "#net", "Home's bar: the network's button");
    await page.waitForSelector("#panel-net.open", { timeout: 30000 });
    await menuDrawnForGood(page, "#panel-net.open", "Home's network menu");
    const home = await pressSeen(page, '#panel-net.open [data-do="desktop"]:visible', 'the network menu: "Home"');
    // (The menu goes with a fade: what is pressed next is pressed with the menu gone.)
    await page.waitForFunction(() => getComputedStyle(document.getElementById("panel-net")).visibility === "hidden", null, { timeout: 20000 });
    // ONE OF TWO: the landing page, or a step of a welcome that had waited for this page. A step is answered by its own
    // page's answer that skips it (`#skip` in each app's welcome.html: "Not now", or "Continue" where the page has
    // nothing to ask), and Home goes on: to the next step, or to the landing page. (No more turns than a welcome has
    // pages, twice over: what is in front after that is said by the check below.)
    const skipped = [];
    let front = await frontInHome();
    for (let turn = 0; front && turn < 6; turn += 1) {
        const app = front;
        // (Home draws an app's frame once its page has said hello, and the page's answers answer once the browser
        // has loaded it whole: two states, of Home's page and of the app's.)
        const drawn = await orSay(page.locator(`#stage > iframe[data-app="${app}"]:not([data-waiting])`).elementHandle({ timeout: 30000 }), `Home's welcome stands at ${app}, and in 30 s Home drew no frame of its page`);
        const shown = await drawn.contentFrame();
        await orSay(shown.waitForFunction(() => document.readyState === "complete" && !!document.getElementById("skip"), null, { timeout: 30000 }), `${app}'s page of the welcome was not loaded whole, with its answer that skips, in 30 s`);
        const answer = await pressSeen(shown, "#skip", `${app}'s page of the welcome: the answer that skips it`);
        await orSay(page.waitForFunction((one) => window.__home.welcome?.step?.app !== one, app, { timeout: 30000 }), `"${answer}" was pressed on ${app}'s page of the welcome, and 30 s later Home's welcome still stands at it`);
        skipped.push(`${app}: "${answer}"`);
        front = await frontInHome();
    }
    // HELD, and nothing else of the welcome: the landing page stands.
    check(front === "", `the landing page does not stand: after ${skipped.length} answer(s) that skip (${skipped.join(", ")}), ${front}'s step of a welcome is in front`);
    if (shots) await page.screenshot({ path: `${shots}/home-first-page.png` });
    return `pressed: "${home}"; ${skipped.length ? `a welcome had waited: ${skipped.length} step${skipped.length === 1 ? "" : "s"} skipped (${skipped.join(", ")})` : "no welcome waited"}; the landing page stands`;
});

await step("THE SWITCH, WHERE THE QUESTION SAID IT IS (Home / Settings / Apps): Activity's \"Can see your activity\" is off; pressed, it is on; back in Activity, its page lists what was sent: the transfer, by what a person reads of it (NOT RUN (written by reading))", async () => {
    // HOME'S ACCOUNT MENU, drawn for good (Home draws its rows anew whenever what they say changes), then "Settings".
    if (!(await page.locator("#panel-me.open").count())) await pressSeen(page, "#me", "Home's bar: the account's button");
    await page.waitForSelector("#panel-me.open", { timeout: 30000 });
    await menuDrawnForGood(page, "#panel-me.open", "Home's account menu");
    const way = [await pressSeen(page, '#panel-me.open [data-do="me-settings"]:visible', 'the account menu: "Settings"')];
    await page.waitForSelector("#settings:not([hidden])", { timeout: 30000 });
    const pane = page.locator('#settings .st-pane[data-section="apps"]');
    if (!(await pane.isVisible().catch(() => false))) way.push(await pressSeen(page, '#settings [data-settings-go="apps"]:visible', 'Settings: the section "Apps"'));
    await pane.waitFor({ state: "visible", timeout: 30000 });
    // (The account menu goes with a fade: what is pressed next is Settings with the menu gone.)
    await page.waitForFunction(() => getComputedStyle(document.getElementById("panel-me")).visibility === "hidden", null, { timeout: 20000 });
    check(way[0].includes("Settings") && (way.length === 1 || way[1].includes("Apps")), `the way to the switch was pressed as ${JSON.stringify(way)}; Home's question said Home / Settings / Apps`);
    // THE SWITCH. An app with no line has none: that Activity has one, and that it is off, is what "Not now" wrote.
    const ROW = '#settings .signed-row[data-app="activity"]';
    const rowNow = () =>
        page.evaluate((one) => {
            const made = document.querySelector(one);
            return made ? { on: made.getAttribute("aria-checked"), says: made.innerText.replace(/\s+/g, " ").trim() } : null;
        }, ROW);
    await page.locator(ROW).waitFor({ state: "visible", timeout: 20000 });
    await intoSight(ROW);
    const off = await rowNow();
    check(off?.on === "false" && off.says.includes("Can see your activity"), `in Settings, Apps, Activity's switch says ${JSON.stringify(off)}`);
    // HOME TAKES NO PRESS ON A SWITCH THAT HAS ONLY JUST APPEARED (the supervisor refuses leave given sooner than
    // `SIGNED_HOLD_MS` after its row came into view), and nothing that is drawn says when that moment is over: a person
    // has read the row by then. So the row is seen to stand in the window for that long before it is pressed.
    check(await stoodFor(ROW, HOLD_MS + 100), "Activity's switch did not stand whole in the window, at one place, for the moment Home takes no press on it");
    await pressSeen(page, ROW, 'Settings, Apps: Activity\'s switch "Can see your activity"');
    await page.waitForFunction((one) => document.querySelector(one)?.getAttribute("aria-checked") === "true" || !!document.getElementById("signed-refused"), ROW, { timeout: 20000 });
    const on = await rowNow();
    const notKept = await page.evaluate(() => document.getElementById("signed-refused")?.textContent ?? "");
    check(on?.on === "true", `pressed, Activity's switch says ${JSON.stringify(on)}${notKept ? `, and Home says: "${notKept}"` : ""}`);
    if (shots) await page.screenshot({ path: `${shots}/settings-switch-on.png` });
    // BACK TO THE APP, by Home's bar: the network's button, and Activity's row among the open apps. (The browser's own
    // Back out of Settings ends at Home's first page, where the step before went: it is not the way back here.)
    await pressSeen(page, "#net", "Home's bar: the network's button");
    await page.waitForSelector("#panel-net.open", { timeout: 30000 });
    await menuDrawnForGood(page, "#panel-net.open", "Home's network menu");
    const back = await pressSeen(page, '#panel-net.open [data-open="activity"]:visible', "the network menu: Activity's row among the open apps");
    await page.waitForFunction(() => window.__home?.active === "activity", null, { timeout: 30000 });
    // (The menu goes with a fade: what is pressed next, in Activity's page, is pressed with the menu gone.)
    await page.waitForFunction(() => getComputedStyle(document.getElementById("panel-net")).visibility === "hidden", null, { timeout: 20000 });
    // ACTIVITY IN FRONT AGAIN. Its page reads the log again when its tab is shown again, or by a press: where it still
    // says it has no leave, its own "Ask me again" is pressed (once), and the line says so.
    const listed = () => frameAt("activity")?.locator("h1", { hasText: "Sent from this browser" });
    let again = false;
    for (const end = Date.now() + 30000; !(await listed()?.isVisible().catch(() => false)); await page.waitForTimeout(200)) {
        if (Date.now() >= end) {
            const saying = frameAt("activity") ? await wordsOf(frameAt("activity")).catch(() => "") : "(Home shows no frame of Activity)";
            throw new Error(`back in front with leave, Activity does not list what was sent in 30 s${again ? ', its "Ask me again" pressed' : ""}: "${saying.slice(0, 300)}"`);
        }
        if (!again && (await frameAt("activity")?.locator("button", { hasText: "Ask me again" }).isVisible().catch(() => false))) {
            await pressSeen(frameAt("activity"), 'button:has-text("Ask me again")', 'Activity: "Ask me again"');
            again = true;
        }
    }
    // WHAT ACTIVITY'S PAGE SHOWS, read as a person reads it: its heading, whose it says the rows are, and each line's
    // title (the first action's service and method), the line under it (the block) and what stands at its right.
    const shown = await frameAt("activity").evaluate(() => {
        const text = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
        return {
            head: text(document.querySelector("#app h1")),
            as: text(document.querySelector("#app .sub")),
            lines: [...document.querySelectorAll("#app .list a.li")].map((a) => ({ title: text(a.querySelector(".what .w")), under: text(a.querySelector(".what .s")), right: text(a.querySelector(".r")) })),
        };
    });
    const lineOf = (of) => shown.lines.find((each) => new RegExp(`^${of.actions[0].service}\\W+${of.actions[0].method}(\\W|$)`).test(each.title) && new RegExp(`^block ${counted(of.answer.block.number)}(\\D|$)`).test(each.under));
    const reads = (of) => `${of.actions[0].service} · ${of.actions[0].method}, block ${counted(of.answer.block.number)}`;
    const sentLine = lineOf(row);
    check(sentLine, `Activity's list has no line that reads ${reads(row)} (the transfer); its lines: ${JSON.stringify(shown.lines).slice(0, 800)}`);
    if (shots) await page.screenshot({ path: `${shots}/activity-with-leave.png` });
    const line = (each) => `"${each.title}, ${each.under}, ${each.right}"`;
    return `pressed: ${way.map((each) => `"${each}"`).join(", ")}; the switch said "${off.says}", off; pressed, on; brought to the front again by the bar's "${back}", Activity ${again ? 'still said it had no leave, and its "Ask me again" was pressed' : "listed what was sent with nothing pressed"}; its page: "${shown.head}", "${shown.as}", ${shown.lines.length} lines, among them ${line(sentLine)}; of what is proven its lines say ${/proven/i.test(JSON.stringify(shown.lines)) ? "something" : "nothing"}; ${inHome.presses} presses in Home, each where the thing was drawn`;
});

await step("SIGNED OUT, the log is not read, and it is kept: the wallet's page is refused, and the rows are all there for the account", async () => {
    const had = (await rowsOf(A)).length;
    await page.goto(`${origin("supervisor")}/sign-in.html?step=manage&app=${WALLET}&path=/`);
    await page.waitForSelector("#btn-forget:not([hidden])", { timeout: 30000 });
    await page.click("#btn-forget");
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 30000 });
    // (A harness page of an app nobody is signed in to: the node serves the document to anybody.)
    await harness(WALLET);
    const state = await page.evaluate(() => window.live());
    check(state.user !== A, `signed out, the wallet's page is ${JSON.stringify(state)}`);
    const said = await page.evaluate((who) => window.readLog(who), A);
    check(said.ok === false && said.code !== "no-leave", `signed out, the wallet's page was answered ${JSON.stringify(said).slice(0, 300)}`);
    const has = (await rowsOf(A)).length;
    check(has === had && has > 0, `${had} rows before the sign-out, ${has} after`);
    return `the page: ${said.code}; ${has} rows kept`;
});

// (A LAST_STEP beyond the walk's last step ended nothing early: said, so that nobody reads it as having.)
await finish(lastStep !== undefined && lastStep > passed ? `LAST_STEP=${lastStep}: the walk has ${passed} steps, and all were run.` : undefined);
