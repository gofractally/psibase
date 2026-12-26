import {
  createElement as h,
  Fragment,
  useEffect,
  useLayoutEffect,
  useReducer,
  useRef,
} from "./react.mjs";
import { createRoot } from "./react-dom-client.mjs";
import { dock } from "/common/common-lib.js";
import { useCatalog } from "./catalog.js";
import { explorer } from "./explore.js";

// Home supplies the app and Psibase identity. Keep repository navigation
// and the linked GitHub profile in the app, including when embedded.
const standalone = window.top === window;
const request = new URLSearchParams(location.search).get("request");
const scope = (write) => (write ? "Fetch and push" : "Fetch only");
const scopeName = (repo) => (repo === "*" ? "all repositories this token can access" : repo);
const failure =
  "Unable to complete this request. Check your connection, Vault and the active Home account.";
function normalize(value, allowUrl = false) {
  if (typeof value !== "string") return "";
  const raw = value.trim().toLowerCase();
  const match = allowUrl && /^https:\/\/github\.com\/([a-z0-9-]+\/[a-z0-9_.-]+)\/?$/.exec(raw);
  const repo = match ? match[1].replace(/\.git$/, "") : raw;
  return /^[a-z0-9](?:[a-z0-9-]{0,37}[a-z0-9])?\/[a-z0-9_.-]{1,100}$/.test(repo) &&
    !/\/\.{1,2}$|github_pat_|gh[pousr]_/.test(repo)
    ? repo
    : "";
}

const initial = {
  pending: /^[a-f0-9]{32}$/.test(request),
  ask: null,
  requestFailed: false,
  busy: false,
  manage: false,
  coverage: "all",
  value: "",
  write: false,
  message: "",
  review: null,
  back: "",
  refresh: 0,
  profile: 0,
};

// Every interaction is a command or a pure transition of session-local UI
// state. The service owns connections and grants, never an optimistic copy.
function reduce(s, event) {
  switch (event.type) {
    case "mode":
      return { ...s, manage: !s.manage, message: "" };
    case "form":
      return { ...s, ...event.fields };
    case "message":
      return { ...s, message: event.text };
    case "review":
      return { ...s, review: event.review };
    case "begin":
      return { ...s, busy: true, message: "", review: null };
    case "end":
      return { ...s, busy: false };
    case "requestFailed":
      // A rejected lookup or decision invalidates the entire prior review.
      // Retry only reads the request. A new explicit decision is required.
      return { ...initial, pending: true, requestFailed: true };
    case "retryRequest":
      return { ...s, requestFailed: false };
    case "dismissRequest":
      return { ...initial, pending: false };
    case "ask": {
      const r = event.ask;
      const identity = r.kind === "identity";
      return {
        ...s,
        ask: r,
        stamp: event.stamp,
        review: null,
        ...(!identity && {
          coverage: r.repo === "*" ? "all" : "one",
          value: r.repo === "*" ? "" : r.repo,
          write: r.write,
        }),
        message:
          !identity && !r.usable ? "Add a token in Vault below, then review the app request." : "",
      };
    }
    case "connected":
      return {
        ...s,
        manage: false,
        ...(!s.pending && { value: "", write: false }),
        refresh: s.refresh + 1,
        message: s.pending
          ? "Connected. Review the app request below."
          : "Connected to GitHub. Your token is stored in Vault.",
      };
    case "profile":
      return {
        ...s,
        profile: s.profile + 1,
        refresh: s.refresh + 1,
        message: "Profile lookup enabled.",
      };
    case "decided":
      return {
        ...s,
        pending: false,
        ask: null,
        manage: false,
        value: "",
        write: false,
        back: event.app,
        message: event.allow
          ? "Access granted. Return to @" + event.app + " to continue."
          : "Access declined.",
      };
    default:
      throw Error("Unknown GitHub view transition.");
  }
}

function UnavailableRequest({ retry, dismiss }) {
  return h(
    "section",
    { id: "approval", "aria-labelledby": "request-error" },
    h(standalone ? "h2" : "h1", { id: "request-error", role: "alert" }, "Couldn’t confirm this access request"),
    h(
      "p",
      null,
      "The request may have expired or the connection may have changed. Retry to review it again. If it’s still unavailable, dismiss it and start a new request in the other app.",
    ),
    h(
      "div",
      { className: "actions" },
      h("button", { id: "retry-request", className: "primary", onClick: retry }, "Retry"),
      h("button", { id: "dismiss-request", onClick: dismiss }, "Dismiss request"),
    ),
  );
}

