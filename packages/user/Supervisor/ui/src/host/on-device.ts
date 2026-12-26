import { desktopApple, desktopSupervisor } from "./desktop-ai";

// Private, single-reply channel to the Web Extension's isolated script in
// this very document. Other frames cannot see or answer these messages.
type Request = { action: "status" } | { action: "infer"; input: Record<string, unknown> };
export function onDevice(request: Request, signal: AbortSignal): Promise<string> {
    if (desktopSupervisor()) return desktopApple(request, signal);
    return new Promise((resolve, reject) => {
        signal.throwIfAborted();
        const { port1, port2 } = new MessageChannel();
        const cleanup = () => {
            port1.close();
            signal.removeEventListener("abort", abort);
            clearTimeout(timer);
        };
        function abort() {
            cleanup();
            reject(Error("Apple Intelligence request cancelled."));
        }
        const missing = () => {
            cleanup();
            resolve(JSON.stringify({ error: "Open Psibase AI and enable its Safari Web Extension for this Home network." }));
        };
        const timer = setTimeout(missing, request.action === "status" ? 6500 : 90000);
        signal.addEventListener("abort", abort, { once: true });
        port1.onmessageerror = missing;
        port1.onmessage = ({ data }) => {
            try {
                const text = JSON.stringify(data);
                if (text.length > 1048576 || !data || typeof data !== "object") return missing();
                cleanup();
                resolve(text);
            } catch {
                missing();
            }
        };
        try {
            window.postMessage({ psibaseOnDevice: 1, request }, location.origin, [port2]);
        } catch {
            missing();
        }
    });
}
