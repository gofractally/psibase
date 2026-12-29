//! THE CLIENT PLUGIN: the app's logic on the person's own device.
//!
//! What it is. A wasm file served from the app's site
//! (`/client/client-plugin.wasm`). The browser's supervisor loads it for a page;
//! the terminal client `psicl` loads the very same file. It is the ONLY
//! thing either of them talks to.
//!
//! Why it exists. A page must not build transactions or hold a session:
//! whatever a page can do, any script on that page can do. So the page (and
//! the terminal view) only say what the person wants: "add this". This
//! plugin turns that into an action of the app's service, and the HOST (the
//! supervisor, or `psicl`) signs and sends it. The plugin never sees a key.
//!
//! What would go wrong without it. Each view (page, terminal) would carry
//! its own copy of the logic, and each could get it differently wrong.
//! Written once here, a third kind of client needs only a new view.
//!
//! How it is written. As `async` functions that never block: each request
//! is a task, and `.await` is where it waits for the host's answer. The
//! plugin can reach nothing but the host (`host::...`): no network, no
//! storage, no screen.

pub use todo_client_api as api;

use api::{events, ApiHandler, Item};
use psibase::ServiceWrapper;
use psibase_client_plugin::command::Progress;
use psibase_client_plugin::{
    envelope, host, kind, Connection, Edge, Error, Notify, Page, PageInfo, Result,
};
use serde::Deserialize;
use todo_service::Wrapper as Service;

/// The same limit the service has. Checking it here too gives the person an
/// answer at once, in plain words, before anything is sent. The service
/// still checks: this copy is a courtesy, not the guard.
const MAX_TEXT: usize = todo_service::MAX_TEXT;

struct Todo;

// ---------------------------------------------------------------------------
// WHO IS ASKING
// ---------------------------------------------------------------------------

/// The account that is signed in, or a refusal.
fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

/// Refuses unless the request comes from THIS app's own view.
///
/// The host stamps every message with who sent it (`sender`) and with the
/// app whose view started the chain of requests (`origin`). A plugin cannot
/// fake either. Without this check any other app's plugin could ask for the
/// person's list, or change it, the moment its page was open.
fn own_view_only() -> Result<()> {
    if host::origin() == host::service() && envelope::is_view(&host::sender()) {
        Ok(())
    } else {
        Err(Error::new("this is for the to-do app's own view"))
    }
}

// ---------------------------------------------------------------------------
// THE THREE CHANGES
// ---------------------------------------------------------------------------

/// One change to the list: the action that makes it, and what it means in
/// plain words.
///
/// THE WORDS ARE PART OF THE ACTION. Whoever is asked to approve an action,
/// or told that it happened, should read words a person would use, written
/// by the app that knows what the action means. So each action is built
/// together with its description, in one place, and they cannot drift
/// apart.
struct Change {
    action: psibase::Action,
    /// Before it happens, for whoever must agree: `Add "Buy milk" to your to-do list`.
    says: String,
    /// After it happened, for whoever asked: `Added "Buy milk" to your to-do list`.
    did: String,
}

fn adding(text: &str) -> Result<Change> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Error::new("Write what is to be done."));
    }
    if text.len() > MAX_TEXT {
        return Err(Error::new(format!(
            "That is too long: an item is at most {MAX_TEXT} characters."
        )));
    }
    Ok(Change {
        // `Service::pack()` builds an action of the app's service with its
        // arguments packed. It sends nothing.
        action: Service::pack().add(text.to_string()),
        says: format!("Add \"{text}\" to your to-do list"),
        did: format!("Added \"{text}\" to your to-do list"),
    })
}

fn finishing(id: u32) -> Change {
    Change {
        action: Service::pack().done(id),
        says: format!("Mark item {id} of your to-do list as done"),
        did: format!("Marked item {id} as done"),
    }
}

fn removing(id: u32) -> Change {
    Change {
        action: Service::pack().remove(id),
        says: format!("Remove item {id} from your to-do list"),
        did: format!("Removed item {id} from your to-do list"),
    }
}

/// Sends one change as a transaction of its own, and tells the views.
///
/// `submit` returns when the transaction is IN A BLOCK, or fails with the
/// reason (the service's own sentence, if the service refused). The sender
/// is the signed-in account and the service is this app's: the host fills
/// both in, and a plugin cannot say otherwise.
async fn send(change: Change) -> Result<String> {
    signed_in()?;
    let mut transaction = host::transaction();
    transaction.add(
        change.action.method.to_string(),
        change.action.rawData.to_vec(),
    );
    transaction.submit().await?;

    // Every view of this app that is open hears that the list changed and
    // reads it again. (A change made on ANOTHER device is seen at the next
    // read: following the service's events live is the next step up from
    // this example, `host::subscribe`.)
    events::api::Proxy(Notify::views()).changed();
    Ok(change.did)
}