function Review({ review, cancel, proceed }) {
  const ref = useRef(null);
  useLayoutEffect(() => {
    const dialog = ref.current;
    dialog.showModal();
    return () => dialog.close();
  }, []);
  const { action, repo, detail } = review;
  return h(
    "dialog",
    {
      id: "review",
      ref,
      "aria-labelledby": "review-title",
      "aria-describedby": "review-detail",
      onCancel: (e) => {
        e.preventDefault();
        cancel();
      },
    },
    h(
      "h2",
      { id: "review-title" },
      action + (action === "Disconnect" ? " " : " for ") + scopeName(repo) + "?",
    ),
    h("p", { id: "review-detail" }, detail),
    h(
      "div",
      { className: "actions" },
      h("button", { id: "cancel", autoFocus: true, onClick: cancel }, "Cancel"),
      h(
        "button",
        {
          id: "proceed",
          className: action === "Continue to Vault" ? "primary" : "danger",
          onClick: proceed,
        },
        action,
      ),
    ),
  );
}

function AccessRequest({ ask: r, decide, upgrade }) {
  const identity = r.kind === "identity";
  const question = identity
    ? "Share your GitHub identity with @" + r.app + "?"
    : "Allow @" + r.app + " to access " + scopeName(r.repo) + "?";
  const source = identity
    ? r.usable
      ? "@" + r.identity.login + " · GitHub ID " + r.identity.id
      : r.state === "upgrade"
        ? "Allow profile lookup in Vault first."
        : r.state === "missing"
          ? "Connect a GitHub account to continue."
          : "Couldn’t confirm this identity with GitHub."
    : r.repo === "*"
      ? "This includes private repositories and any repositories the token gains access to later."
      : r.connection === "*"
        ? "This request covers only " + r.repo + ", using your existing shared token."
        : "This request covers one repository.";
  const permission = identity
    ? "Share this username and ID once, with the time checked. This gives no repository or token access."
    : r.write
      ? "This app can read all files and history, upload objects, create branches and push fast-forward updates. Pushing code can trigger automated workflows."
      : "This app can read all files, branches and commit history, including deleted files.";
  return h(
    "section",
    { id: "approval" },
    h("span", { className: "tag" }, "Access request"),
    h(standalone ? "h2" : "h1", { id: "question" }, question),
    h("p", { id: "permission-source" }, source),
    h("p", { id: "scope" }, permission),
    !identity &&
      h(
        "p",
        { id: "lifetime" },
        "Access lasts on this device until you revoke it or the Vault connection changes or expires.",
      ),
    h(
      "div",
      { className: "actions" },
      identity &&
        r.state === "upgrade" &&
        h("button", { id: "upgrade", onClick: () => upgrade(r.connection) }, "Connect profile"),
      h(
        "button",
        { id: "allow", className: "primary", disabled: !r.usable, onClick: () => decide(true) },
        identity ? "Share once" : r.write ? "Allow fetch and push" : "Allow fetch only",
      ),
      h("button", { id: "decline", onClick: () => decide(false) }, "Decline"),
    ),
  );
}

function Connections({ rows, revoke, disconnect }) {
  return h(
    "section",
    null,
    h("h2", null, "Connections ", h("span", { id: "count" }, rows.length)),
    !rows.length && h("p", { id: "empty" }, "Your connections on this device will appear here."),
    h(
      "div",
      { id: "list" },
      rows.map(({ repo, write, grants }) =>
        h(
          "article",
          { key: repo },
          h(
            "div",
            { className: "row" },
            h(
              "strong",
              null,
              repo === "*" ? "All accessible repositories" : repo,
              h("small", null, scope(write)),
            ),
            h("button", { className: "danger", onClick: () => disconnect(repo) }, "Disconnect"),
          ),
          grants.map(({ app, write, repo: allowed = repo }) =>
            h(
              "div",
              { key: JSON.stringify([app, allowed]), className: "row grant" },
              h("span", null, "@" + app + " · " + scopeName(allowed) + " · " + scope(write)),
              h("button", { onClick: () => revoke(allowed, app) }, "Revoke"),
            ),
          ),
        ),
      ),
    ),
  );
}

