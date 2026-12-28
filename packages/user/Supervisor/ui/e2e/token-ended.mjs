// A SIGN-IN THAT ENDED WHILE ITS PAGE WAS OPEN (gofractally/psibase#2817), WALKED ON A NODE: what the node says of
// the token from then on, and what the person at the page is told and shown.
//
// HOW THE SIGN-IN ENDS HERE: THE ACCOUNT'S KEYS CHANGE ON ANOTHER DEVICE. A second browser, signed in with the same
// passkey, presses "Sign out other devices" (as manage-keys.mjs does it): the account's signing key is replaced, and
// every token made before that names nobody (the token carries the number of the account's authority as it was:
// packages/system/Transact RTransact.hpp; AuthSig.cpp). The first browser is not told, and nothing in it changes.
// NOT WALKED, AND WHY:
//   - a token that RUNS OUT: the node gives a session thirty days, and nothing a person can press shortens one;
//   - a token GIVEN UP IN THE SAME BROWSER (a sign-out in another tab): that also changes what the browser keeps, so
//     the supervisor's frame leaves the account by its own reading of the store, and the node's refusal is not the
//     road that is walked.
//
// THE FIRST BROWSER'S PAGE IS LIVE WHEN THE SIGN-IN ENDS: Home at the wallet's address (a place that needs an
// account), the supervisor's frame up and its socket to the node open. It is not loaded anew before the walk has told
// what the live page does. (What a FRESH load of such an address shows afterwards is manage-keys.mjs's to tell.)
//
// THREE WITNESSES, AND WHICH IS WHICH:
//   (a) THE NODE'S OWN ANSWER, BY THE WALK'S INSTRUMENT. Not a person's view. A window of the walk's own, of no
//       person (no cookie, no passkey), at the supervisor's origin, asks the node two things with a token the FIRST
//       BROWSER'S OWN REQUEST carried: `/common/whoami` with the token alone (the status, who the node names, and the
//       `WWW-Authenticate` header, as sent), and a socket to the events service that says the token and nothing else
//       (the close's code and reason, as sent). Both before the keys change (the token is a session) and after.
//       The message is packed by the tree's own records (src/host/codec.ts, which the supervisor's hosts pack with)
//       with the build's psio; nothing is packed by hand. THE TOKEN IS NEVER PRINTED AND IS KEPT IN NO FILE: a line
//       says where it was read and how long it is.
//       WHAT THE PLAIN REQUEST IS ANSWERED, as this walk first found it on a node: with a token that has ended,
//       `/common/whoami` is answered 200, NAMING NOBODY, with the challenge `Bearer error="invalid_token"`. The name
//       and the challenge are held; the status is told and held by nothing.
//       A SECOND SOCKET OF THE INSTRUMENT'S SPEAKS AS A HOST DOES, in the shapes host/events.ts sends and in no
//       other: the first request of every connection (the token, and the filter of the node's block event, which a
//       host always listens to), then ONE QUERY as a host sends one: a message of its own, under a number, with NO
//       TOKEN in it (the account's signing key, asked of `auth-sig`'s `/graphql`: the query this walk asks by a
//       plain request too). Before the keys change that socket is LEFT OPEN; after they changed, one more query is
//       asked on it: what a host's live socket is told at its next query. The same records pack it.
//       THE 401 THE EVENTS SERVICE GIVES A REFUSED QUERY, as the status of that query's result under its number
//       (packages/local/XEvents XEvents.hpp `tokenNotTakenStatus`), IS NOT ON A HOST'S ROADS. BY READING
//       (XEvents.cpp `refuseTokenNotTaken`) the node answers so only a message that carries the refused token AND a
//       query. A host sends no such message: its token goes in the first request, which has no query, and its
//       queries carry none. So on a host's roads the node's answer is the close, 4401.
//       TWO MORE SOCKETS OF THE INSTRUMENT'S SEND THE TOKEN WITH A QUERY, IN ONE MESSAGE. THE SUPERVISOR SENDS ITS
//       TOKEN IN A MESSAGE THAT HAS NO QUERY: its hosts in a connection's first request, with the filters
//       (host/events.ts `opened`), a page's own events alone (own-events.ts `ask`). The node has a rule of its own
//       for a token that comes WITH a query (packages/local/XEvents XEvents.hpp, "WHO A SOCKET IS, AND WHAT BECOMES
//       OF A TOKEN", 3, 4 and 7), and this walk holds the node's answer to that message. What these two sockets
//       send: a connection's first message (the token it is admitted with, and the filter of the node's block
//       event: the record a host's first request is, member for member), and A QUERY WITH ITS TOKEN: THE TOKEN AND
//       THE QUERY IN ONE MESSAGE, under a number. The same records pack them. The query is the one this walk asks
//       everywhere, of `auth-sig`, with the token it read, and it is asked again UNDER THE SAME NUMBER: the road of
//       a client that renews its sign-in and repeats its query on the connection it has.
//       ONE is opened while the token is a session (step 1: its first message and one query, the token in both) and
//       LEFT OPEN; after the keys changed the query is asked on it with the ENDED token (step 4), and again under
//       the same number with a token the node takes: in step 4 with the SECOND BROWSER'S, where the node takes
//       that one (the take that first walked this found it does: "Sign out other devices" signs that browser in
//       again with the new key, for the sign-in pages' own host: sign-in/manage.ts `rotateActive`, device.ts
//       `adoptFromVault`); else in step 8, with the token of the sign-in the first browser made anew. THE OTHER is
//       opened in step 8, admitted with the new token, and asked the same two: the ended token with the query, then
//       the new token with the query under the same number. BY READING (XEvents.cpp `recv`): a message whose token
//       is refused is refused whole, its query answered 401 under its number with the socket left as it was; the
//       next message's token is looked at by itself. AS THIS WALK FIRST FOUND IT ON A NODE, on both sockets: the
//       query with the ended token is answered 401 under its number (the body the node's reason, `invalid_token`),
//       nothing else is sent for it, and the socket stays open; the same number again with a token the node takes
//       is answered 200 under it, with one `subscribed` beside the answer.
//       WHAT OF IT IS HELD: before the keys change, the first socket's query answered 200 and no close; and the
//       whole of the SECOND socket's road (step 8). The first socket's lines after the keys changed are TOLD: the
//       mend of gofractally/psibase#3381 closes a socket whose token ended when the keys change, and that socket is
//       one; the second is made after the change and admitted with a token the node takes.
//   (b) WHAT THE PERSON'S PAGE IS TOLD AND SHOWS. The supervisor's frame under Home tells Home its state in words
//       (a `state`, posted to Home's window). The walk listens beside Home (a listener of its own for the same
//       messages; it sends nothing). A sign-in the node no longer takes has words of its own (host/failure.ts
//       `SIGN_IN_REFUSED`, host/remote.ts `SIGNED_OUT`); any other close of the frame's socket is told as
//       `lost: the connection dropped (<code> ...)`. So the words say which road the frame took. And what a person
//       sees: the words of Home's bar where the account's button is, what the wallet's place under the bar shows, and
//       where the tab is (every move of it, by the first name of the host and the path; never a query).
//       THE SAME LISTENER SITS IN THE WALLET'S PAGE under Home (a page told "no supervisor" makes a supervisor frame
//       of its own, common-lib client-plugin.ts, and that frame's words go to the wallet's window, not to Home's).
//       Of every message with a `kind` it keeps the kind, the channel, who posted it (the dock's supervisor frame,
//       another frame of the page, the page above) and when; of a `state` its words; of a `live` answer its length
//       and WHETHER THE WALK'S MEMO IS IN ITS BYTES. Nothing else of a message is kept. The walk gathers what was
//       kept four times a second: a document that goes between two looks takes its last words with it. As often,
//       it reads what the wallet's place shows, and keeps each change of those words with its time.
//   (c) THE SOCKETS OF THE FIRST BROWSER'S SHARED WORKERS, AS THE BROWSER TELLS THEM over its own protocol (a session
//       of the walk's own to each such worker: `Network.webSocket…`). The host of client plugins runs in a shared
//       worker, and the socket to the node is the worker's: no page has it. Kept of each socket: when it was made,
//       the status its opening was answered with, when it closed, and of each frame its direction and length; of a
//       frame THE NODE SENT also the type of the record in it and whether the walk's memo is in its bytes. OF A
//       FRAME THE WORKER SENT ONLY THE LENGTH IS TAKEN (its first one carries the token). THE PROTOCOL GIVES A
//       CLOSE'S TIME AND NOT ITS CODE: which close it was is said by the host's words after it ((b):
//       `not-signed-in` is the 4401's road, `lost` names any other code). OF THE ANSWER TO A PLAIN REQUEST OF A
//       WORKER'S: where it was asked (the host's first name and the path), its status, and whether it carries the
//       node's challenge `invalid_token`; nothing else of it, and nothing of the request. Where the browser lets no
//       such session be made, the lines say NOT WATCHED and why, and nothing of (c) is told. THE WATCH TOUCHES THE
//       WORKER IN ONE WAY: a worker waits at each start for whoever watches it (a
//       first start, and a start anew under the same name once the pages that held it have gone), and the walk
//       tells it to run (`watchWorkers`); each start anew is counted and told. A walk started with WORKERS=0 makes
//       no such session and touches no worker. NOT LOOKED AT: whether a session of the walk's to a worker changes
//       WHEN the browser ends a worker that no page holds.
//
// WHAT IT HOLDS (each a line of its own, hold-lines.mjs: with PLANTS=1 each is also held against its wrong
// expectation) AND WHAT IT ONLY TELLS:
//   1  the account signs up in a first browser and stands in Home at the wallet's address, the frame live as the
//      account. HELD, before the keys change, by the instrument: the node names the account for the token, sends no
//      challenge, and does not close the socket that said it (one bounded look, SOCKET_LOOK_MS); and the socket
//      that speaks as a host does is told it is subscribed, has its query answered 200 under its number, and is not
//      closed; and the socket that sends its token with its query has that query answered 200 under its number, and
//      is not closed (it is left open).
//   2  in the second browser "Sign out other devices" changes the keys. HELD: the chain has another signing key.
//   3  THE FIRST BROWSER, NOTHING PRESSED: ONE look of QUIET_LOOK_MS. A WAIT FOR SOMETHING THAT, BY READING, DOES NOT
//      COME (the node closes no socket by its own clock, and a filter the socket has goes on: XEvents.hpp). TOLD.
//   4  the instrument again, with the same token. HELD: the socket is closed with 4401 `invalid_token`; the plain
//      request's answer carries `WWW-Authenticate: Bearer error="invalid_token"`; the node no longer names the
//      account; a NEW socket that speaks as a host does is closed with 4401. TOLD: the status of that answer; what
//      that new socket was told before its close; and, of THE SOCKET LEFT OPEN SINCE STEP 1, whether it is still
//      open, what it was sent since the keys changed, and what the node does with one query alone on it (the ground
//      of gofractally/psibase#3381: nothing of it is held, and step 5 says why). TOLD AS WELL: whom the node names
//      for the newest token the SECOND browser's requests carried; and, of THE SOCKET THAT SENT ITS TOKEN WITH ITS
//      QUERY, LEFT OPEN SINCE STEP 1, whether it is still open, what it was sent since the keys changed, and what
//      the node answers the query asked on it IN ONE MESSAGE WITH THE ENDED TOKEN (and, where the second browser's
//      token is one the node takes, the same number asked again with that token).
//   5  WHAT THE LIVE PAGE IS STILL SENT (gofractally/psibase#3381), ALL TOLD, NOTHING HELD. A third person signs up
//      in a third browser and sends the account 1 of the network's token from the wallet's Send form, with a memo
//      of the walk's own. The first browser is not touched. One look of FEED_LOOK_MS at it: the frames the node
//      sent its worker's socket before and after the transfer (c), the messages its supervisor frame posted to
//      Home by channel and kind before and after (b), in how many of either the memo is, and what the wallet's
//      place shows. BY READING (packages/local/XEvents): a socket's filter keeps the account it was made with, and
//      the node looks at a socket's token only when a message comes on it; so the socket that was open when the
//      keys changed goes on being sent the account's events until it next asks something.
//      WHY NOTHING IS HELD HERE, AND WHAT WILL CHANGE: the fault is filed (gofractally/psibase#3381) and its mend is
//      decided: the node is to close such a socket when the keys change. From then on this step tells another
//      thing: nothing of the transfer reaches the first browser (no frame with the memo's words, no live answer),
//      and the frame speaks of the ended sign-in when the keys change, not when the transfer comes. A held line here
//      would be red for a decision that is made; the step tells what it finds on either side of that mend.
//   6  the person's next act ON THE LIVE PAGE (Home's account button; NOT PRESSED where the frame has spoken of the
//      sign-in by itself before), then a look of WORD_WAIT_MS at most for the frame's first word of the sign-in and
//      of AFTER_WORD_MS at most for what follows it. HELD: the frame's words to Home since the keys changed name
//      the ended sign-in, and not `lost`. THEN ONE LOOK OF AFTER_LOOK_MS WITH NOTHING PRESSED, TOLD: every state
//      said on Home's own channels, each with its time and who posted it, how often the session was said to be
//      over and how often a host said it started or is live as the account; what the wallet's own window was told;
//      the worker's sockets (c); every supervisor frame in the tab and the page it is under; and, at the look's
//      end, whether any page in the tab shows anything of the account's own under a bar that says nobody. AND THE
//      RULE, held as the walk's one OPEN line (below).
//   7  the person signs in again BY THE CONTROL THEY CAN SEE: the bar's "Sign in" (where the tab was not
//      taken to the sign-in page already), then what that page offers. HELD: Home is the account's with ANOTHER
//      token (the two are compared here and neither is printed), and the node names the account for the new one.
//      TOLD: what the sign-in page showed, what was done there, where the tab is afterwards.
//   8  THE TOKEN WITH THE QUERY, BY THE INSTRUMENT, on a NEW socket, admitted with the new token:
//      the query in one message with the ENDED token, then the same number again in one message with the new token,
//      then one look of FEED_STAY_MS with nothing sent (a wait for a close that, by reading, does not come). HELD:
//      the first is answered 401 under its number and the socket is not closed; the second is answered 200 under
//      the same number; the socket is not closed at the look's end. TOLD: what else that socket was sent; and, on
//      the socket of that kind left open since step 1 where step 4 did not ask it again, the number of step 4 again
//      with the new token, and whether that socket is open at the end.
//
// A HOST THAT SAYS "live" AS THE ACCOUNT AFTER THE SESSION WAS SAID TO BE OVER (step 6 tells how often). BY READING:
// Home, nobody's from then on, frames the wallet's page again and tells it "no supervisor" (Home ui arrive.ts
// `helloTo`); that page makes a supervisor frame of its own (common-lib client-plugin.ts `hostOnlyFrame`), which
// reads the wallet as still entered and joins the account's shared worker; the worker, with no token since the
// session's end, asks it for one and is stated THE WALLET's (the key store keeps one for each app: host/
// token-reader.ts), which is not the one it remembers as refused (host/remote.ts `retired`: one token); a host is
// started with it, and every channel there is told `starting` and `live`. "live" is that host's word before its
// socket has spoken (host/host.ts `socketWord`), not the node's. WHAT THAT HOST'S SOCKET CARRIES, AND WHEN IT ENDS,
// IS TOLD BY STEP 6 (the watch (c)), not held. A take with the watch showed: the socket is made some 40 ms after the
// session was first said to be over, NO FRAME goes on it either way (the node is told no token on it and says
// nothing on it), and it closes when that host ends, some ten seconds later, the session said to be over a second
// time; nothing follows by itself in the rest of the look. What has the worker end that host is told as far as the
// watch sees it: the answers to the worker's plain requests that carry the node's challenge, each with its time.
// NOT READ, and not walked: what the request for a plugin's file does with the node's challenge (host/deps.ts
// `loadPlugin`); what a plugin answers from the tables it keeps on the device when the node answers it nothing; and
// whether the frame would sign and send a transaction for such a host, and what the node says to the replaced key.
//
// THE RULE, AND THE WALK'S ONE OPEN LINE (open-lines.mjs, by signin-lib.mjs `openOn` / `held`;
// gofractally/psibase#3411): somebody signed out at a place that needs an account is TAKEN TO THE SIGN-IN PAGE and
// brought back; it is not an error. Held in step 6, once the frame has said the sign-in ended and Home has said whose
// it is now: the tab rests at the sign-in page (or at the vault's page that page sends it on to). Today's page does
// not do it: the line fails with the words listed, is printed as OPEN, and the walk goes on to step 7, where the
// person finds the way themselves. The day the page is mended the line holds, and the walk is red until the mark is
// taken off (open-lines.mjs). Its two wrong lists are hold lines of their own (`heldOpen`).
//
// THE CHAIN is the keeper's (production-signed-log.mjs beside this file, which starts this as its WALK and hands it
// the port; a node with no test flag, sign-up open). PSIO_JS names the folder of the build's psio (`dist/index.js` in
// it); not given, it is `build/psio-js` of the build whose command-line client the keeper names (PSIBASE).
//
//   WALK=<this file> PSIBASE_CA=<the run CA's folder> node production-signed-log.mjs <build folder> <https port>
//   [PLANTS=1: the wrong-expectation lines]
//   [WORKERS=0: no session is made to a worker; every line of (c) then says NOT WATCHED]
import fs from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

