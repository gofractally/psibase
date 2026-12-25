// Local Home uses the installed shell's bar and launcher skin. Only the
// selected project is open. Its sandboxed iframe stays in the light DOM.
// Run prepare-home.mjs to refresh the following from packages/user/Home/ui.
// BEGIN HOME ASSETS
const dockCSS = `:host {
    --bg: #0b0d12;
    --bar: #151923;
    --line: #262c3a;
    --text: #e8eaf0;
    --dim: #8b93a7;
    --hi: #1e2433;
    --acc: #7c8cff;
    --on-acc: #0b0d12;
    --ok: #57c98a;
    --warn: #e9b44c;
    --track: #2a3142;
    --shadow: 0 18px 50px rgba(0, 0, 0, .66);
    --page: var(--bg);
    --soft: var(--dim);
    --card: var(--bar);
    --go: var(--acc);
    --bar-h: 44px;
    --top: calc(var(--bar-h) + 0px);
}
@media (prefers-color-scheme: light) {
    :host {
        --bg: #f4f5f8;
        --bar: #ffffff;
        --line: #d5d9e3;
        --text: #14171f;
        --dim: #566074;
        --hi: #e8ebf3;
        --acc: #3a4bd1;
        --on-acc: #ffffff;
        --ok: #17713f;
        --warn: #855600;
        --track: #d3d8e2;
        --shadow: 0 18px 50px rgba(20, 26, 40, .22);
    }
}
* { box-sizing: border-box; }
.dock { margin: 0; height: 100%; overflow: hidden; }
.dock { font: 14px/1.45 system-ui, -apple-system, "Segoe UI", Inter, sans-serif; background: var(--bar); color: var(--text); -webkit-text-size-adjust: 100%; }
.dock[data-width="narrow"] { font-size: 17px; line-height: 1.3; }
button { font: inherit; cursor: pointer; color: inherit; }
[hidden] { display: none !important; }
.grow { flex: 1; min-width: 8px; }
.dim { color: var(--dim); }
.mark, .avatar { flex: none; width: 22px; height: 22px; border-radius: 6px; display: grid; place-items: center; font-size: 12px; font-weight: 700; line-height: 1; color: #fff; background: hsl(var(--h, 210) 55% 42%); }
.avatar { border-radius: 50%; }
.mark.plain, .avatar.plain { background: var(--track); color: var(--text); font-weight: 400; }
img.mark.icon { background: none; object-fit: cover; padding: 0; }
.big { width: 34px; height: 34px; font-size: 16px; border-radius: 9px; }
.avatar.big { border-radius: 50%; }
.acct { white-space: nowrap; }
#top { position: absolute; z-index: 30; top: 0; left: 0; right: 0; height: var(--top); padding: 0px calc(10px + 0px) 0 calc(10px + 0px);
    display: flex; align-items: center; gap: 6px; background: var(--bar); border-bottom: 1px solid var(--line); }
#top .l, #top .r, #here { display: flex; align-items: center; gap: 6px; min-width: 0; }
.btn { display: flex; align-items: center; gap: 7px; height: 32px; padding: 0 9px; border-radius: 8px; border: 0; background: none; color: var(--text); white-space: nowrap; min-width: 0; }
.btn:hover, .btn[aria-expanded="true"] { background: var(--hi); }
.btn:focus-visible, .item:focus-visible, .cell:focus-visible, .link:focus-visible { outline: 2px solid var(--acc); outline-offset: -2px; }
.btn b, #here b { font-weight: 600; overflow: hidden; text-overflow: ellipsis; }
.caret { color: var(--dim); font-size: 14px; }
.slash { color: var(--dim); }
#here { padding: 0 9px; white-space: nowrap; }
.who, .ava { position: relative; display: inline-grid; padding-bottom: 5px; line-height: 1.2; }
.fuel { display: block; height: 5px; border-radius: 3px; background: var(--track); overflow: hidden; }
.fuel i { display: block; height: 100%; background: var(--ok); border-radius: inherit; }
.fuel.low i { background: var(--warn); }
.fuel.off i { background: var(--dim); }
.who .fuel, .ava .fuel { position: absolute; left: 0; right: 0; bottom: 0; height: 3px; border-radius: 2px; }
#me .ava { display: none; }
.dock[data-signed="out"] #net .caret { display: none; }
.dock[data-width="narrow"] #top { display: grid; grid-template-columns: 1fr auto 1fr; gap: 0; padding-left: calc(4px + 0px); padding-right: calc(4px + 0px); }
.dock[data-width="narrow"] #top .r { justify-content: flex-end; }
.dock[data-width="narrow"][data-signed="out"] #top { grid-template-columns: auto minmax(0, 1fr) auto; }
#me[data-call] { flex: none; }
#me[data-call] b { overflow: visible; display: flex; align-items: center; align-self: stretch; }
.dock[data-width="narrow"] .slash, .dock[data-width="narrow"] #top > .grow { display: none; }
.dock[data-width="narrow"] .caret { font-size: 16px; }
.dock[data-width="narrow"] .btn { height: 44px; min-width: 44px; justify-content: center; padding: 0 6px; }
.dock[data-width="narrow"] #top .mark, .dock[data-width="narrow"] #top .avatar { width: 28px; height: 28px; border-radius: 8px; font-size: 14px; }
.dock[data-width="narrow"] #top .avatar { border-radius: 50%; }
.dock[data-width="narrow"] #here { gap: 7px; padding: 0 4px; }
.dock[data-width="narrow"] #here b { font-size: 17px; }
.dock[data-width="narrow"] #net b { display: none; }
.dock[data-width="narrow"][data-signed="in"] #me .who, .dock[data-width="narrow"][data-signed="in"] #me .caret, .dock[data-width="narrow"][data-signed="in"] #me > .avatar { display: none; }
.dock[data-width="narrow"][data-signed="in"] #me .ava { display: inline-grid; }
#stage { position: absolute; inset: var(--top) 0px 0px 0px; overflow: auto; background: var(--bg); }
.dock[data-view="app"] #stage { overflow: hidden; }
#stage iframe { display: none; width: 100%; height: 100%; border: 0; background: var(--bg); }
#launcher, .lx-air { --mark: 68px; --cw: 120px; --rh: 112px; --fcw: 112px; --frh: 112px; --cols: 8; --fcols: 4; }
.dock[data-width="narrow"] :is(#launcher, .lx-air) { --mark: 60px; --fcw: 92px; --frh: 100px; --fcols: 3; }
#launcher { position: absolute; inset: 0; display: flex; flex-direction: column; -webkit-user-select: none; user-select: none; -webkit-touch-callout: none; }
:is(#launcher, .lx-air) .launch { display: grid; justify-items: center; align-content: start; gap: 6px; width: 100%; height: 100%; padding: 8px 2px 0; border: 0; border-radius: 16px; background: none; color: var(--text); font-size: 13px; line-height: 1.25; -webkit-tap-highlight-color: transparent; }
.dock[data-width="narrow"] :is(#launcher, .lx-air) .launch { font-size: 12px; }
#launcher .launch:focus-visible { outline: 2px solid var(--acc); outline-offset: -2px; }
:is(#launcher, .lx-air) .launch > .mark, :is(#launcher, .lx-air) .tile { width: var(--mark); height: var(--mark); border-radius: calc(var(--mark) * .25); font-size: calc(var(--mark) * .4); transition: transform .12s ease-out, box-shadow .12s ease-out; }
:is(#launcher, .lx-air) .launch .name { max-width: 100%; padding: 0 3px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
@media (hover: hover) { #launcher[data-mode="normal"]:not([data-drag]) .launch:hover > .mark, #launcher[data-mode="normal"]:not([data-drag]) .launch:hover > .tile { transform: scale(1.05); } }
#launcher[data-mode="normal"] .launch:active > .mark, #launcher[data-mode="normal"] .launch:active > .tile { transform: scale(.94); }`;
const headerHTML = `<header id="top"><div class="l"><button id="net" class="btn" type="button" data-do="net"></button></div><span class="slash" aria-hidden="true">/</span><div id="here"></div><span class="grow"></span><div class="r"><button id="me" class="btn" type="button" data-do="account"></button></div></header>`;
const homeIcon = "data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20viewBox='0%200%2032%2032'%3E%3Crect%20width='32'%20height='32'%20rx='9'%20fill='%2314181d'/%3E%3Cpath%20d='M7%2016l9-8%209%208'%20fill='none'%20stroke='%23fff'%20stroke-width='3'%20stroke-linecap='round'%20stroke-linejoin='round'/%3E%3Cpath%20d='M10%2015v9h12v-9'%20fill='none'%20stroke='%23fff'%20stroke-width='3'%20stroke-linejoin='round'/%3E%3C/svg%3E";
const narrowAt = 700;
// END HOME ASSETS

