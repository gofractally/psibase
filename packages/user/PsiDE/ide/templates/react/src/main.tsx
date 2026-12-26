import { useState } from "react";
import { createRoot } from "react-dom/client";
import "./style.css";

const steps = [
  "Give your app a name",
  "Make your first change",
  "Try it in the preview",
];

function App() {
  const [done, setDone] = useState(steps.map((_, i) => i === 0));
  const count = done.filter(Boolean).length;
  return (
    <main>
      <header>
        <strong>Launch checklist</strong>
        <span id="progress" aria-live="polite">{count} / {steps.length}</span>
      </header>
      <h1>{count === steps.length ? "Ready to build." : "Your first app"}</h1>
      <progress value={count} max={steps.length} aria-label="Completed steps" />
      {steps.map((step, i) => (
        <label key={step}>
          <input
            type="checkbox"
            checked={done[i]}
            onChange={() => setDone(done.map((on, j) => j === i ? !on : on))}
          />
          <span>{step}</span>
        </label>
      ))}
      <button id="reset" onClick={() => setDone(steps.map(() => false))}>Reset checklist</button>
    </main>
  );
}

createRoot(document.getElementById("root")!).render(<App />);
