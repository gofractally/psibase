// A suspended context must not start an old alert on the user's next interaction.
function ringOnce() {
    let context: AudioContext | undefined;
    let deadline: number | undefined;
    function stop() {
        window.clearTimeout(deadline);
        const active = context;
        context = undefined;
        if (active) void active.close().catch(() => {});
    }
    try {
        if (typeof AudioContext !== "function" || (navigator.userActivation && !navigator.userActivation.hasBeenActive)) return stop;
        const audio = (context = new AudioContext());
        const gain = audio.createGain();
        gain.connect(audio.destination);
        const now = audio.currentTime;
        for (const time of [now, now + 0.32]) {
            gain.gain.setValueAtTime(0, time);
            gain.gain.linearRampToValueAtTime(0.028, time + 0.025);
            gain.gain.setValueAtTime(0.028, time + 0.16);
            gain.gain.linearRampToValueAtTime(0, time + 0.23);
        }
        for (const hz of [440, 480]) {
            const tone = audio.createOscillator();
            tone.frequency.value = hz;
            tone.connect(gain);
            tone.onended = stop;
            tone.start(now);
            tone.stop(now + 0.56);
        }
        deadline = window.setTimeout(stop, 1000);
        if (audio.state === "suspended") void audio.resume().catch(stop);
    } catch {
        stop();
    }
    return stop;
}

export function showIncomingCall(icon: HTMLElement, appName: string, caller: HTMLElement, choose: (open: boolean) => void) {
    const banner = document.createElement("section");
    banner.className = "incoming-call";
    banner.setAttribute("aria-label", "Incoming call");
    const details = document.createElement("div");
    details.setAttribute("role", "alert");
    const label = document.createElement("span");
    label.textContent = "Incoming call · " + appName;
    details.append(label, caller);
    const row = document.createElement("div");
    row.append(icon, details);
    const buttons = document.createElement("div");
    const remove = () => {
        window.clearTimeout(hold);
        quiet();
        banner.remove();
    };
    for (const [answer, words] of [
        [false, "Decline"],
        [true, "Open call"],
    ] as const) {
        const button = document.createElement("button");
        button.type = "button";
        button.disabled = true;
        button.textContent = words;
        button.onclick = () => {
            if (button.disabled || !banner.isConnected) return;
            remove();
            choose(answer);
        };
        buttons.append(button);
    }
    banner.append(row, buttons);
    document.body.append(banner);
    const quiet = ringOnce();
    const hold = window.setTimeout(() => {
        for (const button of buttons.querySelectorAll("button")) button.disabled = false;
    }, 500);
    return remove;
}
