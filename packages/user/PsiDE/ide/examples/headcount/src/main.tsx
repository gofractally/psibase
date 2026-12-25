import { useState } from 'react'
import { createRoot } from 'react-dom/client'
import './style.css'

const capacity = 64
const show = 'Late show'

function Counter() {
  const [total, setTotal] = useState(28)
  const remaining = capacity - total

  return (
    <main>
      <div className="sun" />
      <header>DOORS OPEN <i>●</i></header>
      <h1>{show}</h1>
      <p>Studio 04 · Main room</p>

      <section>
        <strong>{total}</strong> / {capacity}
        <progress value={total} max={capacity} />
        <div>{remaining ? remaining + ' places left' : 'At capacity'}</div>
      </section>

      <footer>
        <button disabled={!total} onClick={() => setTotal(total - 1)}>− Leave</button>
        <button disabled={!remaining} onClick={() => setTotal(total + 1)}>+ Admit</button>
      </footer>
    </main>
  )
}

createRoot(document.getElementById('root')!).render(<Counter />)
