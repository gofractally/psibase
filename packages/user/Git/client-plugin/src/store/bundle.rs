//! Self-contained SHA-1 Git v2 bundles. Only the requested branch's graph
//! crosses the repository boundary. No checkout, shell, hooks or Git config.
use super::*;
use flate2::{write::ZlibEncoder, Compression, Decompress, FlushDecompress, Status};
use psibase_client_plugin::{command::Progress, host};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
};

const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_OBJECTS: usize = 16_384;
type Objects = BTreeMap<String, Object>;

fn too_large() -> Error {
    Error::new("Use a bundle up to 16 MiB, 16 MiB expanded, 16,384 objects and 8 MiB per object.")
}

fn malformed() -> Error {
    Error::new("Expected a complete SHA-1 v2 Git bundle with its bases before its deltas.")
}

fn take<'a>(src: &mut &'a [u8], count: usize) -> Result<&'a [u8]> {
    let (out, rest) = src.split_at_checked(count).ok_or_else(malformed)?;
    *src = rest;
    Ok(out)
}

fn byte(src: &mut &[u8]) -> Result<usize> {
    Ok(take(src, 1)?[0] as usize)
}

// Git encodes the object size in little-endian seven-bit groups. Pack
// headers use only the low four bits of the first byte for size.
fn size(src: &mut &[u8], first: usize, mut shift: u32) -> Result<usize> {
    let mut value = first & ((1 << shift) - 1);
    let mut last = first;
    while last & 128 != 0 {
        if shift > 24 {
            return Err(too_large());
        }
        last = byte(src)?;
        value |= (last & 127) << shift;
        shift += 7;
    }
    if value > LIMIT {
        return Err(too_large());
    }
    Ok(value)
}

fn apply_delta(base: &[u8], mut data: &[u8]) -> Result<Vec<u8>> {
    let first = byte(&mut data)?;
    if size(&mut data, first, 7)? != base.len() {
        return Err(malformed());
    }
    let first = byte(&mut data)?;
    let len = size(&mut data, first, 7)?;
    let mut result = Vec::with_capacity(len);
    while !data.is_empty() {
        let code = byte(&mut data)?;
        if code == 0 {
            return Err(malformed());
        }
        let block = if code & 128 == 0 {
            take(&mut data, code)?
        } else {
            let mut arg = |bits: usize, start: usize| -> Result<usize> {
                let mut v = 0;
                for i in 0..bits {
                    if code & (1 << (start + i)) != 0 {
                        v |= byte(&mut data)? << (8 * i);
                    }
                }
                Ok(v)
            };
            let start = arg(4, 0)?;
            let n = arg(3, 4)?;
            base.get(start..)
                .and_then(|s| s.get(..if n == 0 { 65536 } else { n }))
                .ok_or_else(malformed)?
        };
        if result.len() + block.len() > len {
            return Err(malformed());
        }
        result.extend(block);
    }
    if result.len() != len {
        return Err(malformed());
    }
    Ok(result)
}

