//! Account and connection state lives in the plugin's local table. A query
//! never calls GitHub, debits a Vault request or exposes a credential.
use super::{owner, read};
use psibase_client_plugin::{self as pcp, live::Live, Error, Signal};
use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

thread_local! {static CHANGED: Signal = Signal::new();}
pub(super) fn changed() {
    CHANGED.with(Signal::notify_all);
}

#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject)]
pub struct Permission {
    pub app: String,
    pub repo: String,
    pub write: bool,
}
#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject)]
pub struct Source {
    pub repo: String,
    pub write: bool,
    pub grants: Vec<Permission>,
}
pub struct Query {
    user: String,
    connections: Vec<Source>,
    generation: String,
}
#[psio::graphql_object(name = "Query")]
impl Query {
    /// Signed-in Home account that owns these local connections.
    fn user(&self) -> String {
        self.user.clone()
    }
    /// Local repository scopes and app grants. The asterisk denotes all accessible repositories.
    fn connections(&self) -> Vec<Source> {
        self.connections.clone()
    }
    /// Changes on credential replacement, even when the selected scopes are identical.
    fn generation(&self) -> String {
        self.generation.clone()
    }
}
pub(super) async fn serve(query: Vec<u8>) -> pcp::Result<Live> {
    let user = owner()?;
    let signal = CHANGED.with(Signal::clone);
    pcp::live::serve(&signal, || async {
        let catalog = read().await?;
        if pcp::host::user() != user {
            return Err(Error::new("Home account changed."));
        }
        let connections = catalog
            .connections
            .iter()
            .map(|c| Source {
                repo: c.repo.clone(),
                write: c.write,
                grants: c
                    .grants
                    .iter()
                    .map(|g| {
                        let (app, repo) = g.parts(c);
                        Permission {
                            app: app.to_owned(),
                            repo: repo.to_owned(),
                            write: g.write,
                        }
                    })
                    .collect(),
            })
            .collect();
        let generation = generation(&catalog);
        let root = Query {
            user: user.clone(),
            connections,
            generation,
        };
        let answer =
            psio::graphql::service::answer(&root, &query, &psio::graphql::Limits::default());
        Ok(Live {
            block: 0,
            pending: false,
            followed: true,
            answer,
        })
    })
    .await
}

pub(super) fn generation(catalog: &super::Catalog) -> String {
    let versions = catalog
        .connections
        .iter()
        .map(|c| c.version.as_str())
        .collect::<Vec<_>>()
        .join("/");
    ipfs_core::sha256(versions.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
