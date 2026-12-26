//! Local git and GitHub access have independent lifetimes. A query watches
//! one provider, so Git still works offline with no GitHub connection.
use psibase_client_plugin::{self as pcp, live::Live, Error, Result};
use std::cell::Cell;
mod git {
    psibase_client_plugin::interface! {
        pub trait Api = "git" {
            fn shared_repositories() -> Vec<String>;
        }
    }
}
mod github {
    psibase_client_plugin::interface! {
        pub trait Api = "github" {
            fn access_revision() -> String;
        }
    }
}
#[derive(Default)]
pub struct Query {
    user: String,
    names: Vec<String>,
    revision: String,
    watch: Cell<bool>,
}
#[psio::graphql_object(name = "Query")]
impl Query {
    /// Active Home user. This answer is valid only in that session.
    fn user(&self) -> String {
        self.user.clone()
    }
    /// Local Git repositories explicitly shared with PsiDE. Empty in GitHub mode.
    fn repositories(&self) -> Vec<String> {
        self.names.clone()
    }
    /// Watch GitHub access for this caller instead of the local Git repository list.
    /// The opaque revision does not confer any permission.
    fn github(&self, watch: bool) -> String {
        self.watch.set(watch);
        self.revision.clone()
    }
}
fn answer(root: &Query, query: &[u8]) -> Vec<u8> {
    psio::graphql::service::answer(root, query, &Default::default())
}
pub(super) async fn serve(query: Vec<u8>) -> Result<Live> {
    super::own_view()?;
    let mut root = Query {
        user: pcp::host::user(),
        ..Default::default()
    };
    if root.user.is_empty() {
        return Err(Error::new("Sign in to see shared repositories."));
    }
    let _ = answer(&root, &query);
    let mut previous = None;
    let mut emit = |root: &Query| -> Result<()> {
        if pcp::host::user() != root.user {
            return Err(Error::new("Home account changed."));
        }
        let data = answer(root, &query);
        if previous.as_ref() != Some(&data) {
            previous = Some(data.clone());
            pcp::rt::next(psio::to_pssz(&Live {
                block: 0,
                pending: false,
                followed: true,
                answer: data,
            }))?;
        }
        Ok(())
    };
    if root.watch.get() {
        let mut stream = github::api::Proxy(pcp::Streaming::new("github")).access_revision();
        while let Some(item) = stream.next().await {
            root.revision = item?;
            emit(&root)?;
        }
        Err(Error::new("GitHub access monitoring stopped."))
    } else {
        let mut stream = git::api::Proxy(pcp::Streaming::new("git")).shared_repositories();
        while let Some(item) = stream.next().await {
            root.names = item?;
            emit(&root)?;
        }
        Err(Error::new("Git stopped sharing its repository list."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use psio::graphql as gql;
    #[test]
    fn prepared_query_selects_only_the_requested_provider() {
        let (bytes, _) = gql::service::published_schema::<Query>().unwrap();
        let schema = gql::GqlSchema::from_bytes(&bytes).unwrap();
        let q = gql::Query::prepare(
            &schema,
            include_str!("../queries/repositories.graphql"),
            None,
            &gql::Variables::new(),
            None,
        )
        .unwrap();
        for watch in [true, false] {
            let variables = gql::variables_from_json(&format!(r#"{{"github":{watch}}}"#)).unwrap();
            let request = q.request(&schema, &variables, None).unwrap();
            let root = Query::default();
            let response = answer(&root, &request);
            assert_eq!(root.watch.get(), watch);
            let data: serde_json::Value =
                serde_json::from_str(&q.response_json(&schema, None, &response).unwrap()).unwrap();
            assert_eq!(data["data"]["github"], "");
            assert_eq!(data["data"]["repositories"], serde_json::json!([]));
        }
    }
}
