// A parent may have a newer timestamp than one of its children. Keep the
// original order among eligible commits, drawing every child before its parents.
function childFirst(commits) {
  const bySha = new Map();
  const id = (sha) => typeof sha === "string" && sha.length > 0;
  for (const commit of commits) {
    if (
      !id(commit?.sha) ||
      !Array.isArray(commit.parents) ||
      !commit.parents.every(id) ||
      bySha.has(commit.sha)
    )
      throw Error("Invalid or duplicate Git revision.");
    bySha.set(commit.sha, {
      commit,
      index: bySha.size,
      parents: [...new Set(commit.parents)],
      children: 0,
    });
  }
  for (const { parents } of bySha.values()) {
    for (const sha of parents) {
      const parent = bySha.get(sha);
      if (parent) parent.children++;
    }
  }
  const ready = [...bySha.values()].filter((node) => !node.children).reverse();
  const ordered = [];
  while (ready.length) {
    const node = ready.pop();
    ordered.push(node);
    for (const sha of node.parents) {
      const parent = bySha.get(sha);
      if (!parent || --parent.children) continue;
      let i = ready.length;
      while (i && ready[i - 1].index < parent.index) i--;
      ready.splice(i, 0, parent);
    }
  }
  if (ordered.length !== bySha.size) throw Error("Cycle in Git history.");
  return ordered;
}

// Each open lane names the exact SHA it is waiting for. An absent parent
// continues below the page. A new head starts a lane without an incoming line.
// Render row.commit in this order, with lines from this row to the next.
export function revisionGraph(commits, maxLanes = Infinity) {
  let open = [],
    overflow = false;
  return childFirst(commits).map(({ commit, parents }) => {
    // The UI can show a parent list instead of rendering a very wide graph.
    // Stop allocating routing data as soon as we exceed its display budget.
    if (
      overflow ||
      open.length > maxLanes ||
      parents.length > maxLanes ||
      (open.length === maxLanes && !open.some((t) => t.sha === commit.sha))
    ) {
      overflow = true;
      return { commit, lane: maxLanes, color: 0, lines: [] };
    }
    const active = new Map(open.map((track) => [track.sha, track.color]));
    const used = new Set(active.values());
    let nextColor = 0;
    function allocate() {
      while (used.has(nextColor)) nextColor++;
      used.add(nextColor);
      return nextColor;
    }
    let lane = open.findIndex((track) => track.sha === commit.sha);
    if (lane < 0) {
      lane = open.length;
      open.push({ sha: commit.sha, color: allocate() });
    }
    const { color } = open[lane];
    const next = new Map();
    const edges = [];
    function route(from, sha, ink, reserve = true) {
      if (reserve && !next.has(sha))
        next.set(sha, { lane: next.size, sha, color: ink });
      edges.push({ from, sha, color: ink });
    }
    open.forEach((track, from) => {
      if (from !== lane) return route(from, track.sha, track.color);
      // The first parent continues this line. Other parents either branch
      // here or join a lane already waiting for the same revision.
      parents.forEach((sha, i) => {
        if (!i) route(from, sha, color);
        else if (active.has(sha)) route(from, sha, active.get(sha), false);
        else route(from, sha, allocate());
      });
    });
    open = [...next.values()];
    const lines = edges.map(({ from, sha, color }) => ({
      from,
      to: next.get(sha).lane,
      color,
    }));
    return { commit, lane, color, lines };
  });
}
