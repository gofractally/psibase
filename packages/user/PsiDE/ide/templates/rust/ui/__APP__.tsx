import { useState } from "react";
import { createRoot } from "react-dom/client";
import wasm from "pside:wasm";
import "./style.css";

function Planner() {
  const [guests, setGuests] = useState(21);
  const [seats, setSeats] = useState(6);
  const tables = wasm.tables(guests, seats);
  const spare = tables * seats - guests;

  return (
    <main>
      <header>Dinner planner</header>
      <h1>How many tables?</h1>
      <label htmlFor="guests">
        Guests <b>{guests}</b>
      </label>
      <input
        type="range"
        id="guests"
        min="1"
        max="36"
        value={guests}
        onChange={(e) => setGuests(e.currentTarget.valueAsNumber)}
      />
      <fieldset>
        <legend>Seats per table</legend>
        {[4, 6, 8].map((size) => (
          <button
            id={"size-" + size} key={size}
            aria-pressed={seats === size}
            onClick={() => setSeats(size)}
          >
            {size}
          </button>
        ))}
      </fieldset>
      <section>
        <output aria-live="polite">
          <strong id="tables">{tables} {tables === 1 ? "table" : "tables"}</strong>
          {spare === 0 ? "All seats filled" : spare + (spare === 1 ? " spare seat" : " spare seats")}
        </output>
        <div className="plan" aria-hidden="true">
          {Array.from({ length: tables }, (_, i) => (
            <div className="table" key={i}>
              {Array.from({ length: seats }, (_, j) => (
                <span key={j} className={i * seats + j < guests ? "filled" : ""} />
              ))}
            </div>
          ))}
        </div>
      </section>
    </main>
  );
}

createRoot(document.getElementById("root")!).render(<Planner />);