// (An account's number, by the tree's own coder: the one the pages use, as Tokens ui e2e names.mjs loads it.)
import { accountNumber } from "../../../../shared-ui/lib/account-codec.ts";
import { holdLines } from "./hold-lines.mjs";
import { openLines } from "./open-lines.mjs";
import { S, SIGN_IN, T, accounts, app, browser, buttonSays, carryOn, check, done, goesOnIn, held, numberText, openOn, person, readableName, root, signUp, spelled, step, visible, wallet, welcome } from "./signin-lib.mjs";

/** An app's page wherever it is, in Home's frame or as the tab (Home ui e2e in-home.mjs; HOME_E2E names another folder of it). */
const { appIn } = await import(new URL("in-home.mjs", process.env.HOME_E2E ?? new URL("../../../Home/ui/e2e/", import.meta.url).href).href);

/** Step 1: how long the first browser is given to stand in Home at the wallet's address as the account (a new account's first entry to Home is a round of its own). */
const ARRIVE_MS = 90000;
/** Step 3's one look: how long the first browser is watched with nothing pressed. */
const QUIET_LOOK_MS = 15000;
/** Step 5: how long the third person's transfer is given to be applied (the wallet's own word, "Sent"). */
const SENT_MS = 45000;
/** Step 5's one look: how long the first browser is watched, nothing pressed, after the transfer was applied. */
const FEED_LOOK_MS = 20000;
/** Step 6: how long after the act the frame's first word of the sign-in is looked for. */
const WORD_WAIT_MS = 30000;
/** Step 6: how long after that word Home is given to say whose it is now, or the tab to leave. */
const AFTER_WORD_MS = 30000;
/** Step 6's one look after that, with nothing pressed: what goes on by itself is told. */
const AFTER_LOOK_MS = 60000;
/** How many of a list's lines a telling prints before it says how many more there are. */
const TOLD_MOST = 60;
/** The instrument: how long its own socket is watched for a close after it said the token. */
const SOCKET_LOOK_MS = 8000;
/** Step 8: how long the new socket that sent the token with the query is watched, nothing sent, after its last answer (a wait for a close that, by reading, does not come). */
const FEED_STAY_MS = 3000;
/** How many hold lines a whole walk makes: 8 in step 1, 1 in step 2, 5 in step 4, 1 and the open line's two wrong lists in step 6, 2 in step 7, 4 in step 8. */
const HOLDS_WHOLE = 23;

const here = path.dirname(fileURLToPath(import.meta.url));
const HOME = `${S}://home.${root}`;
const SUPERVISOR = `${S}://supervisor.${root}`;
const EVENTS = `${S === "https" ? "wss" : "ws"}://x-events.${root}/subscribe`;
const CHALLENGE = 'Bearer error="invalid_token"';
/** The words of Home's bar where nobody is signed in (Home ui arrive.ts `SIGN_CALL`). */
const SIGN_CALL = "Sign in";

// THE RECORDS OF THE EVENTS SOCKET, AS THE TREE DECLARES THEM (src/host/codec.ts `socketCodec`: what the
// supervisor's hosts pack with), with the build's psio. That file names psio by ONE import, of the source
// the build fetches; the walk takes the file's text and gives that one import the build's psio. Where the
// import does not stand there exactly once, nothing is started. NOT RUN (written by reading).
const psioDir = process.env.PSIO_JS ?? (process.env.PSIBASE ? path.resolve(process.env.PSIBASE, "../../../build/psio-js") : undefined);
if (!psioDir || !fs.existsSync(path.join(psioDir, "dist/index.js"))) {
    console.error(`token-ended.mjs: the build's psio is not at ${psioDir ?? "(PSIO_JS and PSIBASE are both unset)"}/dist/index.js: the walk packs its one message with it. Nothing was started.`);
    process.exit(2);
}
const PSIO_SOURCE = '"../../../../../../external/psio/js/src/index"';
const recordsText = stripTypeScriptTypes(fs.readFileSync(path.join(here, "../src/host/codec.ts"), "utf8")).split(PSIO_SOURCE);
if (recordsText.length !== 2) {
    console.error(`token-ended.mjs: src/host/codec.ts names psio ${recordsText.length - 1} time(s) as ${PSIO_SOURCE}, where the walk expects once: it cannot give the records the build's psio. Nothing was started.`);
    process.exit(2);
}
const { socketCodec: codec, BLOCK_EVENT_BIT, KIND_UI } = await import(`data:text/javascript;base64,${Buffer.from(recordsText.join(JSON.stringify(pathToFileURL(path.join(psioDir, "dist/index.js")).href))).toString("base64")}`);

// WHAT A HOST SAYS ON ITS SOCKET, IN THE SHAPES host/events.ts SENDS AND NO OTHER (the instrument's second socket):
//   - EVERY CONNECTION'S FIRST REQUEST (`opened`): who everything after is read as, and one filter for each service
//     the host listens to. A host with no listener registered has the one it always has: the node's block event (the
//     transaction service's, the block event's bit, of the kind `ui`).
//   - A QUERY, as `sendQuery` packs one that has no door: a number of its own, the service's number, the target
//     `/graphql` and the query's text. It carries NO TOKEN: a host says its token once, in the first request.
// The query is the one this walk asks by a plain request already (`signingKey`: the account's signing key, of the
// service `auth-sig`); it goes to another door the day that service answers no GraphQL.
const TRANSACT = "transact";
const KEY_SERVICE = "auth-sig";
const keyQuery = (name) => `{ account(name: "${name}") { active { key seq } } }`;
/** The numbers the instrument's queries go under: the one asked at a socket's opening, and the one asked later on the socket that was kept. */
const SUB_FIRST = 1;
const SUB_LATER = 2;
const hostFirst = (token) => Array.from(codec.pack({ token, subscribe: [{ service: accountNumber(TRANSACT), mask: BLOCK_EVENT_BIT, kinds: KIND_UI }] }));
const hostQuery = (sub, name) => Array.from(codec.pack({ query: { sub, service: accountNumber(KEY_SERVICE), target: "/graphql", body: keyQuery(name) } }));

// THE `feed` NAMES BELOW ARE THE INSTRUMENT'S SOCKETS THAT SEND THE TOKEN WITH A QUERY, and what they send:
//   - A CONNECTION'S FIRST MESSAGE (at its opening): the token the socket is admitted with, and the filter of the
//     node's block event. It is the record a host's first request is, member for member.
//   - A QUERY WITH ITS TOKEN: THE TOKEN AND THE QUERY IN ONE MESSAGE: a number, the service's number, a target and
//     a body. (No `mask` and no `kinds`: host/codec.ts `pack` gives a query neither.)
// The header says which query it is, and the number it is asked again under.
const feedFirst = hostFirst;
const feedQuery = (token, sub, name) => Array.from(codec.pack({ token, query: { sub, service: accountNumber(KEY_SERVICE), target: "/graphql", body: keyQuery(name) } }));
/** The numbers the queries that come with their token go under: at the kept socket's opening; on the kept socket with the ended token AND AGAIN with a token the node takes; the same two on the new socket. */
const SUB_FEED_FIRST = 3;
const SUB_FEED_KEPT = 4;
const SUB_FEED_NEW = 5;
/** The names the instrument's two sockets that send the token with a query are kept under in the walk's window. */
const FEED_KEPT = "kept";
const FEED_NEW = "new";

const lines = holdLines({ whole: HOLDS_WHOLE });
const { hold } = lines;
/** What was found, said before anything is held of it: a line that then fails has it above. */
const told = (line) => console.log(`     TOLD: ${line}`);

const C = readableName("te1");
/** The third person, who sends the account a transfer once its keys have changed (step 5). */
const E = readableName("te3");
accounts({ C, E });
/** That transfer's memo: words of the walk's own, looked for in what the first browser is sent. */
const MEMO = `ended walk ${C}`;

/** THE RULE's line (the header): open for gofractally/psibase#3411, failing with these words. */
const TAKEN = "taken-to-sign-in";
const OPEN = { [TAKEN]: { issue: "3411", says: [/the tab was not taken to the sign-in page/] } };
openOn(OPEN);
/**
 * `held` (signin-lib.mjs) for the open line, AND ITS TWO WRONG LISTS, each a hold line judged by a list of its own
 * (open-lines.mjs `openLines`), which leaves the run's list as it is: the same failure against a list that names
 * other words (`otherWords`) does not come back open ("NOT AS LISTED"), and the line as if it held, against the
 * walk's own list, does not either ("NO LONGER OPEN"). As manage-keys.mjs `heldOpen` has them.
 */
const heldOpen = (id, ok, what, otherWords) => {
    held(id, ok, what);
    hold(`the open line ${id}, failing as it does, against a list that says ${otherWords.map(String).join(", ")}: whether it comes back open`, !!openLines({ [id]: { ...OPEN[id], says: otherWords } }).judge(id, ok ? [] : [what]).open, false, true);
    hold(`the open line ${id}, were it to hold, against the walk's own list: whether it comes back open`, !!openLines(OPEN).judge(id, []).open, false, true);
};

