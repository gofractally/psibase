# LuckyBlock Coin Pusher

A local 3D arcade game using LuckyBlock’s WebAssembly worker and point calculation. The standalone download includes a playable build. It never signs in, submits a share or pays POW.

## Play

Serve the preview folder from this directory with a local HTTP server.

```sh
python3 -m http.server 8765 --bind 127.0.0.1 --directory preview
```

Open [Coin Pusher](http://127.0.0.1:8765/) in a WebGL 2 browser.

- Tap **←** or **→** to nudge the chute. Hold an arrow to slide continuously. Release to keep that position. You can also drag the chute, pegboard or slider.
- Press **Drop coin** or Space for a single drop.
- Turn on **Auto play** to mine continuously in back-to-back 1.7-second windows. A coin drops at the current position for each window. If the previous coin is still in the pegs, the next search starts while the chute clears. Adjust your aim at any time for the next coin. **Stop auto** lets the current drop finish and stops the next one. Auto play pauses while the tab is hidden, resumes when it becomes visible, and resets to off on reload.
- The copper-colored coin is yours. Follow it down the board, over the moving shelf and into the pile.
- Drag outside the pegboard to orbit. Scroll to zoom. Choose **Cabinet**, **Pegboard**, **Shelf** or **Side** to reset the camera to a preset.
- The speaker button remembers mute across reloads. Fullscreen is available in browsers that support it.

Each play releases one copper coin. The initial spin and speed vary with each release, so two drops from the same position can take different routes. The trip through the pegs typically takes about 1.3 seconds. The pusher runs continuously on a 2.1-second cycle. Time a drop to land as the shelf pulls back. Hiding the tab pauses the cabinet and cancels unfinished mining.

**Coins pushed** counts real falls over the open edge after the first drop. A coin can tip over several strokes after it landed. It keeps its momentum and can collide with other coins all the way into the tray. After the initial pile settles, each manual or automatic drop adds exactly one coin.

**In tray** shows the number of coins currently held behind the glass. Misses and cancelled drops leave the floor closed. When the worker returns a winning result, the display turns green and the floor slides back to let the coins fall through. Coins that land after the floor closes stay for the next win. The Local play badge keeps the last winning point amount visible through subsequent misses. Emptying the tray leaves the running totals unchanged.

**Mining points** come from the local worker, which runs for up to 1.7 seconds per drop. The best digest and number of attempts select a LuckyBlock award. Points equal the award multiplied by the attempt count divided by 1,000. For example, a 10× award after 6,200 attempts earns 62 points. The displayed leading-zero count is for reference. The mining result controls only the tray floor. Physics determines how many coins fall. A drop can earn points without a spill or knock several coins over the edge and earn zero points.

## Develop

Use Node 22 with npm. From the Psibase source tree, first build LuckyBlock to provide the generator at `build/share/psibase/apps/LuckyBlock.app/site/pow.wasm`. The downloadable build includes the generator, worker and scoring module for independent use.

```sh
npm ci
npm run build
npm test
```

Auto play sends one extra practice ticket to the worker in advance. At the end of each window, the worker starts that ticket immediately on its own clock. The cabinet replenishes the queue when it releases a coin. A stopped or hidden cabinet cannot keep the queue running. Live network work always ends at its original deadline.

The source build bundles the worker and score functions from `packages/user/WasmPow/ui/src/miner`. The standalone build reuses the downloaded runtime files. Both copy the Rapier module from the pinned dependency and bundle the Three.js scene into `preview/app.js`.

The renderer uses perspective projection and instanced metal coins with embossed faces, modeled rims and milled edges. The peg locations, pusher dimensions and angled ramp are shared by the renderer and the physics model. A coin balance at the crown of a peg gets a small nudge to avoid a stall.

The peg channel keeps the coin upright. Its exit position, rotation and velocities transfer to the cabinet at the bottom of the glass. All loose coins, the moving shelf, the playfield, its open edge and the tray share one Rapier world. The game advances at 120 Hz with two cabinet solver steps per tick. The pusher wakes sleeping bodies just before contact. Tests exercise the controls, repeated drops, unforced spills, tray clearing, forward movement and pusher clearance.

## Performance checks

With the preview running, `node render.cjs` runs the complete cabinet in headless Google Chrome on macOS at 1440 × 900 with Metal. It reports the browser animation frame rate over 1.8 seconds around one real 1.7-second local drop. These are browser callback timings on one Mac. Actual display cadence, mobile performance, and proof throughput depend on the device and browser.

`node bench.cjs` and `node with-mining.cjs` measure a separate simplified shelf with up to 240 coins. Two physics steps averaged about 2.2 ms per 60 Hz frame on an Apple M5 Max with the worker running. That measurement excludes rendering and the detailed cabinet. The accompanying logs are individual runs.
