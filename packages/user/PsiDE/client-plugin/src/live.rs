//! The server has no role in local project sharing. Subscribe to Git with
//! the IDE's identity and forward only the caller's authorized catalog.
use psibase_client_plugin::{self as pcp, live::Live, Error, Result};
mod git {
    psibase_client_plugin::interface! {
        pub trait Api = "git" {
            fn shared_repositories() -> Vec<String>;
        }
    }
}
pub struct Query {
    user: String,
    names: Vec<String>,
}
#[psio::graphql_object(name = "Query")]
impl Query {
    /// Active Home user. This answer is valid only in that session.
    fn user(&self) -> String {
        self.user.clone()
    }
    /// Local Git repositories that the owner has explicitly shared with PsiDE.
    fn repositories(&self) -> Vec<String> {
        self.names.clone()
    }
}
pub(super) async fn serve(query: Vec<u8>) -> Result<Live> {
    super::own_view()?;
    let user = pcp::host::user();
    if user.is_empty() {
        return Err(Error::new("Sign in to see shared repositories."));
    }
    let mut stream = git::api::Proxy(pcp::Streaming::new("git")).shared_repositories();
    let mut previous = None;
    while let Some(item) = stream.next().await {
        let names = item?;
        if pcp::host::user() != user {
            return Err(Error::new("Home account changed."));
        }
        let root = Query {
            user: user.clone(),
            names,
        };
        let answer =
            psio::graphql::service::answer(&root, &query, &psio::graphql::Limits::default());
        if previous.as_ref() != Some(&answer) {
            previous = Some(answer.clone());
            pcp::rt::next(psio::to_pssz(&Live {
                block: 0,
                pending: false,
                followed: true,
                answer,
            }))?;
        }
    }
    Err(Error::new("Git stopped sharing its repository list."))
}
