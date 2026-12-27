// Minimal Home fixture for peer-retention.mts. The installed app list and
// contacts are fixed. The permission store, prompt, settings, notices and
// retention logic are the same modules that Home imports.
import { peerPermission } from "../src/peer-permission";
import { openPrivacy } from "../src/peer-preferences";
import { accessUpdates, retainedPages } from "../src/peer-retention";
import { privacyView } from "../src/privacy-view";

const el: Parameters<typeof privacyView>[0] = (tag, attrs = {}, ...kids) => {
    const node = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
    node.append(...kids);
    return node;
};
const user = () => "alice";
const apps = () => ["discuss"];
const origin = "https://discuss.example.test";
let id = 0;
let frame: HTMLIFrameElement | undefined;
const front = () => frame && !frame.hidden ? "discuss" : undefined;
function display(hidden: boolean) {
    if (!frame) {
        id++;
        frame = el("iframe", { src: origin, sandbox: "allow-scripts allow-same-origin" });
        document.body.append(frame);
    }
    frame.hidden = hidden;
    pages.seen();
}
const pages = retainedPages({
    front,
    open: () => !!frame,
    launch: () => display(true),
    drop() {
        frame?.remove();
        frame = undefined;
    },
});
const update = accessUpdates();
const ui: ReturnType<typeof privacyView> = privacyView(el, name => el("span", {}, "@" + name), {
    control: () => controller, user, appName: name => name, mark: () => el("span"),
    check() {}, open: (_, group) => { document.body.dataset.open = String(group?.[0]); display(false); }, settings() {},
});
const controller = peerPermission({
    user, apps,
    present: page => id === page.id && !!frame,
    front: page => id === page.id && front() === page.app,
    hidden: page => id === page.id && !!frame?.hidden,
    contact: async who => who === "bob",
    ask: ui.ask, settings() {}, flush() {}, reset: ui.reset, connect: openPrivacy,
    refresh(_, allowed) {
        pages.sync(allowed.filter(app => controller.stateOf(app).retained));
        if (frame) {
            const next = update(frame, controller.stateOf("discuss"));
            if (next) frame.contentWindow?.postMessage({ dock: 1, ...next }, origin);
        }
    },
    changed() {
        ui.silence();
        document.querySelector("main")!.replaceChildren(...ui.appRows(apps()), ...ui.privacyRows());
        document.body.dataset.ready = "yes";
    },
    mention: ui.mention,
});
window.addEventListener("message", event => {
    if (event.origin !== origin || !frame || frame.contentWindow !== event.source) return;
    const page = frame;
    controller.message({ app: "discuss", id }, event.data, message => page.contentWindow?.postMessage(message, origin));
});
Object.assign(window, { display, ready: () => controller.stateOf("discuss") });
controller.change("demo");