fn unpack(src: &[u8], selected: &str) -> Result<(String, Objects)> {
    let cut = src
        .windows(2)
        .position(|b| b == b"\n\n")
        .ok_or_else(malformed)?;
    let mut header = std::str::from_utf8(&src[..cut])
        .map_err(|_| malformed())?
        .lines();
    if header.next() != Some("# v2 git bundle") {
        return Err(malformed());
    }
    let wanted = format!("refs/heads/{selected}");
    let mut tip = None;
    for line in header {
        let (id, name) = line.split_once(' ').ok_or_else(malformed)?;
        if !oid(id) || (name != "HEAD" && !name.strip_prefix("refs/heads/").is_some_and(branch)) {
            return Err(malformed());
        }
        if name == wanted && tip.replace(id.to_owned()).is_some() {
            return Err(malformed());
        }
    }
    let tip = tip.ok_or_else(|| Error::new("The bundle has no such branch. Use --branch NAME."))?;
    let pack = &src[cut + 2..];
    if pack.len() < 32 {
        return Err(malformed());
    }
    let (pack, checksum) = pack.split_at(pack.len() - 20);
    if &Sha1::digest(pack)[..] != checksum {
        return Err(Error::new("Git pack checksum mismatch."));
    }
    let mut rest = pack;
    if take(&mut rest, 8)? != b"PACK\0\0\0\x02" {
        return Err(malformed());
    }
    let count = u32::from_be_bytes(take(&mut rest, 4)?.try_into().unwrap()) as usize;
    if count > MAX_OBJECTS {
        return Err(too_large());
    }
    let mut objects = Objects::new();
    let mut offsets = BTreeMap::new();
    let mut total = 0;
    let mut inflated = 0;
    for _ in 0..count {
        let offset = pack.len() - rest.len();
        let first = byte(&mut rest)?;
        let len = size(&mut rest, first, 4)?;
        inflated += len;
        if inflated > MAX_BYTES {
            return Err(too_large());
        }
        let mut base = None;
        let kind = match (first >> 4) & 7 {
            1 => "commit",
            2 => "tree",
            3 => "blob",
            code @ (6 | 7) => {
                let id = if code == 6 {
                    // OFS_DELTA is a biased, big-endian backwards distance.
                    let mut part = byte(&mut rest)?;
                    let mut n = part & 127;
                    while part & 128 != 0 {
                        if n > offset {
                            return Err(malformed());
                        }
                        part = byte(&mut rest)?;
                        n = ((n + 1) << 7) | (part & 127);
                    }
                    offsets
                        .get(&offset.checked_sub(n).ok_or_else(malformed)?)
                        .cloned()
                        .ok_or_else(malformed)?
                } else {
                    take(&mut rest, 20)?
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>()
                };
                let obj = objects.get(&id).ok_or_else(malformed)?;
                base = Some(&obj.bytes);
                obj.kind.as_str()
            }
            _ => return Err(malformed()),
        };
        let mut bytes = vec![0; len + 1];
        let mut inflater = Decompress::new(true);
        let status = inflater
            .decompress(rest, &mut bytes, FlushDecompress::Finish)
            .map_err(|_| malformed())?;
        if status != Status::StreamEnd || inflater.total_out() != len as u64 {
            return Err(malformed());
        }
        take(&mut rest, inflater.total_in() as usize)?;
        bytes.truncate(len);
        if let Some(base) = base {
            bytes = apply_delta(base, &bytes)?;
        }
        total += bytes.len();
        if total > MAX_BYTES {
            return Err(too_large());
        }
        let id = object_id(kind, &bytes);
        let obj = Object {
            id: id.clone(),
            kind: kind.into(),
            bytes,
        };
        offsets.insert(offset, id.clone());
        if objects.insert(id, obj).is_some() {
            return Err(malformed());
        }
    }
    if !rest.is_empty() {
        return Err(malformed());
    }
    Ok((tip, objects))
}

fn pack(branch: &str, tip: &str, objects: &Objects) -> Result<Vec<u8>> {
    let mut data =
        format!("# v2 git bundle\n{tip} refs/heads/{branch}\n{tip} HEAD\n\n").into_bytes();
    let start = data.len();
    data.extend(b"PACK\0\0\0\x02");
    data.extend((objects.len() as u32).to_be_bytes());
    for obj in objects.values() {
        let ty = match obj.kind.as_str() {
            "commit" => 1,
            "tree" => 2,
            "blob" => 3,
            _ => return Err(invalid()),
        };
        let mut n = obj.bytes.len();
        let mut header = (ty << 4) | ((n & 15) as u8);
        n >>= 4;
        while n != 0 {
            data.push(header | 128);
            header = (n & 127) as u8;
            n >>= 7;
        }
        data.push(header);
        let mut encoder = ZlibEncoder::new(&mut data, Compression::fast());
        encoder.write_all(&obj.bytes).map_err(|_| invalid())?;
        encoder.finish().map_err(|_| invalid())?;
    }
    let hash = Sha1::digest(&data[start..]);
    data.extend(hash);
    if data.len() > MAX_BYTES {
        return Err(too_large());
    }
    Ok(data)
}

