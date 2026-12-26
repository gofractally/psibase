import { Camera, CheckCircle2, ScanLine, XCircle } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { dock } from "@psibase/common-lib";

import { framed, home } from "./lib/home";
import { type EventInfo, when } from "./lib/plugin";
import { useSession, why } from "./lib/session";

type Result = { passed: boolean; message: string };
export function Scanner({ event: e }: { event: EventInfo }) {
    const { plugin } = useSession();
    const video = useRef<HTMLVideoElement>(null);
    const [running, start] = useState(false);
    const [checking, check] = useState(false);
    const [result, set] = useState<Result>();
    useEffect(() => {
        if (!running) return;
        let done = false,
            stream: MediaStream | undefined,
            timer: number | undefined;
        const close = () => {
            done = true;
            stream?.getTracks().forEach((track) => track.stop());
            clearTimeout(timer);
        };
        const fail = (error: unknown) => {
            if (!done) set({ passed: false, message: why(error) });
            start(false);
            close();
        };
        const hide = () => {
            if (document.hidden || !dock.visible()) {
                close();
                start(false);
                check(false);
            }
        };
        const unsubscribe = dock.onVisibility(hide);
        document.addEventListener("visibilitychange", hide);
        const open = async () => {
            if (framed()) await home("camera");
            if (done) return;
            if (!navigator.mediaDevices)
                throw new Error("Open Home over HTTPS to use the camera.");
            stream = await navigator.mediaDevices.getUserMedia({
                video: { facingMode: { ideal: "environment" } },
                audio: false,
            });
            if (done || !video.current) return close();
            const player = video.current;
            player.srcObject = stream;
            await player.play();
            const { default: decode } = await import("jsqr");
            const canvas = document.createElement("canvas");
            const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
            const read = async () => {
                if (done) return;
                if (player.readyState >= 2 && player.videoWidth) {
                    const scale = Math.min(
                        1,
                        960 / Math.max(player.videoWidth, player.videoHeight),
                    );
                    canvas.width = player.videoWidth * scale;
                    canvas.height = player.videoHeight * scale;
                    ctx.drawImage(player, 0, 0, canvas.width, canvas.height);
                    const image = ctx.getImageData(
                        0,
                        0,
                        canvas.width,
                        canvas.height,
                    );
                    const code = decode(image.data, image.width, image.height, {
                        inversionAttempts: "dontInvert",
                    });
                    if (code) {
                        if (code.binaryData.length !== 72)
                            throw new Error("Ask for a Tickets entry code.");
                        // Stop the stream before submission. Only a matching receipt
                        // from the plugin is a success. A timeout isn't a denial.
                        stream?.getTracks().forEach((t) => t.stop());
                        check(true);
                        try {
                            const message = await plugin.call("consume", {
                                event: String(e.id),
                                code: Uint8Array.from(code.binaryData),
                            });
                            if (!done)
                                set({
                                    passed: message === "Admit one",
                                    message,
                                });
                        } finally {
                            check(false);
                        }
                        start(false);
                        return;
                    }
                }
                timer = window.setTimeout(() => void read().catch(fail), 125);
            };
            await read();
        };
        void open().catch(fail);
        return () => {
            unsubscribe();
            document.removeEventListener("visibilitychange", hide);
            close();
        };
    }, [running, e.id, plugin]);
    return (
        <div className="stack">
            <h2>{e.title}</h2>
            <small>
                {when(e)} · {e.venue}
            </small>
            {running && !checking && <video playsInline muted ref={video} />}
            {checking ? (
                <p role="status">
                    Checking with the node… Wait before admitting.
                </p>
            ) : (
                result && (
                    <div
                        className={
                            result.passed ? "result green" : "result red"
                        }
                        role="status"
                    >
                        {result.passed ? <CheckCircle2 /> : <XCircle />}
                        <h2>
                            {result.passed ? result.message : "Do not admit"}
                        </h2>
                        {!result.passed && <p>{result.message}</p>}
                    </div>
                )
            )}
            {!checking && (
                <button
                    onClick={() => {
                        set(undefined);
                        start(!running);
                    }}
                >
                    <Camera />
                    {running
                        ? "Stop camera"
                        : result
                          ? "Scan next ticket"
                          : "Start camera"}
                </button>
            )}
        </div>
    );
}
export function Usher({ route }: { route?: string }) {
    const { desk } = useSession();
    const assigned = new Set(
        desk.ushers.filter((u) => u.account === desk.me).map((u) => u.event),
    );
    const events = desk.events.filter((e) => assigned.has(e.id));
    const selected = events.find((e) => String(e.id) === route);
    return (
        <div className="narrow">
            <h1>Check in</h1>
            {selected ? (
                <>
                    <a className="back" href="#check">
                        Choose another event
                    </a>
                    <section className="panel">
                        <Scanner key={route} event={selected} />
                    </section>
                </>
            ) : (
                <>
                    <p>
                        Choose the event you’re working. Stay online and wait
                        for a green confirmation before admitting each guest.
                    </p>
                    {events.map((e) => (
                        <a
                            className="panel hover row"
                            href={"#check/" + e.id}
                            key={String(e.id)}
                        >
                            <div>
                                <h2>{e.title}</h2>
                                <small>{when(e)}</small>
                            </div>
                            <ScanLine />
                        </a>
                    ))}
                    {!events.length && (
                        <div className="empty">
                            <ScanLine />
                            <h2>No assignments</h2>
                            <p>
                                An organizer can appoint you as an Usher from
                                their event page.
                            </p>
                        </div>
                    )}
                </>
            )}
        </div>
    );
}
