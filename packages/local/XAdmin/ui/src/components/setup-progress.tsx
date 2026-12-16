// THE ONE SCREEN OF A NETWORK BEING SET UP, from the press of "Boot" to its end (gofractally/psibase#2552): one bar
// for the whole, the time since the press, and the five steps with their counts. What it shows is made in
// src/lib/boot-setup.ts; nothing here can be pressed.
import { type SetupView, elapsedWords } from "@/lib/boot-setup";

import { cn } from "@shared/lib/utils";

/** The moving mark of a step with no count; none where the person asked for less motion. */
const WORKING =
    "@keyframes setup-working{from{transform:translateX(0)}to{transform:translateX(200%)}}.setup-working{animation:setup-working 1.2s ease-in-out infinite alternate}@media (prefers-reduced-motion: reduce){.setup-working{animation:none}}";

const SAID = { waiting: "", now: "now", done: "done" } as const;

export const SetupProgress = ({ view, network }: { view: SetupView; network: string }) => {
    const current = view.steps.find((step) => step.key === view.current);
    return (
        <div className="mx-auto w-full max-w-xl" data-testid="setup-progress" data-current={view.current}>
            <style>{WORKING}</style>
            <h1 className="text-2xl font-semibold tracking-tight">Setting up {network}</h1>
            <div className="mt-5 flex items-center gap-3">
                <div
                    role="progressbar"
                    aria-label={`Setting up ${network}`}
                    aria-valuemin={0}
                    aria-valuemax={100}
                    aria-valuenow={view.percent}
                    data-testid="setup-bar"
                    className="bg-muted h-2 min-w-0 flex-1 overflow-hidden rounded-full"
                >
                    <div className="bg-foreground h-full rounded-full transition-[width] duration-500 motion-reduce:transition-none" style={{ width: `${view.percent}%` }} />
                </div>
                <span className="w-10 text-right text-sm tabular-nums" data-testid="setup-percent">
                    {view.percent}%
                </span>
                <span className="text-muted-foreground w-12 text-right text-sm tabular-nums" data-testid="setup-elapsed">
                    {elapsedWords(view.elapsed)}
                </span>
            </div>
            {/* (For a screen reader: the step that is going on, said when it changes; the list below is the same for the eye.) */}
            <p className="sr-only" aria-live="polite" data-testid="setup-now">
                {current ? current.label : ""}
            </p>
            <ul className="mt-5 grid gap-2">
                {view.steps.map((step) => (
                    <li key={step.key} className={cn("flex items-center gap-3 text-sm", step.status === "waiting" && "text-muted-foreground")} data-testid={`setup-step-${step.key}`} data-status={step.status}>
                        <span className="text-muted-foreground w-10 shrink-0">{SAID[step.status]}</span>
                        <span className={cn("min-w-0 flex-1", step.status === "now" && "font-medium")}>{step.label}</span>
                        {step.count ? (
                            <span className="shrink-0 tabular-nums">
                                {step.count.done} of {step.count.of}
                            </span>
                        ) : step.status === "now" ? (
                            // (A step that cannot say how far it is shows that it is working; still where motion is not wanted.)
                            <span className="bg-muted relative h-2 w-16 shrink-0 overflow-hidden rounded-full" aria-hidden="true" data-testid="setup-working">
                                <span className="bg-foreground/60 setup-working absolute inset-y-0 left-0 w-1/3 rounded-full" />
                            </span>
                        ) : null}
                    </li>
                ))}
            </ul>
        </div>
    );
};