const text = async (tab) => (await tab.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
/** An address as a line says it: the first name of its host and its path. NEVER A QUERY, and never a fragment. */
const placeOfUrl = (url) => {
    try {
        const at = new URL(url);
        return `${at.host.split(".")[0]}${at.pathname}`;
    } catch {
        return "(no address)";
    }
};
const placeOf = (tab) => placeOfUrl(tab.url());
const SIGN_IN_PLACE = placeOfUrl(SIGN_IN);
const atHome = (tab) => {
    try {
        const at = new URL(tab.url());
        return at.host === `home.${root}` && !at.pathname.startsWith("/common/");
    } catch {
        return false;
    }
};
/** Every move of `p`'s tab since its step began (signup-steps.mjs `visited`), each as a place; one that follows itself is said once. */
const moves = (p) => p.visited.map(placeOfUrl).filter((place, i, all) => place !== all[i - 1]);
/**
 * What Home says of itself (Home ui main.ts `window.__home`): the account signed in ("nobody"; "not known yet" until
 * the node has answered), who this device's supervisor says the dock is, and the app in front.
 */
const homeSays = async (tab) => {
    if (!atHome(tab)) return { account: "(the tab is not at Home)", device: "not said", front: "none" };
    const said = await tab
        .evaluate(() => ({ known: window.__home?.account !== undefined, account: window.__home?.account ?? null, device: window.__home?.device ?? null, front: window.__home?.active ?? null }))
        .catch(() => undefined);
    if (!said) return { account: "(Home's page did not answer)", device: "not said", front: "none" };
    return { account: !said.known ? "not known yet" : said.account ? spelled(said.account) : "nobody", device: said.device === null ? "not said" : said.device === "" ? "nobody" : spelled(said.device), front: said.front ?? "none" };
};
/** The words of Home's bar where the account's button is, as a person reads them. */
const barSays = async (tab) => (atHome(tab) ? (await tab.locator("#me").innerText({ timeout: 2000 }).catch(() => "(no such button)")).replace(/\s+/g, " ").trim() || "(no words)" : "(the tab is not at Home)");
/** What the place of `name`'s page under Home's bar shows: the text of its frame, cut short; undefined: the tab has no frame of that app. */
const shownIn = async (tab, name) => {
    const frame = tab.frames().find((f) => {
        try {
            return f !== tab.mainFrame() && new URL(f.url()).host === `${name}.${root}`;
        } catch {
            return false;
        }
    });
    if (!frame) return undefined;
    return (await frame.locator("body").innerText({ timeout: 2000 }).catch(() => "")).replace(/\s+/g, " ").trim().slice(0, 200) || "(no words)";
};
/** The frames under the tab's page, each as a place, each once. */
const framesUnder = (tab) => [...new Set(tab.frames().filter((f) => f !== tab.mainFrame()).map((f) => placeOfUrl(f.url())))];
const hostOf = (url) => {
    try {
        return new URL(url).host;
    } catch {
        return "";
    }
};
/** EVERY frame of the supervisor's in the tab, each with the page it is under: one line for each, none left out. */
const supervisorFrames = (tab) =>
    tab
        .frames()
        .filter((f) => !f.isDetached() && hostOf(f.url()) === `supervisor.${root}`)
        .map((f) => `${placeOfUrl(f.url())} under ${f.parentFrame() ? placeOfUrl(f.parentFrame().url()) : "no page"}`);
/** The wallet's page under Home, as a frame; undefined: the tab has none. */
const walletFrame = (tab) => tab.frames().find((f) => f.parentFrame() === tab.mainFrame() && !f.isDetached() && hostOf(f.url()) === `${wallet}.${root}`);
/**
 * WHAT OF THE ACCOUNT'S OWN ANY PAGE IN THE TAB SHOWS, read off the screen's text: for each frame, whether the
 * account's name is in its words and whether an amount is (digits with four decimals, as the wallet writes one).
 * One line.
 */
const ownShown = async (tab) => {
    const found = [];
    for (const f of tab.frames()) {
        if (f.isDetached()) continue;
        const says = (await f.locator("body").innerText({ timeout: 2000 }).catch(() => "")).replace(/\s+/g, " ");
        const name = says.includes(C);
        const amount = /\d[\d,]*\.\d{4}\b/.exec(says)?.[0];
        if (name || amount) found.push(`${placeOfUrl(f.url())}${f === tab.mainFrame() ? " (Home's own page)" : ""}: ${[name ? `the name ${C}` : "", amount ? `an amount ("${says.slice(Math.max(0, says.indexOf(amount) - 24), says.indexOf(amount) + amount.length + 8).trim()}")` : ""].filter(Boolean).join(" and ")}`);
    }
    return found.length ? `SHOWN OF THE ACCOUNT'S OWN: ${found.join("; ")}` : `NOTHING OF THE ACCOUNT'S OWN IS SHOWN: no page in the tab has the name ${C} or an amount in its words`;
};
/** What a person at `tab` sees and where they are, in one line. */
const seenAt = async (tab) => {
    const home = await homeSays(tab);
    const place = await shownIn(tab, wallet);
    return `the tab is at ${placeOf(tab)}; Home says it is ${home.account === "nobody" ? "nobody's" : `${home.account}'s`} (this device's supervisor: ${home.device}; in front: ${home.front}); the bar's account control says "${await barSays(tab)}"; the wallet's place ${place === undefined ? "has no frame of the wallet" : `shows "${place}"`}; frames under the page: ${framesUnder(tab).join(", ") || "none"}`;
};

// ------------------------------------------------------------------ (a) the instrument
/** What a token says of itself: whose it is, as the walk names the account. */
const subOf = (token) => {
    try {
        return spelled(JSON.parse(Buffer.from(String(token).split(".")[1], "base64url").toString("utf8")).sub);
    } catch {
        return undefined;
    }
};
/** The tokens the own requests of a browser carried, for each browser the walk watches (the first; the second from its making), newest last: whose each says it is, and where it was read. NEVER PRINTED. */
const carried = new Map();
const carriedBy = (p) => carried.get(p) ?? carried.set(p, []).get(p);
const watchTokens = (p) =>
    void p.context.on("request", (r) => {
        try {
            const at = new URL(r.url());
            if (at.host !== root && !at.host.endsWith(`.${root}`)) return;
            const where = `${at.host.split(".")[0]}${at.pathname}`;
            const mine = carriedBy(p);
            const bearer = /^Bearer (\S+)$/.exec(r.headers().authorization ?? "")?.[1];
            if (bearer) mine.push({ value: bearer, sub: subOf(bearer), from: `the Authorization header of its request to ${where}`, at: Date.now() });
            if (r.method() === "POST" && at.pathname === "/common/set-host-cookie") {
                const value = JSON.parse(r.postData() ?? "null")?.value;
                if (typeof value === "string" && value) mine.push({ value, sub: subOf(value), from: `the body of its request to ${where}`, at: Date.now() });
            }
            if (mine.length > 400) mine.splice(0, mine.length - 400);
        } catch {
            // (A request that is not of this shape carries nothing the walk reads.)
        }
    });
/** `name`'s newest token that a request of `p`'s browser carried since `since`; where none was seen, the session cookie the browser keeps for Home's host, and the line says so. */
const tokenOf = async (p, name, since = 0) => {
    const own = carriedBy(p).filter((t) => t.sub === name && t.at >= since).at(-1);
    if (own) return own;
    const cookie = (await p.context.cookies(`${HOME}/`)).find((c) => c.name === "__Host-SESSION");
    return cookie?.value && subOf(cookie.value) === name ? { value: cookie.value, sub: name, from: "the cookie the browser keeps for Home's host (the walk saw NO REQUEST of this browser that carried one)", at: Date.now() } : undefined;
};
/** The walk's own window: of no person. Made at the first asking. */
let tool;
const instrument = async () => {
    if (!tool) {
        tool = await (await browser.newContext()).newPage();
        const answer = await tool.goto(`${SUPERVISOR}/common/chainid`);
        check(answer?.status() === 200, `the walk's own window was answered ${answer?.status()} at supervisor/common/chainid`);
    }
    return tool;
};
/**
 * One message a socket of the instrument's was sent, as the walk reads it: its type; of a `result` its status and its
 * number (and, where the status is not 200 and the body is short, the body's words: the node's reason); of `events`
 * their number.
 */
const readOf = (m) => {
    try {
        const one = codec.unpack(Uint8Array.from(m.bytes ?? []).buffer);
        if (one.type === "result") {
            const words = one.status !== 200 && one.body.length <= 64 ? `: "${Buffer.from(one.body).toString("utf8").replace(/[^\x20-\x7e]/g, "?")}"` : "";
            return { at: m.at, type: one.type, sub: one.sub, answer: `${one.status} under ${one.sub}`, line: `result ${one.status} under ${one.sub} (${one.body.length} bytes${words})` };
        }
        return { at: m.at, type: one.type, line: one.type === "events" || one.type === "gap" ? `${one.type} under ${one.sub}` : one.type };
    } catch {
        return { at: m.at, type: "a message that is not the socket's record", line: "a message that is not the socket's record" };
    }
};
/** What the answer to a plain request with a token says: its status, the challenge on it, whom the node names. */
const whoOf = (who) => {
    let named;
    try {
        named = JSON.parse(who.body ?? "null")?.account;
    } catch {
        named = undefined;
    }
    return { status: who.status ?? `no answer (${who.error})`, challenge: who.challenge ?? null, names: typeof named === "string" && named ? spelled(named) : "nobody" };
};
/** THE PLAIN REQUEST ALONE, with `token`: what the node answers it (`whoOf`). No socket is made. */
const whoSays = async (token) => {
    const page = await instrument();
    return whoOf(
        await page.evaluate(
            (token) =>
                fetch("/common/whoami", { headers: { Authorization: `Bearer ${token}` }, credentials: "omit", cache: "no-store" }).then(
                    async (r) => ({ status: r.status, challenge: r.headers.get("www-authenticate"), body: (await r.text()).slice(0, 200) }),
                    (e) => ({ error: String(e) }),
                ),
            token,
        ),
    );
};
/**
 * THE NODE'S OWN ANSWER for `token`: the plain request; the socket that says the token alone; and A SOCKET THAT
 * SPEAKS AS A HOST DOES (`hostFirst`, then `hostQuery` under `SUB_FIRST`: two messages, sent at its opening as
 * host/events.ts `opened` sends them). `keep`: that last socket is LEFT OPEN in the walk's window when the look is
 * over, for `keptSays`.
 */
const nodeSays = async (token, keep = false) => {
    const bytes = Array.from(codec.pack({ token }));
    const page = await instrument();
    const said = await page.evaluate(
        async ({ token, bytes, host, keep, events, look }) => {
            const who = await fetch("/common/whoami", { headers: { Authorization: `Bearer ${token}` }, credentials: "omit", cache: "no-store" }).then(
                async (r) => ({ status: r.status, challenge: r.headers.get("www-authenticate"), body: (await r.text()).slice(0, 200) }),
                (e) => ({ error: String(e) }),
            );
            /** A socket that sends `first` at its opening, each as one message, and is looked at until it closes, `look` at most. */
            const socketThatSays = (first, kept) =>
                new Promise((resolve) => {
                    const got = { opened: false, sent: [], messages: [], closed: null };
                    let ws;
                    try {
                        ws = new WebSocket(events);
                    } catch (e) {
                        return resolve({ ...got, error: String(e) });
                    }
                    ws.binaryType = "arraybuffer";
                    if (kept) window.__tokenEndedKept = { ws, got };
                    const over = setTimeout(() => {
                        resolve({ ...got, messages: [...got.messages] });
                        if (!kept) ws.close();
                    }, look);
                    ws.onopen = () => {
                        got.opened = true;
                        for (const one of first) {
                            ws.send(new Uint8Array(one));
                            got.sent.push(one.length);
                        }
                    };
                    ws.onmessage = (m) => got.messages.push({ at: Date.now(), bytes: m.data instanceof ArrayBuffer ? Array.from(new Uint8Array(m.data)) : null });
                    ws.onclose = (e) => {
                        clearTimeout(over);
                        got.closed = { code: e.code, reason: e.reason, at: Date.now() };
                        resolve({ ...got, messages: [...got.messages] });
                    };
                });
            const [socket, asHost] = await Promise.all([socketThatSays([bytes], false), socketThatSays(host, keep)]);
            return { who, socket, asHost };
        },
        { token, bytes, host: [hostFirst(token), hostQuery(SUB_FIRST, C)], keep, events: EVENTS, look: SOCKET_LOOK_MS },
    );
    const of = (socket) => {
        const messages = (socket.messages ?? []).map(readOf);
        return {
            opened: socket.opened,
            sent: socket.sent ?? [],
            messages,
            subscribed: messages.some((m) => m.type === "subscribed"),
            answers: messages.filter((m) => m.type === "result").map((m) => m.answer),
            close: socket.closed ? socket.closed.code : "not closed",
            reason: socket.closed ? socket.closed.reason : null,
        };
    };
    return { ...whoOf(said.who), ...of(said.socket), host: of(said.asHost) };
};
/**
 * THE SOCKET `nodeSays` LEFT OPEN (it spoke as a host does, with a token that was a session then): what came on it
 * since `from`, whether it is still open, and WHAT THE NODE DOES WITH ONE QUERY ALONE ON IT NOW (`hostQuery` under
 * `SUB_LATER`; no token in it, as a host sends a query). One look of SOCKET_LOOK_MS at most; then it is closed.
 */