// ---------------------------------------------------------------------------
// READING THE LIST
// ---------------------------------------------------------------------------

/// The signed-in person's items, from the app's query service.
///
/// `host::query` sends the text to THIS app's own query service, with the
/// person's session attached by the host. That session is what the query
/// service's privacy check compares against. A plugin can query no other
/// app.
async fn read(page: &Page) -> Result<Connection<Item>> {
    // The shape of the query service's answer, for serde.
    #[derive(Deserialize)]
    struct Node {
        id: u32,
        text: String,
        done: bool,
    }
    #[derive(Deserialize)]
    struct RowEdge {
        node: Node,
        cursor: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Info {
        has_next_page: bool,
        has_previous_page: bool,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Items {
        edges: Vec<RowEdge>,
        page_info: Info,
    }
    #[derive(Deserialize)]
    struct Data {
        items: Items,
    }
    #[derive(Deserialize)]
    struct Answer {
        data: Option<Data>,
        errors: Option<serde_json::Value>,
    }

    // Nobody signed in: an empty list, not an error. A page can then show
    // "sign in" instead of a failure.
    let user = host::user();
    if user.is_empty() {
        return Ok(Connection::default());
    }

    let (size, from_the_front) = page.size()?;
    // A cursor is only ever what an earlier answer handed out. Anything
    // else is refused, so nothing a caller sends can end the query's text
    // and start another.
    let cursor = |c: &Option<String>| -> Result<String> {
        match c {
            None => Ok(String::new()),
            Some(c)
                if c.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b)) =>
            {
                Ok(c.clone())
            }
            Some(_) => Err(Error::new("not a cursor of this list")),
        }
    };
    let mut arguments = format!("owner: \"{user}\"");
    if from_the_front {
        arguments.push_str(&format!(", first: {size}"));
        let after = cursor(&page.after)?;
        if !after.is_empty() {
            arguments.push_str(&format!(", after: \"{after}\""));
        }
    } else {
        arguments.push_str(&format!(", last: {size}"));
        let before = cursor(&page.before)?;
        if !before.is_empty() {
            arguments.push_str(&format!(", before: \"{before}\""));
        }
    }

    let text = host::query(format!(
        "query {{ items({arguments}) {{ edges {{ node {{ id text done }} cursor }} pageInfo {{ hasNextPage hasPreviousPage }} }} }}"
    ))
    .await?;
    let answer: Answer = serde_json::from_str(&text)
        .map_err(|_| Error::new("the to-do service's answer could not be read"))?;
    let Some(data) = answer.data else {
        return Err(Error::new(format!(
            "the to-do service refused: {}",
            answer.errors.unwrap_or_default()
        )));
    };

    let edges: Vec<Edge<Item>> = data
        .items
        .edges
        .into_iter()
        .map(|edge| Edge {
            cursor: edge.cursor,
            node: Item {
                id: edge.node.id,
                text: edge.node.text,
                done: edge.node.done,
            },
        })
        .collect();
    Ok(Connection {
        page_info: PageInfo {
            has_next_page: data.items.page_info.has_next_page,
            has_previous_page: data.items.page_info.has_previous_page,
            start_cursor: edges
                .first()
                .map(|edge| edge.cursor.clone())
                .unwrap_or_default(),
            end_cursor: edges
                .last()
                .map(|edge| edge.cursor.clone())
                .unwrap_or_default(),
        },
        edges,
        block: 0,
    })
}

/// A line of the list as a terminal prints it: `  3  [x] Call mum`.
pub fn line(item: &Item) -> String {
    format!(
        "{:>3}  [{}] {}",
        item.id,
        if item.done { 'x' } else { ' ' },
        item.text
    )
}

// ---------------------------------------------------------------------------
// THE INTERFACE, ANSWERED
// ---------------------------------------------------------------------------

