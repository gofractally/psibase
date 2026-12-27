//! Native App Store input for `pside verify @account`. The listing selects a
//! folder. Check every Files link, including stored Brotli bytes and UnixFS
//! sizes, before giving that directory to the independent source rebuild.
//! These public reads never use the wallet, a login token or app-supplied URLs.
use crate::{node::Node, pql};
use anyhow::{anyhow, bail, ensure, Context, Result};
use futures_util::{stream, StreamExt, TryStreamExt};
use psibase::files_format::{self as files, Cid, Entry};
use serde::Deserialize;
use serde_json::Value;
use std::{fs, io::Write, path::Path, time::Duration};

const QUERY_LIMIT: usize = 2 << 20;
const PARALLEL: usize = 6;

// Limit the bytes while streaming, including when the server omits a length.
// Transport compression is separate from a stored .br file (part of the CID).
pub(super) async fn body(mut reply: reqwest::Response, limit: usize) -> Result<Vec<u8>> {
    ensure!(
        reply.status().as_u16() == 200,
        "Public read returned HTTP {}",
        reply.status()
    );
    let encoding = reply
        .headers()
        .get("content-encoding")
        .map(|s| s.to_str())
        .transpose()?
        .unwrap_or("identity");
    let br = encoding.eq_ignore_ascii_case("br");
    ensure!(
        br || encoding.eq_ignore_ascii_case("identity"),
        "Unsupported response encoding"
    );
    let bound = if br {
        limit.saturating_add(65536)
    } else {
        limit
    };
    let mut data = Vec::new();
    while let Some(chunk) = reply.chunk().await? {
        ensure!(
            chunk.len() <= bound - data.len(),
            "Oversized network response"
        );
        data.extend_from_slice(&chunk);
    }
    if br {
        return files::compress::decompress(&data, limit)
            .context("Invalid or oversized Brotli response");
    }
    Ok(data)
}

fn request(req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    req.timeout(Duration::from_secs(45))
        .header("Cache-Control", "no-store")
}

// Use the same PQL compiler and response decoder as clpsi. The general
// session transport can carry login credentials and reads unbounded bodies,
// so the public verifier uses its own size-limited requests here.
struct Service<'a> {
    node: &'a Node,
    name: &'static str,
    door: pql::Door,
}

impl<'a> Service<'a> {
    async fn open(node: &'a Node, name: &'static str) -> Result<Self> {
        let reply = request(node.sdk_client().get(node.url(name, "/pql-schema")?))
            .send()
            .await?;
        let door = match reply.status().as_u16() {
            404 | 401 | 403 => pql::Door::Text,
            _ => pql::published(&body(reply, QUERY_LIMIT).await?)
                .map(pql::Door::Pql)
                .unwrap_or(pql::Door::Text),
        };
        Ok(Self { node, name, door })
    }

    async fn query(&self, doc: String) -> Result<Value> {
        let compiled = match &self.door {
            pql::Door::Pql(schema) => match pql::compile(schema, &doc) {
                Ok(pql::Text::Compiled(q)) => Some(q),
                // Some networks publish only part of a query service as
                // PQL. As in Node::read_text, a missing field can still be
                // queried at the same service's text endpoint.
                Err(_) => None,
                Ok(pql::Text::Answered(_)) => bail!("Unexpected introspection request"),
            },
            pql::Door::Text => None,
        };
        let (path, mime, bytes) = match &compiled {
            Some(q) => ("/pql", "application/octet-stream", q.body.clone()),
            None => ("/graphql", "application/graphql", doc.into_bytes()),
        };
        let post = self.node.sdk_client().post(self.node.url(self.name, path)?);
        let reply = request(post)
            .header("Content-Type", mime)
            .body(bytes)
            .send()
            .await?;
        let bytes = body(reply, QUERY_LIMIT).await?;
        let json = match compiled {
            Some(q) => match q
                .answer(&bytes)
                .map_err(|_| anyhow!("Invalid public PQL response"))?
            {
                pql::Answer::Json(data) => data,
                pql::Answer::OtherSchema => {
                    bail!("{} schema changed during verification, retry", self.name)
                }
            },
            None => bytes,
        };
        ensure!(json.len() <= QUERY_LIMIT, "Oversized public query answer");
        let mut answer: Value = serde_json::from_slice(&json)?;
        ensure!(
            answer["data"].is_object()
                && (answer["errors"].is_null()
                    || answer["errors"].as_array().is_some_and(Vec::is_empty)),
            "{} could not answer the public query",
            self.name
        );
        Ok(answer["data"].take())
    }

