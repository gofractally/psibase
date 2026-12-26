// Base-relative half-open edit ranges. Trim common edges, then compute a
// longest common subsequence with bounded working memory for the browser.
export function edits(base, next) {
  let first = 0,
    end = base.length,
    right = next.length;
  while (first < end && first < right && base[first] === next[first]) first++;
  while (end > first && right > first && base[end - 1] === next[right - 1]) {
    end--;
    right--;
  }
  const n = end - first,
    m = right - first;
  if (!n && !m) return [];
  if (!n || !m) return [{ start: first, end, rows: next.slice(first, right) }];
  const width = m + 1;
  if ((n + 1) * width > 2_000_000) return null;
  const lengths = new Uint16Array((n + 1) * width);
  for (let i = n - 1; i >= 0; i--)
    for (let j = m - 1; j >= 0; j--) {
      const k = i * width + j;
      lengths[k] =
        base[first + i] === next[first + j]
          ? lengths[k + width + 1] + 1
          : Math.max(lengths[k + width], lengths[k + 1]);
    }
  const changes = [];
  let i = 0,
    j = 0;
  while (i < n || j < m) {
    if (i < n && j < m && base[first + i] === next[first + j]) {
      i++;
      j++;
      continue;
    }
    const start = first + i,
      from = first + j;
    do {
      const k = i * width + j;
      if (j === m || (i < n && lengths[k + width] >= lengths[k + 1])) i++;
      else j++;
    } while (
      (i < n || j < m) &&
      (i === n || j === m || base[first + i] !== next[first + j])
    );
    changes.push({ start, end: first + i, rows: next.slice(from, first + j) });
  }
  return changes;
}

// Keep terminators in each row. A missing final newline is a real change.
const split = (text) => text?.match(/[^\n]*\n|[^\n]+$/g) || [];
const range = (start, len) =>
  len === 1 ? String(start + 1) : (len ? start + 1 : start) + "," + len;
export function unifiedDiff(left, right) {
  if (left === right) return "";
  const a = split(left),
    b = split(right);
  const changes = edits(a, b) ?? [{ start: 0, end: a.length, rows: b }];
  if (!changes.length)
    return left === undefined ? "Empty file added" : "Empty file removed";
  const lines = [];
  const append = (prefix, text) => {
    lines.push(prefix + (text.endsWith("\n") ? text.slice(0, -1) : text));
    if (!text.endsWith("\n")) lines.push("\\ No newline at end of file");
  };
  let delta = 0;
  for (let i = 0; i < changes.length; ) {
    const start = Math.max(0, changes[i].start - 3),
      here = start + delta,
      at = lines.length;
    let cursor = start;
    lines.push("");
    do {
      const change = changes[i++];
      while (cursor < change.start) append(" ", a[cursor++]);
      while (cursor < change.end) append("-", a[cursor++]);
      for (const row of change.rows) append("+", row);
      delta += change.rows.length - (change.end - change.start);
    } while (i < changes.length && changes[i].start <= cursor + 6);
    const end = Math.min(a.length, cursor + 3);
    while (cursor < end) append(" ", a[cursor++]);
    lines[at] =
      "@@ -" +
      range(start, end - start) +
      " +" +
      range(here, end + delta - here) +
      " @@";
  }
  return lines.join("\n");
}
export function diffText(path, left, right, offset = 0) {
  const text = unifiedDiff(left, right);
  return {
    path,
    length: text.length,
    offset,
    patch: text.slice(offset, offset + 8800),
  };
}
