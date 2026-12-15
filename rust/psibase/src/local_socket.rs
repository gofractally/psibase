use reqwest::Url;

pub fn apply_proxy(
    builder: reqwest::ClientBuilder,
    proxy: &Option<Url>,
) -> Result<reqwest::ClientBuilder, anyhow::Error> {
    if let Some(url) = proxy {
        if url.scheme() == "unix" {
            Ok(builder.unix_socket(url.path()))
        } else {
            Ok(builder.proxy(reqwest::Proxy::http(url.as_str())?))
        }
    } else {
        Ok(builder)
    }
}

/// The PEM of the certificate authority `--ca` (or `PSIBASE_CA`) names: of
/// `ca.pem` in it when it is a directory, of the file itself otherwise.
/// ONE RULE FOR EVERY COMMAND-LINE TOOL (`psibase`, `clpsi`): each calls
/// this, and the words of a refusal are the same in both.
pub fn authority_pem(ca: &std::path::Path) -> Result<Vec<u8>, anyhow::Error> {
    use anyhow::{anyhow, Context};
    let file = if ca.is_dir() {
        ca.join("ca.pem")
    } else {
        ca.to_path_buf()
    };
    let pem = std::fs::read(&file).with_context(|| {
        format!(
            "--ca: cannot read {} (name the directory that holds the authority's ca.pem, or a PEM file)",
            file.display()
        )
    })?;
    let certificates = reqwest::Certificate::from_pem_bundle(&pem)
        .map_err(|e| anyhow!("--ca: {} is not PEM certificates: {e}", file.display()))?;
    if certificates.is_empty() {
        return Err(anyhow!("--ca: {} holds no certificate", file.display()));
    }
    Ok(pem)
}

/// The certificates of the authority `--ca` names ([`authority_pem`]), for
/// a `reqwest` client.
pub fn authority_certificates(
    ca: &std::path::Path,
) -> Result<Vec<reqwest::Certificate>, anyhow::Error> {
    Ok(reqwest::Certificate::from_pem_bundle(&authority_pem(ca)?)?)
}

#[cfg(test)]
mod authority_tests {
    use super::*;

    /// A certificate of nobody's (self-signed, made for these tests).
    const AUTHORITY: &str = "-----BEGIN CERTIFICATE-----\n\
MIIBdTCCARqgAwIBAgIUT6aw3g/lobXYASdIHNisSJGwnEkwCgYIKoZIzj0EAwIw\n\
HzEdMBsGA1UEAwwUY2xwc2kgdGVzdCBhdXRob3JpdHkwIBcNMjYxMjE1MDIyNjE0\n\
WhgPMjEyNjExMjEwMjI2MTRaMB8xHTAbBgNVBAMMFGNscHNpIHRlc3QgYXV0aG9y\n\
aXR5MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEivfUy/tpaP9tTj8Y5B8ruNla\n\
tIT5yLZ15zzbt7aK0vzP3Dj6RZGTJ/93B1sGo/Xr9cPn2Al4hIgJsVQTqbZjL6My\n\
MDAwHQYDVR0OBBYEFDPFWf+Wwuy3MZXXTxCwm7RpeN9pMA8GA1UdEwEB/wQFMAMB\n\
Af8wCgYIKoZIzj0EAwIDSQAwRgIhAOjuxHAVm1LUusp7dYZvQ4oJv8cA2ahWq/u/\n\
AkoM0T41AiEA24DEL/U2OANaV5RFBE/YHX92H2nx63GnxJgiG1blK9k=\n\
-----END CERTIFICATE-----\n\
";

    /// A directory of this test's own, under the system's temporary one.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("psibase-ca-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_authority_is_named_by_its_directory_or_by_a_pem_file() {
        let dir = scratch("dir");
        std::fs::write(dir.join("ca.pem"), AUTHORITY).unwrap();
        // (Beside it, as a development authority's directory has: never read.)
        std::fs::write(dir.join("ca.key"), "not a certificate").unwrap();
        assert_eq!(authority_pem(&dir).unwrap(), AUTHORITY.as_bytes());
        assert_eq!(
            authority_pem(&dir.join("ca.pem")).unwrap(),
            AUTHORITY.as_bytes()
        );
        assert_eq!(authority_certificates(&dir).unwrap().len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_directory_with_no_ca_pem_and_a_file_with_no_certificate_are_refused_by_name() {
        let dir = scratch("empty");
        let refused = authority_pem(&dir).unwrap_err().to_string();
        assert!(
            refused.starts_with("--ca: cannot read ")
                && refused.contains(dir.join("ca.pem").to_str().unwrap())
                && refused.contains("the directory that holds the authority's ca.pem"),
            "{refused}"
        );
        std::fs::write(dir.join("ca.pem"), "nothing of a certificate\n").unwrap();
        let refused = authority_pem(&dir).unwrap_err().to_string();
        assert!(refused.contains("holds no certificate"), "{refused}");
        assert!(authority_certificates(&dir).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