const keptSays = async (from) => {
    const said = await tool.evaluate(
        async ({ query, look }) => {
            const kept = window.__tokenEndedKept;
            if (!kept) return undefined;
            const { ws, got } = kept;
            const before = { at: Date.now(), open: ws.readyState === 1, closed: got.closed };
            if (before.open) ws.send(new Uint8Array(query));
            await new Promise((resolve) => {
                if (got.closed) return resolve();
                const over = setTimeout(resolve, look);
                ws.addEventListener("close", () => {
                    clearTimeout(over);
                    resolve();
                });
            });
            const out = { before, messages: [...got.messages], closed: got.closed };
            if (!got.closed) ws.close();
            return out;
        },
        { query: hostQuery(SUB_LATER, C), look: SOCKET_LOOK_MS },
    );
    if (!said) return { line: "THE INSTRUMENT KEPT NO SOCKET" };
    const messages = said.messages.map(readOf).filter((m) => m.at >= from);
    const until = messages.filter((m) => m.at < said.before.at);
    const after = messages.filter((m) => m.at >= said.before.at);
    const line = !said.before.open
        ? `it was NO LONGER OPEN when the query was to be asked (${said.before.closed ? closeLine(said.before.closed, said.before.at) : "the browser says it is not open, and told no close"}), so nothing was asked on it; before that it had been sent ${until.length} message(s) [${tally(until.map((m) => m.line))}]`
        : `it was STILL OPEN ${Math.round((said.before.at - from) / 1000)} s on, and had been sent ${until.length} message(s) in that time [${tally(until.map((m) => m.line))}]; then ONE QUERY ALONE was asked on it (number ${SUB_LATER}, no token in the message): it was sent ${after.length ? most(after.map((m) => `${m.line} ${since(m.at, said.before.at)}`)) : "nothing"}, and ${said.closed ? `was ${closeLine(said.closed, said.before.at)}` : `was not closed in ${SOCKET_LOOK_MS / 1000} s`}`;
    return { open: said.before.open, close: said.closed ? said.closed.code : "not closed", answers: after.filter((m) => m.type === "result").map((m) => m.answer), line };
};
const closeOf = (n) => (n.close === "not closed" ? `was not closed in ${SOCKET_LOOK_MS / 1000} s` : `was closed with ${n.close} "${n.reason}"`);
const socketLine = (n) => `its own socket ${n.opened ? `opened, SENT the token alone (${n.sent[0]} bytes packed)` : "DID NOT OPEN"}, was told ${n.messages.length ? n.messages.map((m) => m.line).join(", ") : "nothing"}, and ${closeOf(n)}`;
/** The socket that spoke as a host does: what it sent (lengths only: the first request carries the token), what it was told, how it ended. */
const hostLine = (n) =>
    `ITS SOCKET THAT SPOKE AS A HOST DOES ${n.opened ? `opened, SENT the host's first request (the token and the block event's filter, ${n.sent[0]} bytes packed) and then one query with no token (number ${SUB_FIRST}, ${n.sent[1]} bytes)` : "DID NOT OPEN"}, was told ${n.messages.length ? tally(n.messages.map((m) => m.line)) : "nothing"}, and ${closeOf(n)}`;
const nodeLine = (n) => `the node answered the plain request ${n.status}, naming ${n.names}, with WWW-Authenticate ${JSON.stringify(n.challenge)}; ${socketLine(n)}; ${hostLine(n.host)}`;
/** A close as a line says it: its code, its reason, and when (since `zero`). */
const closeLine = (closed, zero) => `closed with ${closed.code} "${closed.reason}" ${since(closed.at, zero)}`;

// THE INSTRUMENT'S SOCKETS THAT SEND THE TOKEN WITH A QUERY (`feedFirst`, `feedQuery`). Each stays in the
// walk's window under a name until it is closed there (`feedClose`) or the node closes it: a conversation on one goes
// over several steps. The walk reads what one was sent as it comes, and unpacks it here.
/** A socket made in the walk's window and kept there under `key`; `first` is sent at its opening, each as one message. Nothing is waited for. */
const feedOpen = async (key, first) =>
    (await instrument()).evaluate(
        ({ key, first, events }) => {
            const got = { opened: false, sent: [], messages: [], closed: null, error: null };
            const all = (window.__tokenEndedFeed ??= {});
            all[key] = { ws: undefined, got };
            try {
                const ws = new WebSocket(events);
                ws.binaryType = "arraybuffer";
                all[key].ws = ws;
                ws.onopen = () => {
                    got.opened = true;
                    for (const one of first) {
                        ws.send(new Uint8Array(one));
                        got.sent.push(one.length);
                    }
                };
                ws.onmessage = (m) => got.messages.push({ at: Date.now(), bytes: m.data instanceof ArrayBuffer ? Array.from(new Uint8Array(m.data)) : null });
                ws.onclose = (e) => (got.closed = { code: e.code, reason: e.reason, at: Date.now() });
            } catch (e) {
                got.error = String(e);
            }
        },
        { key, first, events: EVENTS },
    );
/** The socket kept under `key`, as it stands: whether it opened and is open, how it closed, what it sent (lengths only), how many messages it was sent, and those from the `from`th on. Undefined: none is kept under that name. */
const feedRead = async (key, from = 0) =>
    (await instrument()).evaluate(
        ({ key, from }) => {
            const kept = window.__tokenEndedFeed?.[key];
            if (!kept) return undefined;
            const { ws, got } = kept;
            return { at: Date.now(), opened: got.opened, open: ws?.readyState === 1, error: got.error, sent: [...got.sent], n: got.messages.length, messages: got.messages.slice(from), closed: got.closed };
        },
        { key, from },
    );
/**
 * ONE LOOK at the socket kept under `key`, from its `from`th message on: until `over` says so of what came in the
 * look, or the socket is closed, `ms` at most. Gives how the socket stands at the look's end, and what came in it,
 * each message as `readOf` reads one.
 */
const feedLook = async (key, from, over, ms = SOCKET_LOOK_MS) => {
    const messages = [];
    for (const end = Date.now() + ms; ; ) {
        const now = await feedRead(key, from + messages.length);
        if (!now) return undefined;
        messages.push(...now.messages.map(readOf));
        if (over(messages) || now.closed || now.error || Date.now() >= end) return { ...now, messages };
        // (Between two looks: the walk's own window is asked again a tenth of a second later.)
        await tool.waitForTimeout(100);
    }
};
const answeredUnder = (sub) => (messages) => messages.some((m) => m.type === "result" && m.sub === sub);
/**
 * ONE MESSAGE on the socket kept under `key`, where it is open (`message`: a query with its token), and
 * the look after it, which ends when the node has answered under `sub` or closed the socket (`feedLook`). `asked`:
 * whether the message was sent. Undefined: no socket is kept under that name.
 */
const feedAsk = async (key, sub, message) => {
    const page = await instrument();
    const start = await page.evaluate(
        ({ key, message }) => {
            const kept = window.__tokenEndedFeed?.[key];
            if (!kept) return undefined;
            const { ws, got } = kept;
            const open = ws?.readyState === 1;
            const from = got.messages.length;
            if (open) {
                ws.send(new Uint8Array(message));
                got.sent.push(message.length);
            }
            return { at: Date.now(), open, from, closed: got.closed };
        },
        { key, message },
    );
    if (!start) return undefined;
    if (!start.open) return { asked: false, at: start.at, closed: start.closed, messages: [] };
    return { messages: [], ...(await feedLook(key, start.from, answeredUnder(sub))), asked: true, at: start.at, bytes: message.length };
};
const feedClose = async (key) => (await instrument()).evaluate((key) => void window.__tokenEndedFeed?.[key]?.ws?.close(), key);
/** The answers that came in a look at one of these sockets, each as its status under its number, in order. */
const feedAnswers = (seen) => (seen?.messages ?? []).filter((m) => m.type === "result").map((m) => m.answer);
/** How one of these sockets stood at a look's end, as a hold line has it: the code of its close, "not closed", or "not open" (it never opened, or the browser told no close). */
const feedClosed = (seen) => (seen?.closed ? seen.closed.code : seen?.open ? "not closed" : "not open");
/** How one of these sockets stood at a look's end, as a line. `zero`: the moment a close's time is told from; none: no time is told. */
const feedStands = (seen, zero) =>
    seen.closed
        ? zero === undefined
            ? `it was closed with ${seen.closed.code} "${seen.closed.reason}"`
            : `it was ${closeLine(seen.closed, zero)}`
        : seen.open
          ? "it was NOT CLOSED"
          : seen.error
            ? `it could not be made (${seen.error.slice(0, 80)})`
            : "the browser says it is not open, and told no close";
