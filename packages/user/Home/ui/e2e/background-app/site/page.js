// Stamp Card's page (index.html): a view of its own client plugin (../plugin) and of nothing else.
//
// WHAT IT DOES, each of them through the plugin and so through the host (Supervisor BACKGROUND-SEND.md):
//   - AT EACH VISIT (the page is loaded in front, or Home brings it back to the front: the dock's own word,
//     `dock.onVisibility`, never a timer) it reads the switch (`bg_on`: `host::background`) and has the plugin arm
//     ONE send of its own accord (`bg_arm`), whether the switch is on or not. The plugin answers that call at once;
//     the transaction is sent later, from the host's wake, by a task that serves no call of this page. The page then
//     asks what became of it (`bg_sent`) and shows exactly what the host answered: that it was applied (with the
//     transaction's id where the host states one), or the refusal in the host's own words.
//   - ON A PRESS OF ITS BUTTON the plugin asks the person (`bg_ask`: `host::background_ask`), with this app's own
//     words for why. Home draws the question; the page shows the answer.
// It keeps nothing and repeats nothing.
import { clientPlugin, dock, onlyInHome } from "/common/common-lib.js";

/**
 * This app's own words for why: purposes, not a question (the question is Home's). THEY CARRY THE CHARACTERS OF
 * MARKUP ON PURPOSE: Home shows an app's words as text, and the walk reads that these came out as they were written.
 */
const REASON = "Add a stamp to your card <b>each time</b> you come to this page";
/** What each transaction is, as the person is told of it afterwards. */
const WORDS = "add one stamp to your card";

const $ = (id) => document.getElementById(id);

/** A line, and under it the words of somebody else (the host's, a transaction's id), as text. */
const say = (line, words, text, said) => {
    line.textContent = text;
    words.textContent = said ?? "";
    words.hidden = !said;
};

const showSwitch = (on) => {
    $("switch").dataset.on = String(on);
    $("switch").textContent = on ? "On: this app may add stamps by itself." : "Off: this app may not add stamps by itself.";
};

const start = async () => {
    const hello = await dock.ready;
    if (!hello?.account) {
        $("sent").dataset.state = "nobody";
        return say($("sent"), $("sent-words"), "Open this app in Home, signed in, to use it.");
    }
    const plugin = clientPlugin();

    /** The visits so far: what is shown is the last one's. (`data-load`: which load of this document it is a visit of.) */
    let turn = 0;
    $("sent").dataset.load = String(Math.round(performance.timeOrigin));
    const visit = async () => {
        const mine = ++turn;
        const sent = $("sent");
        sent.dataset.turn = String(mine);
        sent.dataset.state = "waiting";
        say(sent, $("sent-words"), "Adding a stamp…");
        let became;
        try {
            showSwitch(await plugin.call("bg_on"));
            const number = await plugin.call("bg_arm", { words: WORDS });
            const [applied, said] = await plugin.call("bg_sent", { number });
            // (The transaction's id, where the host states one: a browser's states none, "", and then none is shown.)
            became = applied ? ["added", said ? "One stamp was added by itself. Its transaction:" : "One stamp was added by itself.", said] : ["refused", "No stamp was added. The answer was:", said];
        } catch (error) {
            became = ["failed", "This page could not reach its own app:", error instanceof Error ? error.message : String(error)];
        }
        if (mine !== turn) return;
        say(sent, $("sent-words"), became[1], became[2]);
        // (Last: whoever waits for the state reads the words that go with it.)
        sent.dataset.state = became[0];
    };

    const ask = $("ask");
    ask.addEventListener("click", async () => {
        const asked = $("asked");
        ask.disabled = true;
        asked.dataset.answer = "asking";
        say(asked, $("asked-words"), "Waiting for your answer…");
        let became;
        try {
            const [allowed, refused] = await plugin.call("bg_ask", { reason: REASON });
            became = refused ? ["refused", "You were not asked. The answer was:", refused] : allowed ? ["true", "Allowed."] : ["false", "Not allowed. You can switch it on in Home, under Settings, Apps."];
            showSwitch(await plugin.call("bg_on"));
        } catch (error) {
            became = ["failed", "This page could not reach its own app:", error instanceof Error ? error.message : String(error)];
        }
        say(asked, $("asked-words"), became[1], became[2]);
        asked.dataset.asks = String(Number(asked.dataset.asks) + 1);
        asked.dataset.answer = became[0];
        ask.disabled = false;
    });
    ask.disabled = false;

    dock.onVisibility((shown) => {
        if (shown) void visit();
    });
    if (dock.visible()) void visit();
};

// At its own address there is nothing to use: the tab goes to Home with this app open.
if (!onlyInHome()) void start();