// Check every link before writing anything. A commit can only be reached
// through a parent link, so membership also proves a fast-forward.
fn reachable(tip: &str, old: Option<&str>, objects: &Objects) -> Result<BTreeSet<String>> {
    let mut seen = BTreeSet::new();
    let mut stack = vec![(tip.to_owned(), "commit")];
    while let Some((id, kind)) = stack.pop() {
        let obj = objects
            .get(&id)
            .filter(|o| o.kind == kind)
            .ok_or_else(malformed)?;
        if seen.insert(id) {
            stack.extend(children(kind, &obj.bytes)?);
        }
    }
    if old.is_some_and(|id| !seen.contains(id)) {
        return Err(Error::new(
            "This branch has diverged. Only fast-forwards are allowed.",
        ));
    }
    Ok(seen)
}

pub(crate) async fn save(name: String, selected: String) -> Result<Progress> {
    if !branch(&selected) {
        return Err(invalid());
    }
    let row = authorize(SERVICE, &name, true).await?;
    let mut refs = parsed(&row.refs)?;
    if refs
        .as_object()
        .ok_or_else(invalid)?
        .keys()
        .any(|s| s.starts_with(&format!("{selected}/")) || selected.starts_with(&format!("{s}/")))
    {
        return Err(invalid());
    }
    let files = host::pick_files(host::PickOptions {
        title: "Choose a complete Git bundle".into(),
        files: true,
        folders: false,
        multiple: false,
    })
    .await?;
    let [file] = files.as_slice() else {
        return Err(Error::new("Supply one Git bundle."));
    };
    if file.size > MAX_BYTES as u64 {
        return Err(too_large());
    }
    let mut src = Vec::with_capacity(file.size as usize);
    while src.len() < file.size as usize {
        let n = (file.size as usize - src.len()).min(host::MAX_READ as usize);
        let part = host::read_file(file.handle, src.len() as u64, n as u32).await?;
        if part.len() != n {
            return Err(malformed());
        }
        src.extend(part);
    }
    let (tip, mut objects) = unpack(&src, &selected)?;
    drop(src);
    let reachable = reachable(&tip, refs[&selected].as_str(), &objects)?;
    let mut next = row.clone();
    let mut batch = Batch::new();
    for id in reachable {
        let mut obj = objects.remove(&id).ok_or_else(malformed)?;
        if let Some(existing) = object(&name, &id).await? {
            if existing.kind != obj.kind || existing.bytes != obj.bytes {
                return Err(invalid());
            }
        } else {
            obj.id = format!("{name}/{id}");
            next.size += obj.bytes.len() as u64;
            batch = batch.put_if(&obj, None);
        }
    }
    refs[&selected] = json!(tip);
    next.refs = refs.to_string();
    next.serial += 1;
    if !batch.put_if(&next, Some(&row)).commit().await? {
        return Err(changed());
    }
    crate::live::changed();
    Ok(super::super::lines(format!(
        "Saved {name}/{selected} at {tip}."
    )))
}