function ConnectionForm({ state, rows, ask, dispatch, connect }) {
  const { coverage, value, write, busy } = state;
  const locked = ask && ask.kind !== "identity";
  const broad = coverage === "all";
  const repo = broad ? "*" : normalize(value, true);
  const replacing = rows.some((row) => row.repo === repo);
  const change = (fields) => dispatch({ type: "form", fields });
  function edit(e) {
    const value = e.target.value;
    if (/github_pat_|gh[pousr]_/i.test(value))
      change({
        value: "",
        message: "Enter tokens only in Vault. This field is for a repository name or URL.",
      });
    else change({ value });
  }
  return h(
    "section",
    { id: "connection" },
    h(standalone || rows.length || ask ? "h2" : "h1", { id: "heading" }, rows.length ? "Add or replace a connection" : "Connect GitHub"),
    h("p", null, "Save one token in Vault, then choose which repositories each app may use."),
    h(
      "div",
      { className: "fields" },
      h(
        "label",
        null,
        "Use token for",
        h(
          "select",
          {
            id: "coverage",
            value: coverage,
            onChange: (e) => change({ coverage: e.target.value }),
            disabled: !!locked && (ask.repo === "*" || ask.connection === ask.repo),
          },
          h("option", { value: "all" }, "All repositories this token can access"),
          h("option", { value: "one" }, "One repository only"),
        ),
      ),
      h(
        "label",
        null,
        "Access",
        h(
          "select",
          {
            id: "scope-select",
            value: write ? "write" : "read",
            disabled: !!locked,
            onChange: (e) => change({ write: e.target.value === "write" }),
          },
          h("option", { value: "read" }, "Fetch only"),
          h("option", { value: "write" }, "Fetch and push"),
        ),
      ),
    ),
    h(
      "label",
      { id: "repo-field", hidden: broad },
      "Repository",
      h("input", {
        id: "repo",
        value,
        readOnly: !!locked,
        placeholder: "owner/repository or https://github.com/owner/repository",
        autoCapitalize: "off",
        spellCheck: false,
        autoComplete: "off",
        maxLength: 165,
        onChange: edit,
      }),
    ),
    h(
      "p",
      { id: "hint" },
      broad
        ? "Includes repositories the token gains access to later. Each app still needs your approval."
        : repo
          ? "This connection is limited to " + repo + "."
          : "Enter owner/repository or a GitHub repository URL. Enter the token only in Vault.",
    ),
    replacing &&
      h(
        "p",
        { id: "warning" },
        "Replacing this token removes app permissions granted through this connection.",
      ),
    h(
      "div",
      { className: "actions setup" },
      h(
        "button",
        {
          id: "connect",
          className: "primary",
          disabled: busy || !repo,
          onClick: () => connect(repo, write, replacing),
        },
        replacing ? "Replace token in Vault" : "Add token in Vault",
      ),
      h("p", null, "Paste your token in Vault. Your repositories will load here automatically."),
    ),
    h(
      "details",
      { id: "guide" },
      h("summary", null, "Need a token? Create one on GitHub"),
      h(
        "ol",
        null,
        h(
          "li",
          null,
          h(
            "a",
            {
              id: "token",
              rel: "noopener noreferrer",
              target: "_blank",
              href:
                "https://github.com/settings/personal-access-tokens/new?name=Psibase&expires_in=7&contents=" +
                (write ? "write" : "read"),
            },
            "Create a fine-grained token ↗",
          ),
          " for the resource owner you need.",
        ),
        h(
          "li",
          { id: "repo-tip" },
          broad
            ? "Choose all repositories or select a subset."
            : "Choose Only select repositories and select " + (repo || "your repository") + ".",
        ),
        h(
          "li",
          null,
          "Under repository permissions, set ",
          h("b", null, "Contents"),
          " to ",
          h("strong", { id: "contents" }, write ? "Read and write" : "Read-only"),
          ". Review the expiration date.",
        ),
        h(
          "li",
          null,
          "Generate and copy the token. Return here and choose ",
          h("b", null, "Add token in Vault"),
          ".",
        ),
      ),
    ),
  );
}

