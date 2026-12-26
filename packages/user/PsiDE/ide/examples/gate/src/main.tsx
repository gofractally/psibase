import { useState } from 'react'
import { createRoot } from 'react-dom/client'
import wasm from 'pside:wasm'
import './style.css'

function Gate() {
  const [age, change] = useState(59)
  const valid = wasm.fresh(1000 + age, 1000)
  return <main>
    <div className="sun" />
    <header>RUST · WASM</header>
    <h1>{valid ? 'In time' : 'Outside window'}</h1>
    <p>Move the slider to test the issue time.</p>
    <section>
      <strong>{age}</strong> seconds
      <input aria-label="Age" type="range"
        style={{width:'100%',accentColor:'#21765c'}}
        min="-10" max="70" value={age}
        onChange={e => change(+e.target.value)} />
      <div>Timing check only. No ticket is consumed.</div>
    </section>
    <footer>
      <button onClick={()=>change(-6)}>−6 s</button>
      <button onClick={()=>change(59)}>59 s</button>
      <button onClick={()=>change(60)}>60 s</button>
    </footer>
  </main>
}
createRoot(document.getElementById('root')!).render(<Gate />)