/** What the opening of one of these sockets came to, as a line: what it sent (lengths only: both messages carry the token), what it was told, how it stands. `query`: the number of the query sent with it, if one was. */
const feedOpenLine = (seen, query) =>
    !seen
        ? "THE INSTRUMENT MADE NO SUCH SOCKET"
        : `${seen.opened ? `it opened, SENT its first message (the token it is admitted with and the block event's filter, ${seen.sent[0]} bytes packed)${query === undefined ? "" : ` and then ONE MESSAGE WITH THE TOKEN AND A QUERY (number ${query}, ${seen.sent[1]} bytes)`}` : "IT DID NOT OPEN"}, was told ${seen.messages.length ? tally(seen.messages.map((m) => m.line)) : "nothing"}; ${feedStands(seen)}`;
/** What one asking on one of these sockets came to, as a line. `withWhat`: which token went in the message with the query. */
const feedAskLine = (asked, sub, withWhat) => {
    if (!asked) return "THE INSTRUMENT KEEPS NO SUCH SOCKET";
    if (!asked.asked) return `NOTHING WAS ASKED: the socket was NO LONGER OPEN (${asked.closed ? closeLine(asked.closed, asked.at) : "the browser says it is not open, and told no close"})`;
    const result = asked.messages.find((m) => m.type === "result" && m.sub === sub);
    const beside = asked.messages.filter((m) => m !== result);
    return `ONE MESSAGE, ${withWhat} AND THE QUERY under number ${sub} (${asked.bytes} bytes packed): ${result ? `THE NODE ANSWERED ${result.line} ${since(result.at, asked.at)}` : `NO ANSWER under ${sub} in ${SOCKET_LOOK_MS / 1000} s`}; beside that the socket was sent ${beside.length ? tally(beside.map((m) => m.line)) : "nothing"}; ${feedStands(asked, asked.at)}`;
};

// ------------------------------------------------------------------ (b) what the frame tells Home
/** Every `state` the supervisor's frame told Home's window, as the walk gathered them, in order. */
const heard = [];
/** EVERY message with a `kind` that Home's window or the wallet's was posted, as the walk gathered them (the header, (b), says what is kept of one). */
const posted = [];
/** How much of each window's list the walk has: by window, the list's own mark (a document made anew has another) and how far it was read. */
const read = new Map();
/** Beside Home, in its window, and in the wallet's page under it: the same messages each takes, kept for the walk. It sends nothing. */
const listenBesideHome = (p) =>
    p.context.addInitScript(
        ({ memo, walletName }) => {
            const top = window.top === window;
            const where = top && location.host.startsWith("home.") ? "home" : !top && location.host.startsWith(`${walletName}.`) ? "wallet" : undefined;
            if (!where) return;
            const box = (window.__tokenEndedWalk = { mark: `${Date.now()}-${Math.random()}`, said: [], over: 0 });
            window.addEventListener("message", (event) => {
                const payload = event.data?.payload;
                const kind = payload && typeof payload === "object" ? payload.kind : undefined;
                if (typeof kind !== "string") return;
                // WHO POSTED IT, as the browser has it: a frame of this page (the dock's supervisor frame has the dock's mark), or the page above.
                const frame = [...document.querySelectorAll("iframe")].find((f) => f.contentWindow === event.source);
                const via = frame ? (frame.dataset.dock === "1" ? "the dock's supervisor frame" : `this page's frame "${frame.id || "(no id)"}"`) : !top && event.source === window.parent ? "the page above" : "another window";
                const one = { at: Date.now(), where, from: event.origin, via, channel: String(event.data.channel ?? ""), kind: kind.slice(0, 40) };
                if (kind === "state" && payload.state && typeof payload.state === "object") {
                    const state = payload.state;
                    Object.assign(one, { service: String(state.service ?? ""), status: String(state.status ?? ""), reason: String(state.reason ?? "").slice(0, 200), user: String(state.user ?? "") });
                }
                if (kind === "live") {
                    // (Read before the page hands the bytes on: its length, and whether the memo's words are in it. Nothing is kept of it.)
                    const answer = payload.answer;
                    const bytes = answer instanceof Uint8Array ? answer : answer instanceof ArrayBuffer ? new Uint8Array(answer) : undefined;
                    if (bytes) {
                        let text = "";
                        for (let i = 0; i < bytes.length; i += 8192) text += String.fromCharCode.apply(null, bytes.subarray(i, i + 8192));
                        Object.assign(one, { bytes: bytes.length, memo: text.includes(memo) });
                    }
                }
                if (box.said.length < 20000) box.said.push(one);
                else box.over++;
            });
        },
        { memo: MEMO, walletName: wallet },
    );
const gatherFrom = async (frame, where) => {
    const had = read.get(where) ?? { mark: "", n: 0 };
    const got = await frame
        .evaluate((had) => {
            const box = window.__tokenEndedWalk;
            return box ? { mark: box.mark, n: box.said.length, said: box.said.slice(box.mark === had.mark ? had.n : 0), over: box.over } : undefined;
        }, had)
        .catch(() => undefined);
    if (!got) return;
    read.set(where, { mark: got.mark, n: got.n });
    for (const one of got.said) {
        posted.push(one);
        if (one.where === "home" && one.kind === "state" && one.from === SUPERVISOR) heard.push(one);
    }
};
/** One gathering at a time: each begins where the one before ended. */
let gathering = Promise.resolve();
const gather = (tab) =>
    (gathering = gathering
        .then(async () => {
            if (!atHome(tab)) return;
            await gatherFrom(tab, "home");
            const under = walletFrame(tab);
            if (under) await gatherFrom(under, "wallet");
        })
        .catch(() => undefined));
const byTime = (a, b) => a.at - b.at;
/** A moment as a line says it: so many ms after `zero`, or before it. */
const since = (at, zero) => (at >= zero ? `+${at - zero} ms` : `${zero - at} ms before`);
/** An origin as a line says it: the first name of its host. */
const nameOf = (origin) => hostOf(origin).split(".")[0] || "(no origin)";
/** How often each of `list`'s lines is there, as one line: `a ×2, b ×1`; "none" for an empty list. */
const tally = (list) => {
    const counts = new Map();
    for (const one of list) counts.set(one, (counts.get(one) ?? 0) + 1);
    return [...counts].map(([what, n]) => `${what} ×${n}`).join(", ") || "none";
};
/** `list`'s lines as one, TOLD_MOST of them at most, and how many more there are. */
const most = (list) => (list.length > TOLD_MOST ? `${list.slice(0, TOLD_MOST).join("; ")}; AND ${list.length - TOLD_MOST} MORE` : list.join("; ") || "none");
/** What the supervisor posted Home's window from `from` until `to`, by channel and kind, as one line; and in how many `live` answers the memo is. */
const postedToHome = (from, to = Infinity) => {
    const said = posted.filter((one) => one.where === "home" && one.from === SUPERVISOR && one.at >= from && one.at < to);
    const lives = said.filter((one) => one.kind === "live");
    return { n: said.length, lives: lives.length, memo: lives.filter((one) => one.memo === true).length, line: tally(said.map((one) => `${one.channel || "(no channel)"} ${one.kind}`)) };
};
/** A state as a line: its channel, its words, as whom, when (since `zero`), and who posted it. */
const stateLine = (s, zero) => `${s.channel || "(no channel)"}${s.service && s.service !== s.channel ? ` (${s.service})` : ""}: ${s.status}${s.reason ? ` "${s.reason.slice(0, 70)}"` : ""} as ${s.user ? spelled(s.user) : "nobody"} (+${s.at - zero} ms, by ${s.via} of ${nameOf(s.from)})`;
/** The road a state's words name: the ended sign-in's own, `lost`, another word, or none (a state with no reason). */
const roadOf = (state) => {
    if (/^(not-signed-in: the network no longer takes this sign-in|signed-out: the network no longer takes this sign-in; sign in again)/.test(state.reason)) return "the ended sign-in";
    if (/^lost\b/.test(state.reason)) return "lost";
    return state.reason ? state.reason.split(":")[0].slice(0, 40) : undefined;
};
/** The states told since `mark`, each once in the order first said: the app, the status, the reason, as whom. */
const wordsSince = (mark) => {
    const said = [];
    for (const s of heard.filter((one) => one.at >= mark)) {
        const line = `${s.service || s.channel}: ${s.status}${s.reason ? ` "${s.reason}"` : ""} as ${s.user ? spelled(s.user) : "nobody"} (+${s.at - mark} ms)`;
        if (!said.some((before) => before.replace(/ \(\+\d+ ms\)$/, "") === line.replace(/ \(\+\d+ ms\)$/, ""))) said.push(line);
    }
    return said;
};
/** WHAT THE WALLET'S PLACE SHOWED, each time its words were other than at the look before (as often as the walk gathers). */
const shownLog = [];
/** One look at it at a time, in the order asked. */
let sampling = Promise.resolve();
const sample = (tab) =>
    (sampling = sampling
        .then(async () => {
            const says = atHome(tab) ? ((await shownIn(tab, wallet)) ?? "(no frame of the wallet)") : "(the tab is not at Home)";
            if (shownLog.at(-1)?.says !== says && shownLog.length < 400) shownLog.push({ at: Date.now(), says });
        })
        .catch(() => undefined));
/** The wallet's place from `from` on, as one line: what it showed then, and each change since with its time since `zero`. */
const shownSince = (from, zero = from) => {
    const had = shownLog.filter((s) => s.at < from).at(-1);
    const changes = shownLog.filter((s) => s.at >= from).map((s) => `${since(s.at, zero)}: "${s.says.slice(0, 150)}"`);
    return `${had ? `it showed "${had.says.slice(0, 150)}"` : "it was not looked at before"}; ${changes.length ? `then, as the walk saw it change: ${most(changes)}` : "the walk saw no change of it"}`;
};
/** Looks at what the frame tells Home in `p`'s tab until `over` says so, `ms` at most. Gives whether it did. */
const look = async (p, ms, over = () => false) => {
    for (const end = Date.now() + ms; ; ) {
        await gather(p.page);
        await sample(p.page);
        if (await over()) return true;
        if (Date.now() >= end) return false;
        await p.page.waitForTimeout(250);
    }
};

// ------------------------------------------------------------------ (c) the sockets of the first browser's shared workers
/** How the watch stands: "watched", or why it is not. */
let watch = "not begun";
/** The first browser's shared workers the walk has a session to, by that session: which it is, when it was first seen, when it ended. */
const workers = new Map();
/** What the browser said of those workers' sockets, in order (the header, (c), says what is kept of a frame). */
const wire = [];
/** What the browser said of the answers to those workers' PLAIN requests, in order: where asked, the status, whether with the node's challenge. */
const answers = [];
/**
 * A session of the walk's own to every shared worker of `p`'s browser, from here on. The browser's own session is
 * asked for it, by the protocol's older way of speaking to a target (a message carried inside a message): the
 * browser library gives a walk no session to a shared worker. Whatever fails here is said (`watch`) and ends
 * nothing.
 */
const watchWorkers = async (p) => {
    if (process.env.WORKERS === "0") return void (watch = "NOT WATCHED: the walk was started with WORKERS=0");
    try {
        const mine = (await p.cdp.send("Target.getTargetInfo")).targetInfo.browserContextId;
        const all = await browser.newBrowserCDPSession();
        let asked = 0;
        const say = (sessionId, method) => all.send("Target.sendMessageToTarget", { sessionId, message: JSON.stringify({ id: ++asked, method, params: {} }) }).catch(() => undefined);
        // A WORKER THAT WAITS AT ITS START FOR WHOEVER WATCHES IT IS TOLD TO RUN, each time it starts. The browser
        // library has every new target wait for it and frees a shared worker by leaving it; with this session on the
        // worker that leaving frees nothing. Found by this walk's first two takes with the watch, each red at step 1
        // with "the frame said nothing": first the worker never ran its first line; then, told to run once, it ran,
        // and THE WORKER THE BROWSER STARTED ANEW UNDER THE SAME NAME (the page before had gone; the browser keeps
        // the session on it and says `Inspector.targetReloadedAfterCrash`) waited again. The watch is asked for
        // before the worker is told to run, so its first socket is seen. To a worker that does not wait, the word
        // is nothing; it is also said once a second to every worker watched, so that none waits longer than that
        // where the browser's word of a new start does not come.
        const run = async (sessionId) => {
            await say(sessionId, "Network.enable");
            await say(sessionId, "Runtime.runIfWaitingForDebugger");
        };
        setInterval(() => {
            for (const sessionId of workers.keys()) void say(sessionId, "Runtime.runIfWaitingForDebugger");
        }, 1000).unref();
        all.on("Target.receivedMessageFromTarget", ({ sessionId, message }) => {
            const worker = workers.get(sessionId);
            // (Only the socket's own events and the answers to plain requests are opened; of a request the worker SENT, nothing is: it carries the token.)
            if (!worker || typeof message !== "string") return;
            if (message.includes('"method":"Inspector.targetReloadedAfterCrash"')) {
                worker.anew.push(Date.now());
                return void run(sessionId);
            }
            // (OF A PLAIN REQUEST'S ANSWER: where it was asked, its status, and whether it carries the node's challenge. Nothing else of it is kept.)
            if (message.includes('"method":"Network.responseReceived"')) {
                try {
                    const { response } = JSON.parse(message).params;
                    const challenge = Object.entries(response.headers ?? {}).find(([name]) => name.toLowerCase() === "www-authenticate")?.[1];
                    answers.push({ at: Date.now(), worker: worker.n, to: placeOfUrl(String(response.url)), status: response.status, challenge: /invalid_token/.test(String(challenge ?? "")) });
                    if (answers.length > 20000) answers.splice(0, answers.length - 20000);
                } catch {
                    // (An answer that is not of this shape says nothing the walk reads.)
                }
                return;
            }
            if (!message.includes('"method":"Network.webSocket')) {
                if (message.includes('"error"') && message.includes(`"id":${worker.asked}`)) worker.refused = true;
                return;
            }
            try {
                const { method, params } = JSON.parse(message);
                const one = { at: Date.now(), worker: worker.n, socket: String(params.requestId) };
                if (method === "Network.webSocketCreated") wire.push({ ...one, what: "made", to: placeOfUrl(String(params.url).replace(/^ws/, "http")) });
                else if (method === "Network.webSocketHandshakeResponseReceived") wire.push({ ...one, what: "answered", status: params.response?.status });
                else if (method === "Network.webSocketClosed") wire.push({ ...one, what: "closed" });
                else if (method === "Network.webSocketFrameError") wire.push({ ...one, what: "failed", why: String(params.errorMessage ?? "").slice(0, 80) });
                // (OF A FRAME THE WORKER SENT, ITS LENGTH AND NOTHING ELSE: its first one carries the token.)
                else if (method === "Network.webSocketFrameSent") wire.push({ ...one, what: "sent", bytes: Math.floor((String(params.response?.payloadData ?? "").length * 3) / 4) });
                else if (method === "Network.webSocketFrameReceived") {
                    const bytes = params.response?.opcode === 2 ? Buffer.from(String(params.response.payloadData ?? ""), "base64") : Buffer.from(String(params.response?.payloadData ?? ""), "utf8");
                    let type;
                    try {
                        type = String(codec.unpack(Uint8Array.from(bytes).buffer).type);
                    } catch {
                        type = "not the socket's record";
                    }
                    wire.push({ ...one, what: "received", bytes: bytes.length, type, memo: bytes.includes(MEMO) });
                }
                if (wire.length > 20000) wire.splice(0, wire.length - 20000);
            } catch {
                // (A message that is not of this shape says nothing the walk reads.)
            }
        });
        const attach = async (info) => {
            if (info.type !== "shared_worker" || [...workers.values()].some((w) => w.target === info.targetId)) return;
            // (WHOSE BROWSER: only the first browser's workers are watched. Where the browser does not say, the worker is watched and the line says so.)
            if (info.browserContextId && info.browserContextId !== mine) return;
            const said = `${info.title ?? ""} ${info.url ?? ""}`;
            const which = said.includes(`:${C}`) || said.includes(`:${numberText(C)}`) ? `the host of ${C}` : said.includes("psibase-client-host") ? "a host of another account or of nobody" : `a worker at ${placeOfUrl(info.url ?? "").replace(/-[\w-]{6,}\.js$/, ".js")}`;
            try {
                const { sessionId } = await all.send("Target.attachToTarget", { targetId: info.targetId, flatten: false });
                const worker = { n: workers.size + 1, target: info.targetId, which: `${which}${info.browserContextId ? "" : " (the browser does not say whose browser it is of)"}`, at: Date.now(), asked: ++asked, anew: [] };
                workers.set(sessionId, worker);
                await all.send("Target.sendMessageToTarget", { sessionId, message: JSON.stringify({ id: worker.asked, method: "Network.enable", params: {} }) });
                await say(sessionId, "Inspector.enable");
                await say(sessionId, "Runtime.runIfWaitingForDebugger");
            } catch (e) {
                watch = `NOT WATCHED: no session to a shared worker could be made (${String(e?.message ?? e).split("\n")[0].slice(0, 160)})`;
            }
        };
        all.on("Target.targetCreated", ({ targetInfo }) => void attach(targetInfo));
        all.on("Target.targetDestroyed", ({ targetId }) => {
            for (const w of workers.values()) if (w.target === targetId) w.ended = Date.now();
        });
        watch = "watched";
        await all.send("Target.setDiscoverTargets", { discover: true });
    } catch (e) {
        watch = `NOT WATCHED: the browser's own session could not be asked (${String(e?.message ?? e).split("\n")[0].slice(0, 160)})`;
    }
};
/**
 * WHAT THE BROWSER SAID OF THE WORKERS' SOCKETS from `from` until `to`, as one line: each worker there is, and each
 * socket that was made, sent or received a frame, or closed in that time, with its times since `zero`. `split`: a
 * moment inside that time; the frames the node sent are then counted before and after it.
 */
const wireSaid = (from, to = Infinity, zero = from, split = undefined) => {
    if (watch !== "watched") return watch;
    if (!workers.size) return "the browser named no shared worker of the first browser: nothing was watched";
    const lines = [];
    for (const w of workers.values()) {
        const mine = wire.filter((e) => e.worker === w.n);
        // (A socket of this time: first heard of before its end, and not closed before it began. One that stood open and silent is one too.)
        const sockets = [...new Set(mine.map((e) => e.socket))].filter((id) => {
            const of = mine.filter((e) => e.socket === id);
            const closed = of.find((e) => e.what === "closed");
            return of[0].at < to && (!closed || closed.at >= from);
        });
        const said = sockets.map((id) => {
            const of = mine.filter((e) => e.socket === id);
            const made = of.find((e) => e.what === "made");
            const answered = of.find((e) => e.what === "answered");
            const closed = of.find((e) => e.what === "closed");
            const failed = of.find((e) => e.what === "failed");
            const inTime = of.filter((e) => e.at >= from && e.at < to);
            const got = inTime.filter((e) => e.what === "received");
            const withMemo = got.find((e) => e.memo);
            const gotLine = (list) => `${list.length} frame(s)${list.length ? ` [${tally(list.map((e) => e.type))}; ${list.reduce((sum, e) => sum + e.bytes, 0)} bytes; the memo's words in ${list.filter((e) => e.memo).length}${list.includes(withMemo) ? `, the first of them ${since(withMemo.at, zero)}` : ""}]` : ""}`;
            const sent = inTime.filter((e) => e.what === "sent");
            return `a socket ${made ? `made ${since(made.at, zero)} to ${made.to}` : "made before the watch saw it"}${answered ? ` (its opening answered ${answered.status} ${since(answered.at, zero)})` : " (NO ANSWER to its opening was seen)"}: in this time the worker sent ${sent.length} frame(s)${sent.length ? ` (${sent.slice(0, 12).map((e) => `${e.bytes} bytes`).join(", ")}${sent.length > 12 ? ", …" : ""}; lengths only)` : ""} and the node sent ${split === undefined ? gotLine(got) : `${gotLine(got.filter((e) => e.at < split))} BEFORE and ${gotLine(got.filter((e) => e.at >= split))} AFTER`}; ${failed ? `it failed ${since(failed.at, zero)} ("${failed.why}"); ` : ""}${closed ? `closed ${since(closed.at, zero)}` : "not closed"}`;
        });
        const anew = w.anew.filter((at) => at >= from && at < to);
        lines.push(`worker ${w.n}, ${w.which}, first seen ${since(w.at, zero)}${w.refused ? ", WHICH REFUSED THE WATCH (its sockets are not told)" : ""}, STARTED ANEW by the browser ×${anew.length} in this time${anew.length ? ` (${anew.map((at) => since(at, zero)).join(", ")})` : ""}${w.ended ? `, ended ${since(w.ended, zero)}` : ", not ended"}: ${said.length ? most(said) : "no socket open, made or closed in this time"}`);
    }
    return lines.join(" | ");
};
/**
 * WHAT THE BROWSER SAID OF THE ANSWERS TO THE WORKERS' PLAIN REQUESTS since `from`, as one line: how many, by place
 * and status, and each that carried the node's challenge `invalid_token`, with its time since `zero`. (By reading,
 * host/remote.ts: such an answer is what has the worker ask its pages for a token.)
 */
const answersSaid = (from, zero = from) => {
    if (watch !== "watched") return watch;
    const inTime = answers.filter((a) => a.at >= from);
    if (!inTime.length) return "the browser told no answer to a plain request of a worker's in this time";
    const challenged = inTime.filter((a) => a.challenge);
    return `${inTime.length} answer(s) [${most(tally(inTime.map((a) => `${a.to} ${a.status}`)).split(", "))}]; WITH THE NODE'S CHALLENGE \`invalid_token\`: ${challenged.length}${challenged.length ? ` (${most(challenged.map((a) => `worker ${a.worker}: ${a.to}, ${a.status}, ${since(a.at, zero)}`))})` : ""}`;
};
/** The sockets the first browser's own PAGES made (not its workers'), as the browser library tells them: where to, when, when closed. */
const pageSockets = [];
const watchPageSockets = (p) => {
    const on = (tab) =>
        void tab.on("websocket", (socket) => {
            const one = { at: Date.now(), to: placeOfUrl(socket.url().replace(/^ws/, "http")) };
            pageSockets.push(one);
            socket.on("close", () => (one.closed = Date.now()));
        });
    for (const tab of p.context.pages()) on(tab);
    p.context.on("page", on);
};
const pageSocketsSaid = (from, zero = from) => most(pageSockets.filter((s) => s.at >= from || (s.closed ?? Infinity) >= from).map((s) => `to ${s.to}, made ${since(s.at, zero)}, ${s.closed ? `closed ${since(s.closed, zero)}` : "not closed"}`));

// ------------------------------------------------------------------ the second browser's part (manage-keys.mjs)
const manage = async (page, name) => {
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${name}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
};
/** Answers the vault's page when it asks for the passkey's password, until `over` says the step is done. */
const withPassword = async (p, password, over) => {
    for (const end = Date.now() + 90000; ; ) {
        if (Date.now() > end) throw new Error(`not done in 90 s; the page says: ${(await text(p.page)).slice(0, 300)}`);
        if (await over()) return;
        if (await visible(p.page, "#fb-ask:not([hidden]) #fb-input")) {
            await p.page.fill("#fb-input", password);
            await p.page.click('#fb-form button[type="submit"]');
        } else if (await visible(p.page, "#view-password:not([hidden]) #pw-input")) {
            await p.page.fill("#pw-input", password);
            await p.page.click('#pw-form button[type="submit"]');
        }
        await p.page.waitForTimeout(300);
    }
};
const signingKey = async (p, name) => {
    const r = await p.context.request.post(`${S}://${KEY_SERVICE}.${root}/graphql`, { headers: { "Content-Type": "application/graphql" }, data: keyQuery(name) });
    return (await r.json()).data.account.active;
};

// ------------------------------------------------------------------ the walk
// (The first browser. Its passkey works with a password, which is the part that travels to the second: manage-keys.mjs.)
const began = Date.now();
const c = await person("C", false);
watchTokens(c);
await listenBesideHome(c);
await watchWorkers(c);
watchPageSockets(c);
let d;
/** The token the first browser held before the keys changed. Never printed. */
let ended;
/** The token the first browser holds once it has signed in again (step 7). Never printed. */
let renewed;
/** Step 4's second asking on the socket left open that sends its token with its query, where it was made there (with the second browser's token); else step 8 makes it. */
let keptAgain;
let keyBefore;
/** Where the first browser stood when its sign-in ended: Home at the wallet's address. */
let stood;
/** When "Sign out other devices" was pressed in the second browser, and when its page said the keys had changed. */
let outAt;
let changedAt;

await step(c, `${C} signs up in a first browser and stands in Home at the wallet's address, the supervisor's frame under Home live as ${C}; BY THE INSTRUMENT, before anything changes: the node names ${C} for the token this browser's own request carried, sends no challenge, and leaves the socket that said it open`, async () => {
    await c.page.goto(`${SIGN_IN}?app=${wallet}&path=%2F`);
    await welcome(c.page);
    await signUp(c, C, { host: `${wallet}.${root}` });
    check(c.password, "the passkey's password was not shown");
    keyBefore = await signingKey(c, C);
    const mark = Date.now();
    await c.page.goto(`${HOME}/@${wallet}/`);
    const live = () => heard.some((s) => s.at >= mark && s.status === "live" && spelled(s.user) === C);
    check(
        await look(c, ARRIVE_MS, async () => live() && (await homeSays(c.page)).account === C && (await shownIn(c.page, wallet)) !== undefined),
        `the first browser does not stand in Home at the wallet's address as ${C} with the frame live ${ARRIVE_MS / 1000} s later: ${await seenAt(c.page)}; the tab moved by ${moves(c).join(" > ") || "nothing"}; the frame said ${wordsSince(mark).join("; ") || "nothing"}; the sockets of the first browser's workers since the walk began: ${wireSaid(began, Infinity, began)}`,
    );
    stood = placeOf(c.page);
    ended = await tokenOf(c, C);
    check(ended, `no token of ${C} was read in the first browser: no request of it carried one, and it keeps no session cookie for Home's host`);
    // (The socket that speaks as a host does is LEFT OPEN here: step 4 asks one more query on it once the keys have changed.)
    const node = await nodeSays(ended.value, true);
    told(`the token (${ended.value.length} characters, not printed) was read from ${ended.from}; ${nodeLine(node)}`);
    hold(`BEFORE the keys change, the plain request with the token: whom the node names`, node.names, C, "nobody");
    hold(`BEFORE the keys change, the plain request with the token: the challenge on its answer`, node.challenge, null, CHALLENGE);
    hold(`BEFORE the keys change, the socket that said the token alone: its close`, node.close, "not closed", 4401);
    hold(`BEFORE the keys change, the socket that spoke as a host does: whether the node said it is subscribed`, node.host.subscribed, true, false);
    hold(`BEFORE the keys change, the socket that spoke as a host does: the answers to its query, each as its status under its number`, node.host.answers, [`200 under ${SUB_FIRST}`], [`401 under ${SUB_FIRST}`]);
    hold(`BEFORE the keys change, the socket that spoke as a host does: its close`, node.host.close, "not closed", 4401);
    // THE SOCKET THAT SENDS ITS TOKEN WITH ITS QUERY (the header): opened while the token is a session, with its
    // first message and one query, THE TOKEN IN BOTH, and LEFT OPEN: step 4 asks on it (and step 8, where step 4
    // could not ask twice).
    await feedOpen(FEED_KEPT, [feedFirst(ended.value), feedQuery(ended.value, SUB_FEED_FIRST, C)]);
    const feed = await feedLook(FEED_KEPT, 0, answeredUnder(SUB_FEED_FIRST));
    told(`THE INSTRUMENT'S SOCKET THAT SENDS THE TOKEN WITH A QUERY, opened with the token while it is a session and LEFT OPEN: ${feedOpenLine(feed, SUB_FEED_FIRST)}`);
    hold(`BEFORE the keys change, the socket that sent its token with its query: the answers to the query that came in one message with the token, each as its status under its number`, feedAnswers(feed), [`200 under ${SUB_FEED_FIRST}`], [`401 under ${SUB_FEED_FIRST}`]);
    hold(`BEFORE the keys change, the socket that sent its token with its query: its close`, feedClosed(feed), "not closed", 4401);
    return `${await seenAt(c.page)}; the frame said ${wordsSince(mark).join("; ")}; signing key #${keyBefore.seq} on the chain. TOLD, THE SOCKETS OF THE FIRST BROWSER'S WORKERS since the walk began (times since then): ${wireSaid(began, Infinity, began)}`;
});

await step(c, `in a SECOND browser, signed in to with the same passkey, "Sign out other devices" changes ${C}'s keys; the first browser is not touched`, async () => {
    d = goesOnIn(await person("D", false));
    // (The tokens this browser's own requests carry are read too: step 4 tells what the node says of the newest.)
    watchTokens(d);
    for (const credential of (await c.cdp.send("WebAuthn.getCredentials", { authenticatorId: c.authenticatorId })).credentials) await d.cdp.send("WebAuthn.addCredential", { authenticatorId: d.authenticatorId, credential });
    await d.page.goto(`${SIGN_IN}?app=${wallet}&path=%2F`);
    await welcome(d.page);
    await d.page.fill("#start-name", C);
    await buttonSays(d.page, "Log in");
    await d.page.click("#btn-create");
    await carryOn(d, C, { host: `${wallet}.${root}`, password: c.password });
    await manage(d.page, C);
    outAt = Date.now();
    await d.page.locator('#view-manage button:has-text("Sign out other devices")').first().click({ timeout: T });
    await withPassword(d, c.password, async () => ((await d.page.locator("#mg-notice").innerText().catch(() => "")) ?? "").includes("Other devices can no longer sign"));
    changedAt = Date.now();
    const now = await signingKey(d, C);
    hold(`whether the chain has the signing key ${C} had before "Sign out other devices"`, now.key === keyBefore.key, false, true);
    return `signing key #${now.seq} on the chain, another than #${keyBefore.seq}`;
});

await step(c, `THE FIRST BROWSER, NOTHING PRESSED: one look of ${QUIET_LOOK_MS / 1000} s at Home and at what the frame tells it (a wait for something that, by reading, does not come: the node closes no socket by its own clock)`, async () => {
    const mark = Date.now();
    await look(c, QUIET_LOOK_MS);
    const said = wordsSince(mark);
    const to = postedToHome(mark);
    return `TOLD: in ${QUIET_LOOK_MS / 1000} s the frame told Home ${said.length ? said.join("; ") : "nothing"}, and posted it ${to.n} message(s) of any kind (${to.line}); ${await seenAt(c.page)}; the tab moved by ${moves(c).join(" > ") || "nothing"}. THE SOCKETS OF THE FIRST BROWSER'S WORKERS in this time: ${wireSaid(mark)}`;
});

await step(c, `BY THE INSTRUMENT, the same token after the keys changed: the node closes the socket that says it with 4401 "invalid_token", marks the plain request's answer with the challenge, and no longer names ${C} for it`, async () => {
    const node = await nodeSays(ended.value);
    told(nodeLine(node));
    hold(`AFTER the keys changed, the socket that said the token alone: the code of its close`, node.close, 4401, "not closed");
    hold(`AFTER the keys changed, the socket that said the token alone: the reason of its close`, node.reason, "invalid_token", "");
    hold(`AFTER the keys changed, the plain request with the token: the challenge on its answer`, node.challenge, CHALLENGE, null);
    hold(`AFTER the keys changed, the plain request with the token: whether the node still names ${C}`, node.names === C, false, true);
    // A NEW SOCKET THAT SPEAKS AS A HOST DOES, with the ended token: its first request has a token and no query, so
    // the node closes it (XEvents.cpp `refuseTokenNotTaken`). The code is held. WHAT IT WAS TOLD BEFORE THE CLOSE IS
    // TOLD AND HELD BY NOTHING: the query that follows the first request is a message of its own with no token in it.
    hold(`AFTER the keys changed, a NEW socket that spoke as a host does with the token: the code of its close`, node.host.close, 4401, "not closed");
    // THE SOCKET LEFT OPEN SINCE STEP 1, which the node took the token on while it was a session: TOLD, HELD BY
    // NOTHING. Today the node looks at such a socket's token when the socket next asks for something (XEvents.cpp,
    // where a message has a subscribe or a query and no token), so it stays open, is sent what it subscribed to, and
    // is closed at the query. The mend of gofractally/psibase#3381 that is decided has the node close it when the
    // keys change: the line then says it was no longer open, and with what the node closed it.
    const kept = await keptSays(changedAt);
    told(`THE INSTRUMENT'S SOCKET THAT SPOKE AS A HOST DOES BEFORE THE KEYS CHANGED AND WAS LEFT OPEN, since the keys changed: ${kept.line}`);
    // THE SECOND BROWSER'S OWN SIGN-IN, the one "Sign out other devices" was pressed in: TOLD. Its token was made
    // when it signed in, before the press. Whether the node takes it now says whether the walk holds, here, a token
    // the node takes.
    const second = await tokenOf(d, C);
    const secondSays = second ? await whoSays(second.value) : undefined;
    told(
        `THE SECOND BROWSER (the one "Sign out other devices" was pressed in): ${
            second
                ? `the newest token of ${C} that its own requests carried (${second.value.length} characters, not printed; read from ${second.from}; carried ${second.at < changedAt ? `${Math.round((changedAt - second.at) / 1000)} s BEFORE` : `${Math.round((second.at - changedAt) / 1000)} s AFTER`} its page said the keys had changed): the node answers the plain request with it ${secondSays.status}, naming ${secondSays.names}, with WWW-Authenticate ${JSON.stringify(secondSays.challenge)}`
                : `the walk read NO token of ${C} in it`
        }`,
    );
    // THE SOCKET THAT SENT ITS TOKEN WITH ITS QUERY, LEFT OPEN SINCE STEP 1 (the header): TOLD, HELD BY NOTHING. The
    // query is asked on it IN ONE MESSAGE WITH THE ENDED TOKEN. By reading (XEvents.cpp `recv`): a message that
    // brings a token has that token looked at, whatever token the socket holds; refused with a query, the query is
    // answered 401 under its number and the socket is left as it was. (The mend of gofractally/psibase#3381 that is
    // decided closes such a socket when the keys change: the line then says it was no longer open.)
    const sinceChange = ((await feedRead(FEED_KEPT))?.messages ?? []).map(readOf).filter((m) => m.at >= changedAt);
    const refused = await feedAsk(FEED_KEPT, SUB_FEED_KEPT, feedQuery(ended.value, SUB_FEED_KEPT, C));
    told(`THE SOCKET THAT SENT ITS TOKEN WITH ITS QUERY, opened with the token before the keys changed and LEFT OPEN: since the keys changed it had been sent ${sinceChange.length} message(s) [${tally(sinceChange.map((m) => m.line))}]. THE QUERY ON IT WITH THE ENDED TOKEN: ${feedAskLine(refused, SUB_FEED_KEPT, "THE ENDED TOKEN")}`);
    if (secondSays?.names === C) {
        keptAgain = await feedAsk(FEED_KEPT, SUB_FEED_KEPT, feedQuery(second.value, SUB_FEED_KEPT, C));
        told(`THE SAME NUMBER AGAIN ON THAT SOCKET, with the second browser's token, which the node takes: ${feedAskLine(keptAgain, SUB_FEED_KEPT, "THE SECOND BROWSER'S TOKEN")}`);
    } else told(`THE SAME NUMBER IS NOT ASKED AGAIN HERE: the walk holds no token the node takes until the first browser has signed in again (step 8 asks it then, on this socket where it is still open)`);
    return `${socketLine(node)}; ${hostLine(node.host)}; TOLD: the plain request was answered ${node.status}, naming ${node.names}, with WWW-Authenticate ${JSON.stringify(node.challenge)}`;
});

await step(c, `WHAT THE LIVE PAGE IS STILL SENT (gofractally/psibase#3381), TOLD AND HELD BY NOTHING (the mend that is decided, the node closing the socket when the keys change, will turn what is told here to NOT RECEIVED): a THIRD person signs up in a third browser and sends ${C} 1 of the network's token from the wallet's Send form, after ${C}'s keys changed; the first browser, NOTHING PRESSED, is looked at for ${FEED_LOOK_MS / 1000} s after the wallet said "Sent"`, async () => {
    await gather(c.page);
    const shownBefore = await shownIn(c.page, wallet);
    // (What the first browser is told, and what its wallet's place shows, while the third person is at it: gathered as it comes.)
    const keep = setInterval(() => {
        void gather(c.page);
        void sample(c.page);
    }, 250);
    let pressed;
    try {
        const e = goesOnIn(await person("E", false));
        await e.page.goto(`${SIGN_IN}?app=${wallet}&path=%2F`);
        await welcome(e.page);
        await signUp(e, E, { host: `${wallet}.${root}` });
        const inHome = appIn(e.page, wallet, root);
        const page = inHome.asPage();
        await page.goto(`${HOME}/@${wallet}/send`);
        await inHome.shown({ ms: ARRIVE_MS });
        // (Where the wallet did not come up at its Send form, the form is opened as a person opens it: the wallet's own two links.)
        const form = () =>
            page.waitForSelector("#send-to", { timeout: 15000 }).then(
                () => true,
                () => false,
            );
        if (!(await form())) {
            await page.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true }).click({ timeout: T });
            await page.locator('main [data-testid="actions"]').getByRole("link", { name: "Send", exact: true }).click({ timeout: T });
            await page.waitForSelector("#send-to", { timeout: T });
        }
        await page.fill("#send-to", C);
        await page.fill("#send-amount", "1");
        await page.fill("#send-memo", MEMO);
        await page.waitForSelector('form button[type="submit"]:not([disabled])', { timeout: T });
        pressed = Date.now();
        await page.locator("main").getByRole("button", { name: "Send", exact: true }).click({ timeout: T });
        // APPLIED: the wallet's own word ("Sent"), or its page gone on to the token's own screen. REFUSED: "Could not send", with its reason.
        let sent = false;
        let says = "";
        for (const end = Date.now() + SENT_MS; !sent && Date.now() < end; await e.page.waitForTimeout(200)) {
            const toasts = (await page.locator("[data-sonner-toast]").allInnerTexts().catch(() => [])).map((t) => t.replace(/\s+/g, " ").trim());
            says = toasts.join(" | ");
            if (toasts.some((t) => t.includes("Could not send"))) break;
            sent = toasts.some((t) => /\bSent\b/.test(t)) || new URL(page.url()).pathname.startsWith("/token/");
        }
        check(sent, `the third person's transfer was not applied in ${SENT_MS / 1000} s: the wallet's page says "${says.slice(0, 300) || (await text(e.page)).slice(-300)}"`);
    } finally {
        clearInterval(keep);
    }
    const sentAt = Date.now();
    goesOnIn(c);
    await look(c, FEED_LOOK_MS);
    const before = postedToHome(changedAt, pressed);
    const after = postedToHome(pressed);
    const got = wire.filter((e) => e.what === "received" && e.at >= pressed);
    const memoFrames = got.filter((e) => e.memo).length;
    const states = posted
        .filter((one) => one.kind === "state" && one.at >= pressed)
        .sort(byTime)
        .map((s) => `${s.where === "wallet" ? "to the wallet's window: " : ""}${stateLine(s, pressed)}`);
    const shownAfter = await shownIn(c.page, wallet);
    const verdict =
        watch === "watched" && memoFrames
            ? `RECEIVED AT THE SOCKET: after the transfer the node sent the first browser's worker ${memoFrames} frame(s) with the memo's words in them`
            : after.memo
              ? `RECEIVED BY THE PAGE: after the transfer the supervisor's frame posted Home ${after.memo} live answer(s) with the memo's words in them`
              : got.length || after.lives
                ? `SOMETHING CAME AFTER THE TRANSFER, THE MEMO'S WORDS IN NONE OF IT: the node sent the worker ${got.length} frame(s), and the frame posted Home ${after.lives} live answer(s)`
                : `NOT RECEIVED: in the ${Math.round((Date.now() - pressed) / 1000)} s after "Send" was pressed the node sent the worker ${watch === "watched" ? "no frame" : "(not watched)"} and the frame posted Home no live answer`;
    told(
        `${E} pressed "Send" ${Math.round((pressed - changedAt) / 1000)} s after ${C}'s keys had changed; the wallet said "Sent" ${sentAt - pressed} ms later. ${verdict}. ` +
            `THE WORKERS' SOCKETS from the keys' change until the look's end, the frames the node sent counted BEFORE and AFTER "Send" was pressed (times since the press): ${wireSaid(changedAt, Infinity, pressed, pressed)}. ` +
            `THE ANSWERS TO THE WORKERS' PLAIN REQUESTS since the keys' change (times since the press): ${answersSaid(changedAt, pressed)}. ` +
            `WHAT THE SUPERVISOR'S FRAME POSTED HOME, by channel and kind: BEFORE (from the keys' change to the press) ${before.n} message(s): ${before.line}; AFTER ${after.n} message(s): ${after.line}; live answers with the memo's words: ${before.memo} before, ${after.memo} after. ` +
            `EVERY STATE SAID SINCE THE PRESS: ${most(states)}. ` +
            `THE WALLET'S PLACE in the first browser showed "${shownBefore ?? "(no frame of the wallet)"}" before and shows "${shownAfter ?? "(no frame of the wallet)"}" now: ${shownBefore === shownAfter ? "THE SAME WORDS" : "OTHER WORDS"}. ` +
            `LOOKED AT FOUR TIMES A SECOND SINCE THE PRESS: ${shownSince(pressed)}`,
    );
    return `TOLD: ${verdict.split(":")[0]}; ${await seenAt(c.page)}; the tab moved by ${moves(c).join(" > ") || "nothing"}`;
});