// Only the repository workbench owns an imperative subtree. A grant update
// does not discard the branch, file or pending clone, or read /user again.
function Explorer({ account, sources, visible, upgrade }) {
  const root = useRef(null);
  const action = useRef(upgrade);
  useLayoutEffect(() => {
    action.current = upgrade;
  });
  useLayoutEffect(() => {
    const node = root.current;
    let active = true;
    const call = async (...args) => {
      if (!active) throw Error();
      const response = await account.call(...args);
      if (!active) throw Error();
      return response;
    };
    explorer(node, JSON.parse(sources), call, (repo) => action.current(repo));
    return () => {
      active = false;
      node.replaceChildren();
    };
  }, [account, sources]);
  return h("div", { id: "explore", ref: root, hidden: !visible });
}

// Only Vault's explicit setup ticket uses its completion protocol. It is
// never used to refresh grants or to discover changes to connections.
async function setup(account, method, args) {
  const until = Date.now() + 300000;
  let ticket = "";
  for (;;) {
    if (Date.now() > until) throw Error();
    const result = await account.call(method, { ...args, ticket });
    if (!result.pending) return result;
    if (!result.ticket) throw Error();
    ticket = result.ticket;
    await new Promise((resolve, reject) => {
      const stop = () => {
        clearTimeout(timer);
        reject(Error());
      };
      const timer = setTimeout(() => {
        account.signal.removeEventListener("abort", stop);
        resolve();
      }, 500);
      account.signal.addEventListener("abort", stop, { once: true });
      if (account.signal.aborted) stop();
    });
  }
}

function Session({ account, connections: rows, generation, acceptRequest, consume }) {
  const [state, dispatch] = useReducer(reduce, {
    ...initial,
    pending: acceptRequest && initial.pending,
  });
  const lock = useRef(false);
  const { pending, requestFailed, busy, refresh, profile, back, message } = state;
  const connected = rows.length > 0;
  const sources = JSON.stringify(rows.map(({ repo, write }) => ({ repo, write })));
  const credential = JSON.stringify([generation, sources]);
  const stamp = JSON.stringify([credential, refresh]);
  const ask = pending && state.stamp === stamp ? state.ask : null;
  const review = state.review?.credential === credential ? state.review : null;
  const showing = !pending && connected && !state.manage;
  const manage = pending
    ? ask && (ask.kind === "identity" ? ask.state === "missing" : !ask.usable)
    : !showing;
  useEffect(() => {
    if (!pending || ask || busy || requestFailed) return;
    let active = true;
    account
      .call("request", { id: request })
      .then((r) => {
        if (!active || !account.current()) return;
        if (r.user !== account.user || (r.kind === "identity" && r.usable && !r.identity))
          throw Error();
        dispatch({ type: "ask", ask: r, stamp });
      })
      .catch(() => {
        if (active && account.current()) dispatch({ type: "requestFailed" });
      });
    return () => {
      active = false;
    };
  }, [account, pending, ask, busy, stamp, requestFailed]);

  const say = (text) => dispatch({ type: "message", text });
  async function run(fn) {
    if (!account.current() || lock.current) return;
    lock.current = true;
    dispatch({ type: "begin" });
    try {
      await fn();
    } catch {
      if (account.current()) say(failure);
    } finally {
      lock.current = false;
      if (account.current()) dispatch({ type: "end" });
    }
  }
  function decide(allow) {
    if (!ask || (allow && !ask.usable)) return;
    run(async () => {
      try {
        await account.call("decide", { id: request, allow });
      } catch {
        if (account.current()) dispatch({ type: "requestFailed" });
        return;
      }
      consume();
      await account.changed();
      dispatch({ type: "decided", allow, app: ask.app });
    });
  }
  function upgrade(repo) {
    run(async () => {
      say("Review the additional profile lookup in Vault. Your token stays saved.");
      const result = await setup(account, "extend_profile", { repo });
      if (!result.ready) return say("Repository access is unchanged.");
      await account.changed();
      dispatch({ type: "profile" });
    });
  }
  function revoke(repo, app) {
    run(async () => {
      await account.call("revoke", { repo, app });
      await account.changed();
      say("Removed this permission for @" + app + ". Other grants may still provide access.");
    });
  }
  function disconnect(repo) {
    dispatch({
      type: "review",
      review: {
        credential,
        repo,
        action: "Disconnect",
        detail:
          "Remove this credential from Vault on this device and revoke access for all apps. The token will stay valid on GitHub.",
      },
    });
  }
  function saveToken(repo, write) {
    run(async () => {
      say("Enter your fine-grained token only in Vault.");
      const result = await setup(account, "connect", { repo, write });
      if (!result.ready) return say("Vault setup declined.");
      await account.changed();
      dispatch({ type: "connected" });
      window.scrollTo(0, 0);
    });
  }
  function connect(repo, write, replacing) {
    if (replacing)
      dispatch({
        type: "review",
        review: {
          credential,
          repo,
          write,
          action: "Replace token",
          detail:
            "Replacing this token removes all permissions granted through this connection. Review app requests again after saving the new token.",
        },
      });
    else if (repo === "*")
      dispatch({
        type: "review",
        review: {
          credential,
          repo,
          write,
          action: "Continue to Vault",
          detail:
            "Use this token for " +
            (write ? "fetch and push" : "fetch only") +
            " across all its repositories, including private and future ones. GitHub will also show your profile. Each app still needs your permission.",
        },
      });
    else saveToken(repo, write);
  }
  function proceed() {
    if (!review) return;
    if (review.action !== "Disconnect") return saveToken(review.repo, review.write);
    run(async () => {
      await account.call("disconnect", { repo: review.repo });
      await account.changed();
      say("Repository disconnected. Revoke the token on GitHub to invalidate it everywhere.");
    });
  }

  return h(
    Fragment,
    null,
    h(
      Header,
      { account, connected, showing },
      !pending &&
        connected &&
        h(
          "button",
          { id: "settings-toggle", disabled: busy, onClick: () => dispatch({ type: "mode" }) },
          showing ? "Manage access" : "View repositories",
        ),
    ),
    h(
      "div",
      { id: "message", role: "status" },
      message || (pending && !ask && !requestFailed ? "Checking the access request…" : ""),
    ),
    h(
      "div",
      { id: "content", inert: busy },
      requestFailed &&
        h(UnavailableRequest, {
          retry: () => dispatch({ type: "retryRequest" }),
          dismiss: () => {
            consume();
            dispatch({ type: "dismissRequest" });
          },
        }),
      ask && h(AccessRequest, { ask, decide, upgrade }),
      back &&
        h(
          "button",
          {
            id: "back",
            onClick: () => {
              if (account.current()) dock.open(back, "/");
            },
          },
          "Return to @" + back,
        ),
      !pending &&
        connected &&
        h(Explorer, {
          key: JSON.stringify([generation, profile]),
          account,
          sources,
          visible: showing,
          upgrade,
        }),
      h(
        "div",
        { id: "manage", hidden: !manage },
        h(ConnectionForm, { state, rows, ask, dispatch, connect }),
        h(Connections, { rows, revoke, disconnect }),
      ),
    ),
    review &&
      h(Review, { review, cancel: () => dispatch({ type: "review", review: null }), proceed }),
  );
}