const localCSS = `
:host { display:block; position:relative; isolation:isolate; width:100%; height:100%; min-width:0; min-height:0; }
.dock { position:absolute; inset:0; }
#stage { min-height:0; }
slot { display:block; width:100%; height:100%; }
::slotted(iframe) { display:block; width:100%; height:100%; border:none; }
#here { overflow:hidden; }
#here b { min-width:0; }
.dock[data-width="narrow"][data-signed="in"] #top { grid-template-columns:minmax(60px,1fr) minmax(0,max-content) minmax(60px,1fr); }
#launcher { display:grid; padding:22px 14px; gap:6px; justify-content:center; align-content:start;
            grid-template-columns:repeat(auto-fit,minmax(80px,112px)); overflow:auto; }
#launcher .launch { height:112px; }
#launcher .launch .name { max-width:100%; overflow:hidden; }
#launcher .launch:focus-visible { outline:2px solid var(--acc); }
#net .mark { background:#14181d; }
#net .mark.icon { background:none; }
`;

function container() {
  if (!customElements.get("psibase-home")) {
    customElements.define(
      "psibase-home",
      class extends HTMLElement {
        connectedCallback() {
          const dock = this.shadowRoot?.querySelector(".dock");
          if (!dock) return;
          const resize = (width) => {
            dock.dataset.width = width <= narrowAt ? "narrow" : "wide";
          };
          resize(this.clientWidth);
          this.observer = new ResizeObserver(([entry]) =>
            resize(entry.contentRect.width),
          );
          this.observer.observe(this);
        }
        disconnectedCallback() {
          this.observer?.disconnect();
        }
      },
    );
  }
  return document.createElement("psibase-home");
}
function element(tag, cls, ...children) {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  node.append(...children);
  return node;
}