await step(c, `THE PERSON'S NEXT ACT ON THE LIVE PAGE, in the first browser: Home's account button (not pressed where the frame has spoken of the sign-in by itself). The frame's words to Home name the ended sign-in, and not a lost connection; then ONE look of ${AFTER_LOOK_MS / 1000} s with nothing pressed`, async () => {
    const mark = Date.now();
    // (Since "Sign out other devices" was pressed: what the frame said of the sign-in before this step is of the ended sign-in too.)
    const roads = () => [...new Set(heard.filter((s) => s.at >= outAt).map(roadOf).filter(Boolean))].sort();
    const acts = [];
    const after = async (what) => {
        const from = Date.now();
        const spoke = await look(c, WORD_WAIT_MS, async () => roads().length > 0);
        acts.push(`${what}: ${spoke ? `the frame spoke of the sign-in ${Date.now() - from} ms later` : `in ${WORD_WAIT_MS / 1000} s the frame said nothing of the sign-in`}`);
        return spoke;
    };
    await gather(c.page);
    const before = await barSays(c.page);
    if (roads().length > 0) {
        const first = heard.filter((s) => s.at >= outAt && roadOf(s)).sort(byTime)[0];
        acts.push(`NOTHING WAS PRESSED: the frame had spoken of the sign-in BY ITSELF, ${Math.round((mark - first.at) / 1000)} s before this step (${stateLine(first, first.at)}); Home's account control says "${before}"`);
    } else {
        const pressed = await c.page.click("#me", { timeout: 5000 }).then(
            () => true,
            () => false,
        );
        if (!(await after(pressed ? `Home's account button (it said "${before}") pressed` : `Home's account button (it said "${before}") could not be pressed`))) {
            told(`NOTHING OF THE SIGN-IN CAME ON THE LIVE PAGE: ${await seenAt(c.page)}; the frame said ${wordsSince(mark).join("; ") || "nothing"}`);
            await c.page.goto(`${HOME}/@${wallet}/`).catch(() => undefined);
            await after(`THE WALLET'S ADDRESS IN HOME TYPED AGAIN (a page loaded anew: from here it is no longer the live page)`);
        }
    }
    // (What follows the first word: Home says whose it is now, or the tab leaves; then what comes after that.)
    const from = Date.now();
    const turned = await look(c, AFTER_WORD_MS, async () => !atHome(c.page) || (await homeSays(c.page)).account === "nobody");
    const how = !turned ? `Home did not say it is nobody's and the tab did not leave Home in ${AFTER_WORD_MS / 1000} s` : atHome(c.page) ? `Home said it is nobody's ${Date.now() - from} ms after that` : `the tab left Home ${Date.now() - from} ms after that`;
    // THE ONE LOOK WITH NOTHING PRESSED: what goes on by itself. Times are since the frame's first word of the ended sign-in.
    const zero = heard.filter((s) => s.at >= outAt && roadOf(s) === "the ended sign-in").sort(byTime)[0]?.at ?? mark;
    await look(c, AFTER_LOOK_MS);
    const lookEnd = Date.now();
    const toHome = heard.filter((s) => s.at >= zero).sort(byTime);
    const own = toHome.filter((s) => s.channel === "dock");
    const times = (list) => `×${list.length}${list.length ? ` (${list.slice(0, 40).map((s) => `+${s.at - zero}`).join(", ")}${list.length > 40 ? ", …" : ""} ms${list.length > 1 ? `; apart by ${list.slice(1, 40).map((s, i) => s.at - list[i].at).join(", ")} ms` : ""})` : ""}`;
    const counted = (list) =>
        `"signed-out" (the session said to be over) ${times(list.filter((s) => /^signed-out:/.test(s.reason)))}; "not-signed-in" (a token the node refused) ${times(list.filter((s) => /^not-signed-in:/.test(s.reason)))}; "lost" ${times(list.filter((s) => /^lost\b/.test(s.reason)))}; starting as ${C} ${times(list.filter((s) => s.status === "starting" && spelled(s.user) === C))}; live as ${C} ${times(list.filter((s) => s.status === "live" && spelled(s.user) === C))}`;
    const toWallet = posted.filter((one) => one.where === "wallet" && one.at >= zero).sort(byTime);
    told(
        `THE LOOK OF ${AFTER_LOOK_MS / 1000} s WITH NOTHING PRESSED (times since the frame's first word of the ended sign-in; the look ended +${lookEnd - zero} ms). ` +
            `ON HOME'S OWN CHANNEL ("dock"): ${counted(own)}. ON EVERY CHANNEL OF HOME'S WINDOW: ${counted(toHome)}. ` +
            `EVERY STATE HOME'S WINDOW WAS POSTED, in order: ${most(toHome.map((s) => stateLine(s, zero)))}. ` +
            `WHAT THE WALLET'S OWN WINDOW WAS POSTED: its states, in order: ${most(toWallet.filter((one) => one.kind === "state").map((s) => stateLine(s, zero)))}; its other messages by who posted them and kind: ${tally(toWallet.filter((one) => one.kind !== "state").map((one) => `${one.via} of ${nameOf(one.from)}, ${one.kind}`))}. ` +
            `THE WORKERS' SOCKETS since that word: ${wireSaid(zero)}. THE ANSWERS TO THE WORKERS' PLAIN REQUESTS since that word: ${answersSaid(zero)}. SOCKETS THE TAB'S OWN PAGES MADE since then: ${pageSocketsSaid(zero)}. ` +
            `EVERY SUPERVISOR FRAME IN THE TAB at the look's end: ${supervisorFrames(c.page).join("; ") || "none"}. ` +
            `AT THE LOOK'S END, under a bar whose account control says "${await barSays(c.page)}": ${await ownShown(c.page)}`,
    );
    told(`${acts.join(". ")}. ${how}. The frame's words since this step began, each once, in order: ${wordsSince(mark).join("; ") || "none"}. NOW: ${await seenAt(c.page)}. The tab moved by ${moves(c).join(" > ") || "nothing"}. The tab's page shows: "${(await text(c.page)).trim().slice(0, 240)}"`);
    hold(`the roads the frame's words named to Home after the sign-in had ended`, roads(), ["the ended sign-in"], ["lost"]);
    // THE RULE (the header): the walk's one open line.
    const rests = placeOf(c.page);
    const taken = rests === SIGN_IN_PLACE || rests.startsWith("vault/");
    heldOpen(TAKEN, taken, `THE RULE (signed out at a place that needs an account: taken to the sign-in page and brought back, not an error): the tab was not taken to the sign-in page from ${stood}; it rests at ${rests}, where the bar's account control says "${await barSays(c.page)}"`, [/the tab was taken to another network's page/]);
    return `the frame named ${roads().join(", ")}; the tab rests at ${rests}`;
});

await step(c, `${C} signs in again in the first browser by the control a person can see (the bar's "${SIGN_CALL}", where the tab is not at the sign-in page already), then what the sign-in page offers: Home is ${C}'s with ANOTHER token than the one that ended, and the node names ${C} for the new one`, async () => {
    const mark = Date.now();
    const did = [];
    const once = (what) => void (did.includes(what) || did.push(what));
    if (atHome(c.page)) {
        const bar = await barSays(c.page);
        check(bar === SIGN_CALL, `Home's bar does not offer the way back: its account control says "${bar}", where a signed-out person has "${SIGN_CALL}"; ${await seenAt(c.page)}`);
        await c.page.click("#me");
        once(`the bar's "${SIGN_CALL}" pressed at ${placeOf(c.page)}`);
    }
    /** What the sign-in page showed when the tab came to it, before anything was done there. */
    let offered;
    for (const end = Date.now() + 150000; ; ) {
        const tab = c.page;
        await gather(tab);
        if (atHome(tab) && (await homeSays(tab)).account === C && heard.some((s) => s.at >= mark && s.status === "live" && spelled(s.user) === C)) break;
        if (Date.now() > end) throw new Error(`not in Home as ${C} with the frame live 150 s later; done on the way: ${did.join(", ") || "nothing"}; the sign-in page showed "${offered ?? "(the tab did not come to it)"}"; ${await seenAt(tab)}; the tab moved by ${moves(c).join(" > ") || "nothing"}; its page shows: ${(await text(tab)).slice(0, 300)}`);
        const signIn = placeOf(tab) === SIGN_IN_PLACE;
        if (signIn && offered === undefined) {
            const says = (await text(tab)).trim();
            if (says) offered = says.slice(0, 240);
        }
        if (await visible(tab, "#fb-ask:not([hidden]) #fb-input")) {
            await tab.fill("#fb-input", c.password);
            await tab.click('#fb-form button[type="submit"]');
            once("the passkey's password, on the vault's page");
        } else if (await visible(tab, "#view-password:not([hidden]) #pw-input")) {
            await tab.fill("#pw-input", c.password);
            await tab.click('#pw-form button[type="submit"]');
            once("the passkey's password, on the sign-in page");
        } else if (await visible(tab, "#view-done:not([hidden]) #done-go:not([hidden])")) {
            const says = (await text(tab)).slice(0, 160);
            await tab.click("#done-go");
            once(`the end screen's way back (it said: "${says}")`);
        } else if (signIn && !did.some((what) => what.startsWith("the account's own row")) && (await visible(tab, `text=Continue as ${C}`))) {
            await tab.click(`text=Continue as ${C}`);
            once(`the account's own row, "Continue as ${C}"`);
        } else if (signIn && !did.some((what) => what.startsWith("the name")) && (await visible(tab, "#view-welcome:not([hidden]) #start-name"))) {
            await tab.fill("#start-name", C);
            await tab.waitForSelector("#btn-create:not([disabled])", { timeout: T });
            const says = (await tab.locator("#btn-create").innerText()).trim();
            await tab.click("#btn-create");
            once(`the name typed on the first screen, and its button "${says}"`);
        }
        await tab.waitForTimeout(300);
    }
    const now = await tokenOf(c, C, mark);
    check(now, `no token of ${C} was read in the first browser after the sign-in`);
    renewed = now;
    const node = await nodeSays(now.value);
    told(`the sign-in page showed "${offered ?? "(no words were read there: the moves say whether the tab passed it)"}"; on the way: ${did.join(", ") || "nothing was asked"}; the tab moved by ${moves(c).join(" > ") || "nothing"}; the new token (${now.value.length} characters, not printed) was read from ${now.from}; ${nodeLine(node)}`);
    hold(`whether the token the first browser holds after signing in again is the one that had ended`, now.value === ended.value, false, true);
    hold(`the NEW token, asked of the node by the plain request: whom the node names`, node.names, C, "nobody");
    return `${await seenAt(c.page)}; ${placeOf(c.page) === stood ? `BROUGHT BACK to the place the sign-in ended at (${stood})` : `NOT at the place the sign-in ended at (${stood})`}; the frame's words since the press, in order: ${wordsSince(mark).join("; ")}`;
});

await step(c, `THE TOKEN WITH THE QUERY, BY THE INSTRUMENT: the token and the query in ONE message. On a NEW socket, admitted with the new token, the query that comes with the ENDED token is answered 401 under its number and the socket stays open; the same number asked again on it with the new token is answered 200; and the socket is not closed afterwards`, async () => {
    // THE SOCKET LEFT OPEN SINCE STEP 1, TOLD: the number of step 4 again, in one message with the new token (where step 4 did not ask it again already).
    if (keptAgain) told(`ON THE SOCKET THAT SENT ITS TOKEN WITH ITS QUERY, LEFT OPEN SINCE STEP 1, the number was asked again in step 4 already (with the second browser's token): nothing more is asked on it`);
    else told(`ON THE SOCKET THAT SENT ITS TOKEN WITH ITS QUERY, LEFT OPEN SINCE STEP 1, the number that was asked with the ended token in step 4, AGAIN, with the new token: ${feedAskLine(await feedAsk(FEED_KEPT, SUB_FEED_KEPT, feedQuery(renewed.value, SUB_FEED_KEPT, C)), SUB_FEED_KEPT, "THE NEW TOKEN")}`);
    // A NEW SOCKET, admitted with the new token (its first message), then the two askings. HELD: it was made
    // after the keys changed and is admitted with a token the node takes, so the mend of gofractally/psibase#3381
    // (the node closing, when the keys change, a socket whose token ended) does not touch it.
    await feedOpen(FEED_NEW, [feedFirst(renewed.value)]);
    told(`A NEW SOCKET THAT SENDS THE TOKEN WITH A QUERY, admitted with the new token: ${feedOpenLine(await feedLook(FEED_NEW, 0, (messages) => messages.some((m) => m.type === "subscribed")))}`);
    const refused = await feedAsk(FEED_NEW, SUB_FEED_NEW, feedQuery(ended.value, SUB_FEED_NEW, C));
    told(`ON THE NEW SOCKET, THE QUERY WITH THE ENDED TOKEN: ${feedAskLine(refused, SUB_FEED_NEW, "THE ENDED TOKEN")}`);
    hold(`AFTER the keys changed, a NEW socket that sent the token with the query: the answers to the query that came in one message WITH THE ENDED TOKEN, each as its status under its number`, feedAnswers(refused), [`401 under ${SUB_FEED_NEW}`], [`200 under ${SUB_FEED_NEW}`]);
    hold(`AFTER the keys changed, that socket once the node had answered the query with the ended token: its close`, feedClosed(refused), "not closed", 4401);
    const taken = await feedAsk(FEED_NEW, SUB_FEED_NEW, feedQuery(renewed.value, SUB_FEED_NEW, C));
    told(`ON THE NEW SOCKET, THE SAME NUMBER AGAIN, with the new token: ${feedAskLine(taken, SUB_FEED_NEW, "THE NEW TOKEN")}`);
    hold(`AFTER the keys changed, on that socket, the same number asked again in one message WITH THE NEW TOKEN: the answers, each as its status under its number`, feedAnswers(taken), [`200 under ${SUB_FEED_NEW}`], [`401 under ${SUB_FEED_NEW}`]);
    // ONE LOOK WITH NOTHING SENT: a wait for a close that, by reading, does not come.
    const stay = await feedLook(FEED_NEW, (await feedRead(FEED_NEW, Number.MAX_SAFE_INTEGER))?.n ?? 0, () => false, FEED_STAY_MS);
    const keptEnd = await feedRead(FEED_KEPT, Number.MAX_SAFE_INTEGER);
    told(`THEN ${FEED_STAY_MS / 1000} s WITH NOTHING SENT: the new socket was sent ${stay?.messages.length ? tally(stay.messages.map((m) => m.line)) : "nothing"}, and ${stay ? feedStands(stay) : "is not kept"}; the socket left open since step 1: ${keptEnd ? feedStands(keptEnd) : "none is kept"}`);
    hold(`AFTER the keys changed, that socket ${FEED_STAY_MS / 1000} s after its last answer, nothing sent: its close`, feedClosed(stay), "not closed", 4401);
    await feedClose(FEED_NEW);
    await feedClose(FEED_KEPT);
    return `on the new socket the query with the ended token was answered ${feedAnswers(refused).join(", ") || "nothing"}, and the same number again with the new token ${feedAnswers(taken).join(", ") || "nothing"}; the socket: ${feedClosed(stay)} at the end`;
});

const count = lines.holdsEnd();
const wrong = lines.wrongEnd();
await done(`${count.line}${wrong.lines}`);
if (!count.well || !wrong.well) process.exit(1);
