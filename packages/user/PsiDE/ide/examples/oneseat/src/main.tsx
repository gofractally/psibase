import { useState } from "react";
import { createRoot } from "react-dom/client";
import { attempt } from "./rules.mjs";
import "./style.css";

const guests = ["Alice", "Bob"] as const;

function Chair() {
  return (
    <svg viewBox="0 0 132 132" aria-hidden="true">
      <circle cx="68" cy="66" r="58" fill="#ffeca3" />
      <path d="M17 105h105" stroke="#17352f" strokeWidth="3" />
      <g fill="none" stroke="#17352f" strokeWidth="6" strokeLinecap="round">
        <path d="M36 35l6 38-5 31m55-31 6 31M75 35l1 37" />
      </g>
      <rect x="31" y="26" width="51" height="28" rx="8" fill="#17352f" />
      <path d="M44 41h24" stroke="#ffeca3" strokeWidth="5" strokeLinecap="round" />
      <rect x="34" y="64" width="66" height="13" rx="5" fill="#17352f" />
      <path d="M99 22q1 17 16 17-15 1-16 17-1-16-16-17 15 0 16-17" fill="#215947" />
    </svg>
  );
}

function App() {
  const [seat, setSeat] = useState({
    owner: null as string | null,
    notice: "Choose a guest to reserve the seat.",
  });

  return (
    <main>
      <header>
        <h1>One Seat</h1>
        <span>Offline demo</span>
      </header>
      <article aria-label="Linocut workshop">
        <div className="poster">
          <div>
            <small>Print studio</small>
            <h2>Linocut<br />workshop</h2>
          </div>
          <Chair />
        </div>
        <div className="ticket">
          <span id="seat-label">{seat.owner ? "Reserved by" : "Seat 01"}</span>
          <output id="owner" aria-labelledby="seat-label">{seat.owner || "Available"}</output>
        </div>
      </article>
      {guests.map((guest) => (
        <section key={guest} aria-label={guest}>
          <h3><i aria-hidden="true">{guest[0]}</i>{guest}</h3>
          {(["reserve", "cancel"] as const).map((action) => (
            <button
              id={action + "-" + guest.toLowerCase()}
              key={action}
              onClick={() => setSeat((s) => attempt(s.owner, guest, action))}
            >
              {action === "reserve" ? "Reserve" : "Cancel"}
            </button>
          ))}
        </section>
      ))}
      <p id="notice" role="status">{seat.notice}</p>
    </main>
  );
}

createRoot(document.getElementById("root")!).render(<App />);
