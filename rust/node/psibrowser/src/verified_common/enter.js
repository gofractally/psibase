"use strict";
(() => {
  const d = document.body.dataset;
  const scheme = location.protocol + "//";
  const vault = scheme + "vault." + d.root;
  const signIn = scheme + "supervisor." + d.root + "/sign-in.html";
  const returning = d.returning === "1";
  // The fragment is read once and removed before anything else runs.
  const arrivedWith = location.hash.slice(1);
  const fragment = new URLSearchParams(arrivedWith);
  history.replaceState(null, "", location.pathname + location.search);
  const grant = fragment.get("grant");

  // AN APP'S OWN FRAGMENT (its link was `<path>#<something>`) is kept for
  // the way back: see the node's note above this script. This page's own
  // carrier is `grant=<sealed>` and nothing else, on the returning page;
  // a fragment of exactly that shape is never the app's. Kept: in this
  // tab's storage on this origin, with the path it came with, for ten
  // minutes, at most 4096 characters. It goes nowhere else.
  const KEPT = "psibase.enter.fragment";
  const KEPT_MS = 10 * 60 * 1000;
  const KEPT_MAX = 4096;
  const OWN = /^grant=[A-Za-z0-9._-]{1,16384}$/;
  if (!returning && arrivedWith && !OWN.test(arrivedWith) && arrivedWith.length <= KEPT_MAX) {
    try {
      sessionStorage.setItem(KEPT, JSON.stringify({ path: d.path, fragment: arrivedWith, until: Date.now() + KEPT_MS }));
    } catch {
      // (A browser that refuses the storage: the visitor signs in, without it.)
    }
  }
  // What goes after `d.path` when the visitor goes on to it: "#" and the
  // kept fragment, or nothing. Taken ONCE, and the record is removed
  // whatever it says: one for another path, an old one, or a path that
  // has a fragment of its own puts nothing on the address.
  let taken;
  const kept = () => {
    if (taken !== undefined) return taken;
    taken = "";
    try {
      const text = sessionStorage.getItem(KEPT);
      if (text === null) return taken;
      sessionStorage.removeItem(KEPT);
      const was = JSON.parse(text);
      if (was && was.path === d.path && typeof was.fragment === "string" && was.fragment.length <= KEPT_MAX && !OWN.test(was.fragment) &&
          typeof was.until === "number" && Date.now() <= was.until && !d.path.includes("#")) taken = "#" + was.fragment;
    } catch {
      // (No storage, or a record that is not one: nothing is put back.)
    }
    return taken;
  };

  const id = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, "0")).join("");
  // A hidden frame of another origin of this network, and when it has loaded.
  const hold = (origin, path) => {
    const frame = document.createElement("iframe");
    frame.hidden = true;
    const loaded = new Promise((done) => frame.addEventListener("load", done, { once: true }));
    frame.src = origin + path;
    document.body.append(frame);
    return { origin, frame, loaded };
  };
  const vaultFrame = hold(vault, "/enter.html");

  // One question, one answer; no answer is a failure. Two waits: for the
  // frame to be THERE (a name to look up, a connection, a page and its
  // script: as long as any page load, so `FRAME_MS`), and then `ms` for its
  // answer, counted from the frame's load event, after which the work is
  // local. A vault that is down still lets the visitor through, late.
  const FRAME_MS = 10000;
  const ask = (message, ms, to = vaultFrame) =>
    new Promise((resolve) => {
      const { origin, frame, loaded } = to;
      let over = false;
      let timer = 0;
      const end = (answer) => {
        if (over) return;
        over = true;
        clearTimeout(timer);
        removeEventListener("message", hear);
        resolve(answer);
      };
      const hear = (e) => {
        if (e.origin !== origin || e.source !== frame.contentWindow) return;
        const a = e.data;
        if (!a || a.v !== 1 || a.id !== id || typeof a.type !== "string") return;
        end(a);
      };
      addEventListener("message", hear);
      timer = setTimeout(() => end({ type: "enter/failed", reason: "no-frame" }), FRAME_MS);
      loaded.then(() => {
        if (over) return;
        clearTimeout(timer);
        timer = setTimeout(() => end({ type: "enter/failed", reason: "timeout" }), ms);
        frame.contentWindow.postMessage({ v: 1, id, ...message }, origin);
      });
    });

  const status = document.getElementById("status");
  // Nothing is shown for a moment; then one line, so that a slow frame is
  // not a blank page.
  const slow = setTimeout(() => {
    status.textContent = "Signing in\u2026";
  }, 1000);

  // The visitor IS signed in here (the node set the session when the
  // sign-in page returned); what failed is the key. Two ways on: once more
  // from the start with a fresh request, or into the app without the key,
  // whose own pages say what cannot be done.
  const stop = () => {
    clearTimeout(slow);
    status.textContent = "You are signed in, but this browser did not get your key for this app, so nothing can be sent from it yet.";
    // (An app's fragment goes with both: once more round, it is kept anew.)
    document.getElementById("again").href = "/common/enter?path=" + encodeURIComponent(d.path) + kept();
    // The path was checked by the node before it was put in this page.
    document.getElementById("on").href = d.path + kept();
    document.getElementById("ways").hidden = false;
  };

  // INTO THE APP, at the path the visitor asked for (the node checked it
  // before it was put in this page). A page there replaces this one. What
  // is there may not be a page: a file the browser keeps instead of showing
  // (a download) leaves this document in the tab, as does a reply with no
  // content. Nothing tells a page that this happened, and it used to wait
  // for ever under "Signing in..." (gofractally/psibase#2442). So: a
  // document that is still here `LANDED_MS` after it sent the browser on
  // says where things stand and offers the ways on. A page that is only
  // slow to come replaces this one when it comes, whatever is shown.
  const LANDED_MS = 4000;
  const enterApp = () => {
    location.replace(d.path + kept());
    setTimeout(() => {
      clearTimeout(slow);
      status.textContent = "You are signed in. What you asked for did not open as a page: if it is a file, your browser has downloaded it.";
      const again = document.getElementById("again");
      again.textContent = "Ask for it again";
      again.href = d.path + kept();
      const on = document.getElementById("on");
      on.textContent = "Go to this app\u2019s front page";
      on.href = "/";
      document.getElementById("ways").hidden = false;
    }, LANDED_MS);
  };

  // To the sign-in page. `request` is the vault's and is carried unread.
  const leave = (request, again) => {
    // (`via`: the sign-in page is told that it was this page that sent the
    // visitor, and so that the vault's frame HERE has left its one-time
    // key for this app with the node; a page of the app's own that sends a
    // visitor to sign in has not.)
    const to = new URLSearchParams({ app: d.app, path: d.path, via: "enter" });
    if (typeof request === "string" && request.length <= 512 && /^[A-Za-z0-9._~-]+$/.test(request)) to.set("enter", request);
    if (again) to.set("enterAgain", "1");
    location.replace(signIn + "?" + to);
  };

  // ARRIVING WITH A NEW ACCOUNT (gofractally/psibase#2390): the vault's own
  // page made the account and sent the visitor here, with no sign-in page
  // on the way. What it left with the node for this app is collected by
  // the two frames, and by nothing of this page: the vault's frame takes
  // the keys for this app's pages, and the supervisor's frame takes the
  // account's signed sign-in, exchanges it and has the node set this
  // host's session. This page is told only that it was done. `arrived` is
  // anybody's to write in an address: it only makes the page ask, and
  // where nothing waits the visitor signs in as ever.
  const arrive = async () => {
    history.replaceState(null, "", location.pathname + "?path=" + encodeURIComponent(d.path));
    clearTimeout(slow);
    status.textContent = "Finishing sign-in\u2026";
    // (Whatever the vault's frame found: where no keys waited, the app's own
    // pages have the visitor fetch them, signed in by then.)
    await ask({ type: "enter/collect" }, 10000);
    const done = await ask({ type: "arrive/finish" }, 30000, hold(scheme + "supervisor." + d.root, "/arrive.html"));
    return done.type === "arrive/done";
  };

  (async () => {
    if (!returning && new URLSearchParams(location.search).get("arrived") === "1") {
      if (await arrive()) {
        enterApp();
        return;
      }
      status.textContent = "Signing in\u2026";
    }
    if (!returning) {
      // Making a key pair is local work: a frame that is loaded and has
      // not answered in 3 s is not going to, and the visitor signs in
      // without a request.
      const a = await ask({ type: "enter/begin" }, 3000);
      // `signup=1`: the sign-in page sent the visitor round by here so that
      // the vault's frame leaves its one-time key for this app before an
      // account is made (gofractally/psibase#2390); on to the node's
      // sign-up service, which is told the app and the path and no more:
      // `next` is the two as one value, where the visitor was going, which
      // the new account's arrival at Home carries (gofractally/psibase#2532).
      if (new URLSearchParams(location.search).get("signup") === "1") {
        location.replace(scheme + "x-signup." + d.root + "/?" + new URLSearchParams({ app: d.app, path: d.path, next: d.app + d.path }));
        return;
      }
      leave(a.type === "enter/begun" ? a.request : undefined, false);
      return;
    }
    const a = await ask({ type: "enter/finish", grant: grant || null }, 10000);
    if (a.type === "enter/kept" || a.type === "enter/direct") {
      enterApp();
    } else if (a.type === "enter/again" && d.again !== "1") {
      leave(a.request, true);
    } else {
      stop();
    }
  })();
})();
