import { useState } from "react";
import { createRoot } from "react-dom/client";
import wasm from "pside:wasm";
import "./style.css";

function Table({ seats, filled }: { seats: number; filled: number }) {
  return (
    <svg viewBox="-25 -25 50 50" aria-hidden="true">
      <circle r="14" fill="#285a59" />
      {Array.from({ length: seats }, (_, index) => (
        <circle
          key={index}
          cy="-20"
          r="4"
          transform={`rotate(${(360 * index) / seats})`}
          fill={index < filled ? "#b8461b" : "#d4d9d4"}
        />
      ))}
    </svg>
  );
}

function App() {
  const [guests, setGuests] = useState(37);
  const [seats, setSeats] = useState(8);
  const count = wasm.tables(guests, seats);
  const spare = count * seats - guests;

  return (
    <main>
      <header>
        <strong>Round tables</strong>
        <span>C++ · Wasm</span>
      </header>
      <h1>Table planner</h1>
      <label htmlFor="guests">
        Guests <strong>{guests}</strong>
      </label>
      <input
        id="guests"
        type="range"
        min="1"
        max="72"
        value={guests}
        onChange={(e) => setGuests(Number(e.target.value))}
      />
      <fieldset>
        <legend>Seats per table</legend>
        <div className="options">
          {[6, 8, 10].map((size) => (
            <button
              id={"size-" + size} key={size}
              aria-pressed={seats === size}
              onClick={() => setSeats(size)}
            >
              {size}
            </button>
          ))}
        </div>
      </fieldset>
      <section>
        <output aria-live="polite">
          <strong id="tables">{count} {count === 1 ? "table" : "tables"}</strong>
          <span>{spare} spare {spare === 1 ? "seat" : "seats"}</span>
        </output>
        <div className="plan" aria-hidden="true">
          {Array.from({ length: count }, (_, i) => (
            <Table key={i} seats={seats} filled={guests - i * seats} />
          ))}
        </div>
      </section>
    </main>
  );
}

createRoot(document.getElementById("root")!).render(<App />);
