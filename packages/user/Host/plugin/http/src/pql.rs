//! A plugin's prepared query (pql) through this relay: ONE request, to ONE
//! place, under ONE content type.
//!
//! WHAT IS ASKED: the query's bytes as the plugin gave them, POSTed to `/pql`
//! under the address of the plugin's own service and said on the wire to be
//! `application/x-pql` (gofractally/psibase#3275: a request to `/pql` says
//! its own type), with the visitor's token for the app where there is one,
//! as every POST of this relay carries it. Neither the endpoint nor the
//! content type is the plugin's to choose: `post-pql` takes the bytes and
//! nothing else. (`post` with a body of bytes says
//! `application/octet-stream` and goes where the plugin says: a prepared
//! query sent that way is not said to be one.)
//!
//! WHAT IS TAKEN FOR AN ANSWER is not decided here. The one look at the
//! status is get.rs `answered`, as for every answer of this relay, and the
//! body is handed back only where it came as bytes (lib.rs, `pql_answer`).

/// The endpoint, under the address of the plugin's own service.
pub const ENDPOINT: &str = "pql";

/// What the request says its body is.
pub const CONTENT_TYPE: &str = "application/x-pql";

/// Where the request goes, and its headers: [`ENDPOINT`] under `app_url`
/// (the address of the plugin's own service), the one content type, and the
/// visitor's `token` for the app if there is one.
pub fn request(app_url: &str, token: Option<&str>) -> (String, Vec<(&'static str, String)>) {
    let mut headers = vec![("Content-Type", CONTENT_TYPE.to_string())];
    if let Some(token) = token {
        headers.push(("Authorization", format!("Bearer {token}")));
    }
    (format!("{app_url}/{ENDPOINT}"), headers)
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "https://app.example";

    /// THE FAULT: the query sent as plain bytes (`application/octet-stream`,
    /// which is what `post` says of a body of bytes), or as any other type:
    /// the service is not told that what it got is a prepared query, and one
    /// that takes `/pql` only under its own type refuses the request.
    #[test]
    fn the_request_says_that_its_body_is_a_prepared_query() {
        assert_eq!(
            request(APP, None).1,
            vec![("Content-Type", "application/x-pql".to_string())]
        );
        // The visitor's token rides with it, and changes nothing else.
        assert_eq!(
            request(APP, Some("the-token")).1,
            vec![
                ("Content-Type", "application/x-pql".to_string()),
                ("Authorization", "Bearer the-token".to_string()),
            ]
        );
    }

    /// THE FAULT: the query posted somewhere else under the app's address
    /// (`/graphql`, where its bytes are no query; an endpoint that writes),
    /// or to an address that is not the app's.
    #[test]
    fn the_request_goes_to_the_pql_endpoint_of_the_app_and_nowhere_else() {
        for token in [None, Some("the-token")] {
            assert_eq!(
                request(APP, token).0,
                "https://app.example/pql",
                "token {token:?}"
            );
        }
        assert_eq!(
            request("https://other.example:8080", None).0,
            "https://other.example:8080/pql"
        );
    }
}