    async fn listed(&self, account: &str) -> Result<Cid> {
        let data = self
            .query(format!(
                "{{app(account:\"{account}\"){{card{{account version}}}}}}"
            ))
            .await?;
        let card = &data["app"]["card"];
        let name = card["account"]
            .as_str()
            .context("No App Store listing for this account")?;
        let number = psibase::AccountNumber::from_exact(account)?;
        ensure!(
            name == account || name == number.to_string(),
            "App Store returned a different account"
        );
        card["version"]
            .as_str()
            .and_then(Cid::parse)
            .filter(|id| !id.is_raw())
            .context("Listing has no canonical app folder ID")
    }

    async fn folder(&self, account: &str, dir: &Folder, remaining: usize) -> Result<Vec<Link>> {
        let mut seen: Vec<Link> = vec![];
        let mut count = None;
        loop {
            let after = seen.last().map_or("", |link| link.name.as_str());
            let mut data = self.query(format!(
                "{{folder(account:\"{account}\",path:{},first:200,after:{}){{id count hasNextPage endCursor entries{{name kind size handle encoding}}}}}}",
                serde_json::to_string(&format!("/site{}",dir.path))?, serde_json::to_string(after)?
            )).await?;
            let page: Page = serde_json::from_value(data["folder"].take())
                .context("No valid Files folder for this listing")?;
            ensure!(
                Cid::parse(&page.id) == Some(dir.id),
                "Listing and deployed Files folder differ or changed during verification"
            );
            let n = seen.len() + page.entries.len();
            ensure!(
                page.count <= remaining.min(files::MAX_ENTRIES)
                    && page.count == *count.get_or_insert(page.count)
                    && page.entries.len() <= 200
                    && n <= page.count
                    && page.has_next_page == (n < page.count)
                    && (page.count == 0 || !page.entries.is_empty())
                    && page.end_cursor == page.entries.last().map_or("", |link| link.name.as_str()),
                "Malformed or incomplete Files folder page"
            );
            for link in page.entries {
                ensure!(
                    files::name_fault(&link.name).is_none()
                        && !link.name.contains(['\\', ':'])
                        && link.handle.len() == 59
                        && link.kind.len() <= 6
                        && link.encoding.len() <= 2
                        && seen.last().is_none_or(|last| last.name < link.name),
                    "Invalid, duplicate or unordered Files name"
                );
                seen.push(link);
            }
            if !page.has_next_page {
                return Ok(seen);
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    id: String,
    count: usize,
    has_next_page: bool,
    end_cursor: String,
    entries: Vec<Link>,
}

#[derive(Deserialize)]
struct Link {
    name: String,
    kind: String,
    encoding: String,
    handle: String,
    #[serde(deserialize_with = "file_length")]
    size: u64,
}

// Files can encode u64 as a number or a decimal string. Discard the JSON
// before collecting further pages so metadata is bounded per directory link.
fn file_length<'de, D: serde::Deserializer<'de>>(de: D) -> Result<u64, D::Error> {
    match Value::deserialize(de)? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) if s.bytes().all(|b| b.is_ascii_digit()) => s.parse().ok(),
        _ => None,
    }
    .ok_or_else(|| serde::de::Error::custom("Invalid Files size"))
}

struct Folder {
    path: String,
    id: Cid,
    tsize: Option<u64>,
}
struct File {
    path: String,
    id: Cid,
    size: usize,
}

// The number of bytes occupied by a chunk link is independent of its digest.
// Reconstruct the parent before fetching a single file, then check the actual
// bytes against their canonical chunked CID. No size asserted by the server
// for a file or a folder goes unchecked.
fn file_size(cid: Cid, len: usize) -> Result<u64> {
    ensure!(
        len <= 512 << 20 && cid.is_raw() == (len <= files::CHUNK),
        "Invalid Files size or codec"
    );
    if cid.is_raw() {
        return Ok(len as u64);
    }
    let chunks: Vec<_> = (0..len)
        .step_by(files::CHUNK)
        .map(|i| ([0; 32], (len - i).min(files::CHUNK) as u32))
        .collect();
    Ok(files::file_link(&chunks).1)
}

#[derive(Default)]
struct Tree {
    entries: usize,
    ordinary: usize,
    sdk: usize,
    folders: Vec<Folder>,
    files: Vec<File>,
}

impl Tree {
    fn add(&mut self, dir: Folder, links: Vec<Link>) -> Result<()> {
        self.entries += links.len();
        ensure!(self.entries <= 8192, "Too many Files entries");
        let mut entries = Vec::with_capacity(links.len());
        for link in links {
            let id = Cid::parse(&link.handle).context("Invalid Files content ID")?;
            let size = link.size;
            let mut path = format!("{}/{}", dir.path, link.name);
            ensure!(
                path.len() <= 513 && path.matches('/').count() <= files::MAX_DEPTH,
                "Excessive Files path"
            );
            let (kind, encoding, tsize) = match (link.kind.as_str(), link.encoding.as_str()) {
                ("folder", "") if !id.is_raw() && size <= 1 << 30 => {
                    self.folders.push(Folder {
                        path,
                        id,
                        tsize: Some(size),
                    });
                    (files::FOLDER, files::PLAIN, size)
                }
                ("file", "" | "br") => {
                    let encoding = if link.encoding == "br" {
                        path.push_str(files::BR_ENDING);
                        files::BR
                    } else {
                        files::PLAIN
                    };
                    let size = usize::try_from(size)?;
                    let tsize = file_size(id, size)?;
                    if path.starts_with("/site/sdk/") {
                        self.sdk += size;
                    } else {
                        self.ordinary += size;
                    }
                    ensure!(
                        self.files.len() < 4096
                            && self.ordinary <= 64 << 20
                            && self.sdk <= 512 << 20,
                        "App exceeds verification file or byte limits"
                    );
                    self.files.push(File { path, id, size });
                    (files::FILE, encoding, tsize)
                }
                _ => bail!("Invalid Files entry kind or encoding"),
            };
            entries.push(Entry {
                name: link.name,
                cid: id,
                tsize,
                kind,
                encoding,
            });
        }
        if let Some(why) = files::folder_fault(&entries) {
            bail!("Invalid Files folder: {why}");
        }
        let (id, tsize) = files::folder_id(&entries);
        ensure!(
            id == dir.id && dir.tsize.is_none_or(|n| n == tsize),
            "Files folder CID or size mismatch"
        );
        Ok(())
    }
}

async fn download(node: &Node, file: File, root: &Path) -> Result<()> {
    let get = node
        .sdk_client()
        .get(node.url("ipfs", &format!("/ipfs/{}", file.id))?);
    let data = body(request(get).send().await?, file.size).await?;
    ensure!(
        data.len() == file.size && files::handle_of(&data) == file.id,
        "Files content ID or length mismatch"
    );
    fs::File::create_new(root.join(&file.path[1..]))?.write_all(&data)?;
    Ok(())
}

/// `dest` must be a new directory inside the caller's private scratch.
/// The caller discards that scratch on failure and after verifying the app.
pub(super) async fn fetch(node: &Node, account: &str, dest: &Path) -> Result<String> {
    ensure!(
        psibase_broker::valid_app(account),
        "Invalid App Store account"
    );
    let store = Service::open(node, "appstore").await?;
    let id = store.listed(account).await?;
    let ipfs = Service::open(node, "ipfs").await?;
    let mut tree = Tree::default();
    tree.folders.push(Folder {
        path: String::new(),
        id,
        tsize: None,
    });
    // At each depth the parent links have been checked. Resolve sibling
    // directories in parallel, with the same concurrency bound as files.
    while !tree.folders.is_empty() {
        let remaining = 8192 - tree.entries;
        let ipfs = &ipfs;
        let mut pending = stream::iter(std::mem::take(&mut tree.folders))
            .map(|dir| async move {
                let links = ipfs.folder(account, &dir, remaining).await?;
                Ok::<_, anyhow::Error>((dir, links))
            })
            .buffer_unordered(PARALLEL);
        while let Some((dir, links)) = pending.try_next().await? {
            let path = dest.join(dir.path.trim_start_matches('/'));
            tree.add(dir, links)?;
            fs::create_dir(path)?;
        }
    }
    ensure!(
        tree.files
            .iter()
            .any(|file| file.path == "/psibase.json" && file.size <= 262144),
        "No valid psibase.json in the App Store folder"
    );
    stream::iter(tree.files)
        .map(|file| download(node, file, dest))
        .buffer_unordered(PARALLEL)
        .try_collect::<Vec<_>>()
        .await?;
    let manifest: Value = serde_json::from_slice(&fs::read(dest.join("psibase.json"))?)?;
    ensure!(
        manifest.is_object() && manifest.get("account").is_none_or(|name| name == account),
        "App manifest names a different account"
    );
    ensure!(
        store.listed(account).await? == id,
        "App Store listing changed, retry verification"
    );
    Ok(id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::tests::{body_of, node_playing};
    use psio::graphql::{service, Limits};
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(psio::GraphqlObject)]
    struct Card {
        account: String,
        version: String,
    }
    #[derive(psio::GraphqlObject)]
    struct App {
        card: Card,
    }
    struct Store(Cid);
    #[psio::graphql_object]
    impl Store {
        fn app(&self, account: String) -> Option<App> {
            (account == "tickets").then(|| App {
                card: Card {
                    account,
                    version: self.0.to_string(),
                },
            })
        }
    }

    // The App Store speaks PQL only. Files answers text queries and returns
    // the stored bytes by CID. Use the real clpsi network adapter for both.
    async fn fixture(fault: &str) -> Result<String> {
        let data = br#"{"account":"tickets"}"#;
        let file = Cid::of_chunk(data);
        let root = files::folder_id(&[Entry::of_link(
            "psibase.json",
            file,
            data.len() as u64,
            files::FILE,
        )])
        .0;
        let fault = fault.to_owned();
        let listings = AtomicUsize::new(0);
        let (mut node, _, requests) = node_playing(move |line, request| {
            let headers = String::from_utf8_lossy(request).to_ascii_lowercase();
            match line {
                "GET /pql-schema HTTP/1.1" if headers.contains("host: appstore.") => (
                    "200 OK",
                    String::new(),
                    service::published_schema::<Store>().unwrap().0,
                ),
                "POST /pql HTTP/1.1" => {
                    let version =
                        if listings.fetch_add(1, Ordering::Relaxed) > 0 && fault == "changed" {
                            Cid::node([31; 32])
                        } else {
                            root
                        };
                    (
                        "200 OK",
                        String::new(),
                        service::answer(&Store(version), &body_of(request), &Limits::default()),
                    )
                }
                "POST /graphql HTTP/1.1" => {
                    let name = if fault == "path" {
                        "../bad"
                    } else {
                        "psibase.json"
                    };
                    let id = if fault == "folder" {
                        Cid::node([42; 32])
                    } else {
                        root
                    };
                    let count = if fault == "missing" { 2 } else { 1 };
                    let answer = json!({"data":{"folder":{
                        "id":id.to_string(), "count":count, "entries":[{
                            "name":name,"kind":"file","size": data.len().to_string(),
                            "handle":file.to_string(),"encoding":""
                        }],"hasNextPage":false,"endCursor":name
                    }}});
                    ("200 OK", String::new(), answer.to_string().into_bytes())
                }
                _ if line == format!("GET /ipfs/{file} HTTP/1.1") => {
                    let mut bytes = data.to_vec();
                    match fault.as_str() {
                        "short" => {
                            bytes.pop();
                        }
                        "long" => bytes.push(0),
                        "file" => bytes[0] ^= 1,
                        _ => (),
                    }
                    (
                        "200 OK",
                        "Content-Encoding: br\r\n".into(),
                        files::compress::compress(&bytes, 2),
                    )
                }
                // Mixed-mode service: the schema lacks the Files folder query.
                "GET /pql-schema HTTP/1.1" => {
                    ("200 OK", String::new(), crate::pql::tests::schema_of_root())
                }
                _ => ("404 Not Found", String::new(), vec![]),
            }
        })
        .await;
        node.token = Some("private".into());
        let scratch = crate::pside_build::Scratch::new(&std::env::temp_dir())?;
        let dest = scratch.0.join("app");
        let cid = fetch(&node, "tickets", &dest).await?;
        assert_eq!(cid, root.to_string());
        assert_eq!(fs::read(dest.join("psibase.json"))?, data);
        let requests = requests.lock().unwrap();
        assert!(requests.iter().all(|r| !String::from_utf8_lossy(r)
            .to_ascii_lowercase()
            .contains("authorization:")));
        assert_eq!(
            requests
                .iter()
                .filter(|r| r.starts_with(b"POST /pql "))
                .count(),
            2
        );
        Ok(cid)
    }

    #[tokio::test]
    async fn only_the_listed_folder_and_matching_bytes_are_accepted() {
        fixture("").await.unwrap();
        for fault in [
            "folder", "missing", "path", "file", "long", "short", "changed",
        ] {
            assert!(fixture(fault).await.is_err(), "{fault}");
        }
    }

    #[test]
    fn stored_brotli_name_and_multichunk_size_are_in_the_commitment() {
        let chunks = [
            (files::sha256(&[1]), files::CHUNK as u32),
            (files::sha256(&[2]), 7),
        ];
        let (cid, tsize) = files::file_link(&chunks);
        let len = files::CHUNK + 7;
        assert_eq!(file_size(cid, len).unwrap(), tsize);
        assert!(file_size(cid, 10).is_err());
        let (id, size) = files::folder_id(&[Entry::of_link("main.js.br", cid, tsize, files::FILE)]);
        let link = || Link {
            name: "main.js".into(),
            kind: "file".into(),
            encoding: "br".into(),
            handle: cid.to_string(),
            size: len as u64,
        };
        let folder = || Folder {
            path: "/site".into(),
            id,
            tsize: Some(size),
        };
        let mut tree = Tree::default();
        tree.add(folder(), vec![link()]).unwrap();
        assert_eq!(tree.files[0].path, "/site/main.js.br");
        let mut altered = link();
        altered.encoding.clear();
        assert!(Tree::default().add(folder(), vec![altered]).is_err());
        assert!(Tree::default().add(folder(), vec![link(), link()]).is_err());
        let mut wrong_size = folder();
        wrong_size.tsize = Some(size + 1);
        assert!(Tree::default().add(wrong_size, vec![link()]).is_err());
    }
}