function Header({ account, connected, showing, children }) {
  if (!standalone) {
    if (!children) return null;
    return h(
      "div",
      { className: "view-actions" },
      h("h1", null, showing ? "Repositories" : "Repository access"),
      children,
    );
  }
  return h(
    "header",
    { "data-dock-hide": "" },
    h("img", { src: "./icon.svg", width: 48, height: 48, alt: "" }),
    h(
      "div",
      null,
      h("h1", null, "GitHub"),
      h("p", { id: "subtitle" }, connected ? "Repositories" : "Repository access"),
    ),
    h("strong", { id: "user" }, account ? "@" + account.user : "Home"),
    children,
  );
}

function App() {
  const state = useCatalog();
  const { account, connections, error } = state;
  // An approval URL belongs to the first signed-in user. Reconnecting
  // the live query must never submit a completed request for review again.
  const [owner, bind] = useReducer((current, user) => current ?? user, null);
  const [consumed, consume] = useReducer(() => true, false);
  useLayoutEffect(() => {
    if (account && !owner) bind(account.user);
  }, [account, owner]);
  return h(
    Fragment,
    null,
    connections
      ? h(Session, {
          key: account.id,
          ...state,
          consume,
          acceptRequest: !consumed && (!owner || owner === account.user),
        })
      : h(
          Fragment,
          null,
          h(Header, { account }),
          h(
            "div",
            { id: "message", role: "status" },
            error
              ? "GitHub access is out of date. "
              : account
                ? "Loading connections…"
                : "Sign in to Home to manage repository access.",
            error && h("button", { onClick: account.retry }, "Retry"),
          ),
        ),
    standalone && h("footer", null, "Independent GitHub client for Psibase"),
  );
}

createRoot(document.getElementById("app")).render(h(App));
