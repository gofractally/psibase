//! Stable insertion slots, a binary backbone and independently chosen chords.
//! Only the node serving these clients needs its own local slot order.
pub const PORTS: usize = 8;
pub fn local(count: usize) -> Vec<Vec<usize>> {
    let mut edges = vec![vec![]; count];
    let mut extra = vec![0u8; count];
    let mut connect = |a: usize, b: usize| {
        edges[a].push(b);
        edges[b].push(a);
    };
    for i in 1..count {
        let parent = (i - 1) / 2;
        connect(i, parent);
        // Each extra parent can accept two children. Assignment is a
        // function of position only, so replacing a slot preserves topology.
        let start = ((i as u64).wrapping_mul(0x9e3779b97f4a7c15) >> 32) as usize % i;
        if let Some(other) = (0..i)
            .map(|offset| (start + offset) % i)
            .find(|&j| j != parent && extra[j] < 2)
        {
            connect(i, other);
            extra[other] += 1;
        }
    }
    edges
}

// Sites use a chorded ring. Each step has its own lanes on a large site.
// On tiny sites we can reuse ports because fewer local edges are present.
pub fn bridges(count: usize, pos: usize, sizes: &[usize]) -> Vec<(usize, usize, usize)> {
    let mut result = vec![];
    if count <= 1 {
        return result;
    }
    let steps = [1, 3, 13, 53];
    let n = steps.iter().filter(|&&s| 2 * s < count).count().max(1);
    for (lane, &step) in steps[..n].iter().enumerate() {
        for other in [(pos + step) % count, (pos + count - step) % count] {
            let stride = |i: usize| (sizes[i].min(PORTS) / n).max(1);
            let width = stride(pos).min(stride(other));
            for k in 0..width {
                let slot = |i: usize| (lane * stride(i) + k) % sizes[i];
                let edge = (slot(pos), other, slot(other));
                if !result.contains(&edge) {
                    result.push(edge);
                }
            }
        }
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_bounded_and_connected() {
        for n in [1, 2, 3, 4, 5, 6, 7, 8, 10, 100, 498, 500, 512, 1024, 2048] {
            let e = local(n);
            let next = local(n + 1);
            for (i, row) in e.iter().enumerate() {
                assert!(row.len() <= 6);
                assert!(i == 0 || row.contains(&((i - 1) / 2)));
                assert!(row.iter().all(|&j| j != i && e[j].contains(&i)));
                assert!(next[i].starts_with(row));
            }
        }
    }
    #[test]
    fn symmetric_site_bridges_within_budget() {
        for n in [2, 3, 4, 7, 8, 27, 107, 512] {
            let sizes: Vec<_> = (0..n).map(|i| 1 + i % 8).collect();
            let all: Vec<_> = (0..n).map(|i| bridges(n, i, &sizes)).collect();
            for (i, edges) in all.iter().enumerate() {
                assert!(edges.iter().any(|&(_, j, _)| j == (i + 1) % n));
                for &(a, j, b) in edges {
                    assert!(all[j].contains(&(b, i, a)));
                }
                for (slot, e) in local(sizes[i]).iter().enumerate() {
                    let cross = edges.iter().filter(|&&(s, _, _)| s == slot).count();
                    assert!(cross + e.len() <= 8);
                    if sizes[i] == 8 {
                        assert!(cross <= 2);
                    }
                }
            }
        }
    }
}