// Same fallback hue and initial as Home's mark() in src/main.ts.
function mark(id, label, icon, cls = "mark") {
  const letter = element("span", cls, label.charAt(0).toUpperCase());
  letter.setAttribute("aria-hidden", "true");
  let hue = 0;
  for (const ch of id) hue = (hue * 31 + ch.charCodeAt(0)) % 360;
  letter.style.setProperty("--h", String(hue));
  if (
    typeof icon !== "string" ||
    !/^data:image\/(?:svg\+xml|png|jpe?g|webp|gif|avif|x-icon)[;,]/i.test(icon)
  )
    return letter;
  const image = element("img", cls + " icon");
  image.alt = "";
  image.addEventListener("error", () => image.replaceWith(letter), {
    once: true,
  });
  image.src = icon;
  return image;
}

export function homeShell({
  frame,
  icon,
  account,
  name,
  user,
  choose,
  browse,
}) {
  if (!(frame instanceof HTMLIFrameElement))
    throw Error("Home needs a preview frame.");
  const shell = container();
  const root = shell.attachShadow({ mode: "open" });
  const dock = element("div", "dock");
  // Only trusted markup from the installed Home SDK enters this fragment.
  dock.innerHTML = headerHTML;
  const get = (id) => dock.querySelector("#" + id);
  const top = get("top"),
    net = get("net"),
    me = get("me"),
    here = get("here");
  const title = String(name || account || "Project");
  const project = String(account || "project");
  top.setAttribute("aria-label", "Psibase Home");
  const network = "Local chain";
  const caret = () => {
    const c = element("span", "caret", "▾");
    c.setAttribute("aria-hidden", "true");
    return c;
  };
  net.append(
    mark("network", network, homeIcon, "mark net"),
    element("b", "", network),
    caret(),
  );
  net.setAttribute("aria-controls", "launcher");
  dock.dataset.signed = user ? "in" : "out";
  me.hidden = user === undefined || typeof choose !== "function";
  if (!me.hidden) {
    if (user) {
      const who = String(user);
      const avatar = () => mark(who, who, null, "avatar");
      me.append(
        avatar(),
        element("span", "who", element("span", "acct", "@" + who)),
        element("span", "ava", avatar()),
        caret(),
      );
      me.title = "Switch account · @" + who;
    } else {
      me.dataset.call = "1";
      me.append(element("b", "", "Sign in"));
      me.title = "Sign in";
    }
    me.setAttribute("aria-label", me.title);
    me.onclick = () => choose();
  }
  const slot = element("slot"),
    launcher = element("section");
  launcher.id = "launcher";
  launcher.dataset.mode = "normal";
  launcher.setAttribute("aria-label", "Local apps");
  const stage = element("main", "", slot, launcher);
  stage.id = "stage";
  dock.append(stage);
  const appMark = () => mark(project, title, icon);
  const launch = (symbol, label, action) => {
    const button = element(
      "button",
      "launch",
      symbol,
      element("span", "name", label),
    );
    button.type = "button";
    button.title = label;
    button.onclick = action;
    launcher.append(button);
    return button;
  };
  function show(home) {
    dock.dataset.view = home ? "home" : "app";
    launcher.hidden = !home;
    slot.hidden = home;
    frame.inert = home;
    net.setAttribute("aria-expanded", String(home));
    net.title = home ? "Return to " + title : "Home · " + network;
    net.setAttribute("aria-label", net.title);
    here.replaceChildren(
      home ? mark("home", "Home", homeIcon) : appMark(),
      element("b", "", home ? "Home" : title),
    );
  }
  const resume = () => {
    show(false);
    net.focus({ preventScroll: true });
  };
  const appButton = launch(appMark(), title, resume);
  if (typeof browse === "function" && user) {
    const passes = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="14" fill="#087867"/><g fill="none" stroke="#fff" stroke-width="3" stroke-linejoin="round"><rect x="14" y="15" width="36" height="34" rx="5"/><path d="M14 25h36M23 33v8m6-8v8m4-8v8m8-8v8"/></g></svg>';
    const wallet = mark("passes", "Saved passes", "data:image/svg+xml," + encodeURIComponent(passes));
    launch(wallet, "Saved passes", () => browse());
  }
  net.onclick = () => {
    if (!launcher.hidden) return resume();
    show(true);
    appButton.focus({ preventScroll: true });
  };
  root.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !launcher.hidden) {
      event.preventDefault();
      event.stopPropagation();
      resume();
    }
  });
  root.append(element("style", "", dockCSS + localCSS), dock);
  shell.append(frame);
  show(false);
  return shell;
}