impl ApiHandler for Todo {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // Nothing to prepare: this plugin keeps nothing between requests.
        Ok(())
    }

    async fn items(&self, page: Page) -> Result<Connection<Item>> {
        own_view_only()?;
        read(&page).await
    }

    async fn add(&self, text: String) -> Result<String> {
        own_view_only()?;
        send(adding(&text)?).await
    }

    async fn done(&self, id: u32) -> Result<String> {
        own_view_only()?;
        send(finishing(id)).await
    }

    async fn remove(&self, id: u32) -> Result<String> {
        own_view_only()?;
        send(removing(id)).await
    }

    async fn add_to(&self, text: String) -> Result<String> {
        // The one method for OTHER apps, so the check is the other way
        // round: the caller must be a plugin, not a view and not the host.
        let sender = host::sender();
        if envelope::is_view(&sender) || sender == envelope::HOST {
            return Err(Error::new(
                "this adds to a transaction another app opened: it is called by that app's plugin",
            ));
        }
        signed_in()?;
        let change = adding(&text)?;
        // The action goes into the OTHER app's transaction: the one it has
        // open while it asks. The client finds it by who asked, so no
        // handle is passed and this plugin sees nothing else that is in it.
        // This plugin does not say that the person allowed the action, so
        // the host asks them before signing (a browser refuses until an
        // approval screen exists: see README.md, "Asking another app").
        //
        // Only `add` is offered to other apps. `done` and `remove` need an
        // item's number, and the numbers are part of the private list.
        let Some(theirs) = host::callers_transaction().await? else {
            return Err(Error::new(
                "the app that asked has no transaction open: it opens one, then asks",
            ));
        };
        theirs
            .add(
                change.action.method.to_string(),
                change.action.rawData.to_vec(),
            )
            .await?;
        Ok(change.says)
    }

    async fn cmd_list(&self) -> Result<Progress> {
        own_view_only()?;
        signed_in()?;
        let page = read(&Page::first(100)).await?;
        let mut lines: Vec<String> = page.nodes().map(line).collect();
        if lines.is_empty() {
            lines.push("Nothing to do. Add something: psicl <app> add \"Buy milk\"".to_string());
        }
        if page.page_info.has_next_page {
            lines.push("... and more".to_string());
        }
        Ok(Progress::done(lines))
    }

    async fn cmd_add(&self, text: String) -> Result<Progress> {
        own_view_only()?;
        Ok(Progress::done(vec![send(adding(&text)?).await?]))
    }

    async fn cmd_done(&self, id: u32) -> Result<Progress> {
        own_view_only()?;
        Ok(Progress::done(vec![send(finishing(id)).await?]))
    }

    async fn cmd_remove(&self, id: u32) -> Result<Progress> {
        own_view_only()?;
        Ok(Progress::done(vec![send(removing(id)).await?]))
    }

    async fn cmd_help(&self) -> Result<Progress> {
        let app = host::service();
        Ok(Progress::done(vec![
            format!("psicl {app}                    your list, full screen"),
            format!("psicl {app} list               your list, printed"),
            format!("psicl {app} add \"Buy milk\"     adds an item"),
            format!("psicl {app} done <number>      marks an item as done"),
            format!("psicl {app} remove <number>    removes an item"),
        ]))
    }
}

// Makes this crate a client plugin: the three functions a host calls
// (`alloc`, `deliver`, `schema`) and the schema of what it answers.
psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Todo, &m.method, &m.body).await
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_change_is_described_in_plain_words() {
        let add = adding("  Buy milk ").unwrap();
        assert_eq!(
            (add.says.as_str(), add.did.as_str()),
            (
                "Add \"Buy milk\" to your to-do list",
                "Added \"Buy milk\" to your to-do list"
            )
        );
        assert_eq!(
            (finishing(3).says.as_str(), finishing(3).did.as_str()),
            (
                "Mark item 3 of your to-do list as done",
                "Marked item 3 as done"
            )
        );
        assert_eq!(
            (removing(3).says.as_str(), removing(3).did.as_str()),
            (
                "Remove item 3 from your to-do list",
                "Removed item 3 from your to-do list"
            )
        );
    }

    #[test]
    fn each_change_is_the_action_it_describes() {
        assert_eq!(adding("Buy milk").unwrap().action.method.to_string(), "add");
        assert_eq!(finishing(3).action.method.to_string(), "done");
        assert_eq!(removing(3).action.method.to_string(), "remove");
    }

    #[test]
    fn an_empty_or_overlong_text_is_refused_before_anything_is_sent() {
        assert!(adding("   ").is_err());
        assert!(adding(&"x".repeat(MAX_TEXT + 1)).is_err());
        assert!(adding(&"x".repeat(MAX_TEXT)).is_ok());
    }

    #[test]
    fn a_line_of_the_list() {
        assert_eq!(
            line(&Item {
                id: 3,
                text: "Call mum".into(),
                done: true
            }),
            "  3  [x] Call mum"
        );
        assert_eq!(
            line(&Item {
                id: 12,
                text: "Buy milk".into(),
                done: false
            }),
            " 12  [ ] Buy milk"
        );
    }
}