pub(crate) async fn fetch(name: String, selected: String) -> Result<Progress> {
    if !branch(&selected) {
        return Err(invalid());
    }
    let row = authorize(SERVICE, &name, false).await?;
    let refs = parsed(&row.refs)?;
    let tip = refs[&selected]
        .as_str()
        .ok_or_else(|| Error::new("No such branch in Git."))?;
    let mut stack = vec![(tip.to_owned(), "commit")];
    let mut objects = Objects::new();
    let mut total = 0;
    while let Some((id, kind)) = stack.pop() {
        if let Some(existing) = objects.get(&id) {
            if existing.kind != kind {
                return Err(invalid());
            }
            continue;
        }
        let obj = object(&name, &id).await?.ok_or_else(invalid)?;
        total += obj.bytes.len();
        if total > MAX_BYTES || objects.len() >= MAX_OBJECTS {
            return Err(too_large());
        }
        if obj.kind != kind || object_id(kind, &obj.bytes) != id {
            return Err(invalid());
        }
        stack.extend(children(kind, &obj.bytes)?);
        objects.insert(id, obj);
    }
    let bytes = pack(&selected, tip, &objects)?;
    let file = host::save_file(format!("{}.bundle", name.replace('/', "-")))
        .await?
        .ok_or_else(|| Error::new("Choose an output file with -o FILE."))?;
    for (i, part) in bytes.chunks(host::MAX_READ as usize).enumerate() {
        host::write_file(file.handle, i as u64 * host::MAX_READ as u64, part.to_vec()).await?;
    }
    host::finish_file(file.handle).await?;
    Ok(super::super::lines(format!(
        "Exported {name}/{selected} at {tip}."
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(objects: &mut Objects, kind: &str, bytes: &[u8]) -> String {
        let id = object_id(kind, bytes);
        objects.insert(
            id.clone(),
            Object {
                id: id.clone(),
                kind: kind.into(),
                bytes: bytes.to_vec(),
            },
        );
        id
    }
    fn fixture() -> (String, String, Objects) {
        let mut objects = Objects::new();
        let tree = add(&mut objects, "tree", &[]);
        let commit = |parents: &str| {
            format!("tree {tree}\n{parents}author A <a@test> 0 +0000\ncommitter A <a@test> 0 +0000\n\nA message\n")
        };
        let base = add(&mut objects, "commit", commit("").as_bytes());
        let tip = add(
            &mut objects,
            "commit",
            commit(&format!("parent {base}\n")).as_bytes(),
        );
        (tip, base, objects)
    }
    #[test]
    fn selects_complete_branch_with_fast_forward_only() {
        let (tip, base, mut objects) = fixture();
        let hidden = add(&mut objects, "blob", b"other branch");
        let encoded = pack("topic/1", &tip, &objects).unwrap();
        let (head, decoded) = unpack(&encoded, "topic/1").unwrap();
        assert_eq!(head, tip);
        assert_eq!(pack("topic/1", &tip, &decoded).unwrap(), encoded);
        let ids = reachable(&tip, Some(&base), &decoded).unwrap();
        assert_eq!(ids.len(), 3);
        assert!(!ids.contains(&hidden));
        assert!(reachable(&base, Some(&tip), &decoded).is_err());
        assert!(reachable(&hidden, None, &decoded).is_err());
        objects.remove(&base);
        assert!(reachable(&tip, None, &objects).is_err());
    }

    #[test]
    fn malformed_bundles_fail_closed() {
        let (tip, _, objects) = fixture();
        let mut bytes = pack("main", &tip, &objects).unwrap();
        assert!(unpack(&bytes, "other").is_err());
        for end in 0..bytes.len() {
            assert!(unpack(&bytes[..end], "main").is_err());
        }
        *bytes.last_mut().unwrap() ^= 1;
        assert!(unpack(&bytes, "main").is_err());
        assert!(size(&mut [255u8; 8].as_slice(), 255, 4).is_err());
    }

    #[test]
    fn pack_delta_copy_insert_and_bounds() {
        assert_eq!(
            apply_delta(b"abc", &[3, 4, 0x90, 3, 1, b'd']).unwrap(),
            b"abcd"
        );
        for bad in [
            &[2, 3, 0x90, 3][..],
            &[3, 3, 0x90, 4],
            &[3, 3, 0],
            &[3, 2, 0x90, 3],
            &[3, 4, 0x90, 3],
            &[3, 3, 0x91, 1, 3],
        ] {
            assert!(apply_delta(b"abc", bad).is_err());
        }
    }
}
