// host-console.mjs: WHAT THE HOSTS OF CLIENT PLUGINS WRITE TO THEIR OWN CONSOLE, HEARD BY A WALK.
//
// A host is a shared worker (`psibase-client-host:<chain>:<person>[><role>]`), and what a shared worker writes to its
// console reaches no page: a walk that hears its page alone cannot say why a host refused (a plugin that did not
// start, a read asked again, a memory that could not be had). `hearHosts(browser)` attaches to every host of the
// browser as it is made and keeps each line it writes: `{ at, host, type, text }`, `host` being the part of the
// worker's name after the chain. Chromium only (its protocol); another engine: null.
//
// A HOST THAT IS LISTENED TO MUST NOT BE HELD. When the last page of a host goes and a page asks for the same host
// again (every fresh load does), the browser starts the worker anew under the SAME target and, because somebody is
// attached to it, holds it before its first line until the listener says go: a listener that never says it leaves
// the host's script asked for and never answered, and the page waits for a host that does not come. So the word
// (`Runtime.runIfWaitingForDebugger`) is said at the attach, at every start anew the browser tells of
// (`Inspector.targetReloadedAfterCrash`), and again every 300 ms to every host listened to: it does nothing to a
// host that is not waiting.
export const hearHosts = async (browser) => {
    if (browser.browserType().name() !== "chromium") return null;
    const root = await browser.newBrowserCDPSession();
    /** Every line heard, in the order it came. */
    const lines = [];
    const hosts = new Map(); // target -> { name }
    const bySession = new Map();
    let n = 0;
    const tell = (sessionId, method) => root.send("Target.sendMessageToTarget", { sessionId, message: JSON.stringify({ id: ++n, method }) }).catch(() => undefined);
    const nameOf = (target) => String(target.title).replace(/^psibase-client-host:[^:]*:/, "");
    const attach = async (target) => {
        if (target.type !== "shared_worker" || !/^psibase-client-host:/.test(target.title) || hosts.has(target.targetId)) return;
        const host = { name: nameOf(target) };
        hosts.set(target.targetId, host);
        const attached = await root.send("Target.attachToTarget", { targetId: target.targetId, flatten: false }).catch(() => undefined);
        if (!attached) return;
        bySession.set(attached.sessionId, host);
        await tell(attached.sessionId, "Inspector.enable");
        await tell(attached.sessionId, "Runtime.enable");
        await tell(attached.sessionId, "Runtime.runIfWaitingForDebugger");
    };
    root.on("Target.receivedMessageFromTarget", ({ sessionId, message }) => {
        const host = bySession.get(sessionId);
        if (!host) return;
        let said;
        try {
            said = JSON.parse(message);
        } catch {
            return;
        }
        if (said.method === "Inspector.targetReloadedAfterCrash") return void tell(sessionId, "Runtime.runIfWaitingForDebugger");
        if (said.method !== "Runtime.consoleAPICalled") return;
        const text = (said.params.args ?? []).map((a) => (a.value !== undefined ? String(a.value) : (a.description ?? ""))).join(" ");
        lines.push({ at: Date.now(), host: host.name, type: said.params.type, text });
    });
    root.on("Target.targetCreated", ({ targetInfo }) => void attach(targetInfo));
    root.on("Target.targetInfoChanged", ({ targetInfo }) => {
        const host = hosts.get(targetInfo.targetId);
        if (host) host.name = nameOf(targetInfo);
        else void attach(targetInfo);
    });
    await root.send("Target.setDiscoverTargets", { discover: true });
    setInterval(() => {
        for (const sessionId of bySession.keys()) void tell(sessionId, "Runtime.runIfWaitingForDebugger");
    }, 300).unref();
    return { lines };
};
