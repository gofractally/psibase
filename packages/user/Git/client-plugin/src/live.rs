//! The Git view's prepared PQL. Only its own authenticated view may subscribe.
//! Object bytes and unfinished transfers are never part of the selection.
use crate::store::{self, Permissions, Request};
use psibase_client_plugin::{self as pcp, live::Live, Error, Signal, Table};
use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};
use std::{cell::RefCell, collections::BTreeMap};

thread_local! {
    static CHANGED: Signal = Signal::new();
}

pub(crate) fn changed() {
    CHANGED.with(Signal::notify_all);
}

#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject)]
pub struct Branch {
    pub branch: String,
    pub oid: String,
}

#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject)]
pub struct Grant {
    pub app: String,
    pub access: String,
}

#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject)]
pub struct Selected {
    pub name: String,
    pub bytes: u64,
    pub refs: Vec<Branch>,
    pub grants: Vec<Grant>,
}

#[derive(Default)]
pub struct Query {
    names: Vec<String>,
    policy: Permissions,
    requested: RefCell<Option<String>>,
    selected: Option<Selected>,
}

#[psio::graphql_object(name = "Query")]
impl Query {
    /// Every repository on this device for the active account and network.
    fn repositories(&self) -> Vec<String> {
        self.names.clone()
    }
    /// Apps allowed to create repositories in their own namespace.
    fn creators(&self) -> Vec<String> {
        self.policy.creators.clone()
    }
    /// Outstanding permission requests. A request conveys no authority.
    fn requests(&self) -> Vec<Request> {
        self.policy.requests.clone()
    }
    /// One selected repository, or null when no selection is requested.
    fn repository(&self, name: String) -> Result<Option<Selected>, String> {
        if name.is_empty() {
            return Ok(None);
        }
        let mut key = self.requested.borrow_mut();
        if key.as_ref().is_some_and(|other| *other != name) {
            return Err("Select one Git repository per live query.".into());
        }
        *key = Some(name);
        Ok(self.selected.clone())
    }
}

fn pairs(value: &str) -> pcp::Result<BTreeMap<String, String>> {
    serde_json::from_str(value).map_err(|_| Error::new("Invalid repository metadata."))
}

async fn evaluate(query: &[u8], key: Option<&str>) -> pcp::Result<Live> {
    crate::owner()?;
    let names = store::list(crate::SERVICE).await?;
    let policy = Table::<Permissions>::new()
        .get(&0)
        .await?
        .unwrap_or_default();
    let mut root = Query {
        names,
        policy,
        ..Default::default()
    };
    if let Some(key) = key.filter(|k| root.names.iter().any(|n| n == k)) {
        let row = store::authorize(crate::SERVICE, key, false).await?;
        root.selected = Some(Selected {
            name: key.to_owned(),
            bytes: row.size,
            refs: pairs(&row.refs)?
                .into_iter()
                .map(|(branch, oid)| Branch { branch, oid })
                .collect(),
            grants: pairs(&row.grants)?
                .into_iter()
                .map(|(app, access)| Grant { app, access })
                .collect(),
        });
    }
    Ok(Live {
        followed: true,
        answer: psio::graphql::service::answer(&root, query, &Default::default()),
        ..Default::default()
    })
}

/// A separate, narrower stream for an authenticated plugin. A grant can
/// change while the stream is open, so never retain the initial names.
pub(crate) async fn shared(app: &str) -> pcp::Result<Vec<String>> {
    let changed = CHANGED.with(Signal::clone);
    pcp::live::serve(&changed, || store::list(app)).await
}

pub(crate) async fn serve(query: Vec<u8>) -> pcp::Result<Live> {
    // GraphQL resolvers are synchronous. Ask the prepared query once which row
    // to fetch, then load only that row asynchronously on each notification.
    let plan = Query::default();
    let _ = psio::graphql::service::answer(&plan, &query, &Default::default());
    let key = plan.requested.into_inner();
    let changed = CHANGED.with(Signal::clone);
    pcp::live::serve(&changed, || evaluate(&query, key.as_deref())).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use psio::graphql as gql;

    #[test]
    fn prepared_view_selects_one_repository() {
        let (bytes, _) = gql::service::published_schema::<Query>().unwrap();
        if let Some(dir) = std::env::var_os("GIT_QUERY_FIXTURES") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::write(dir.join("live.bin"), &bytes).unwrap();
            std::fs::write(
                dir.join("live.graphql"),
                gql::to_sdl(&gql::schema_of::<Query>().unwrap()),
            )
            .unwrap();
        }
        let schema = gql::GqlSchema::from_bytes(&bytes).unwrap();
        let query = gql::Query::prepare(
            &schema,
            include_str!("../queries/repositories.graphql"),
            None,
            &gql::Variables::new(),
            None,
        )
        .unwrap();
        let request = query
            .request(
                &schema,
                &gql::variables_from_json(r#"{"name":"pside/example"}"#).unwrap(),
                None,
            )
            .unwrap();
        let root = Query::default();
        let read = |root: &Query| {
            let answer = gql::service::answer(root, &request, &Default::default());
            serde_json::from_str::<serde_json::Value>(
                &query.response_json(&schema, None, &answer).unwrap(),
            )
            .unwrap()
        };
        assert!(read(&root)["data"]["repository"].is_null());
        assert_eq!(root.requested.borrow().as_deref(), Some("pside/example"));
        let mut populated = Query::default();
        populated.names.push("pside/example".into());
        populated.policy.creators.push("pside".into());
        populated.selected = Some(Selected {
            name: "pside/example".into(),
            bytes: 73,
            refs: vec![Branch {
                branch: "main".into(),
                oid: "a".repeat(40),
            }],
            grants: vec![Grant {
                app: "pside".into(),
                access: "write".into(),
            }],
        });
        let response = read(&populated);
        assert_eq!(response["data"]["repository"]["refs"][0]["branch"], "main");
        assert_eq!(
            response["data"]["repository"]["grants"][0]["access"],
            "write"
        );
        assert_eq!(response["data"]["creators"][0], "pside");
    }
}
