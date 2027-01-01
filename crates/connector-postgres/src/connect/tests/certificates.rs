//! Certificates made for this run of the tests, so that no key stands in the repository and none can expire there.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, LazyLock};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::ServerConfig;
use rustls::{SupportedProtocolVersion, version};

/// What issued the good ones, and all others that do not say something else.
pub const AUTHORITY: &str = "Test Authority";

const NOW: &[&str] = &["-days", "2"];

pub struct Certificates {
    folder: PathBuf,
}

pub static MADE: LazyLock<Certificates> = LazyLock::new(Certificates::make);

impl Certificates {
    fn make() -> Self {
        let name = format!("tandem-certificates-{}", std::process::id());
        let made = Self {
            folder: std::env::temp_dir().join(name),
        };
        fs::create_dir_all(&made.folder).unwrap();
        let alone: &[&str] = &["-x509"];
        let authority = made.file("authority.crt");
        let key = made.file("authority.key");
        let issued = [
            "-CA",
            authority.to_str().unwrap(),
            "-CAkey",
            key.to_str().unwrap(),
        ];
        let localhost = ["-addext", "subjectAltName=DNS:localhost"];

        made.request("authority", AUTHORITY, &[alone, NOW].concat());
        made.request("good", "x", &[&issued, NOW, &localhost].concat());
        let elsewhere = ["-addext", "subjectAltName=DNS:db.example.com,IP:192.0.2.7"];
        made.request(
            "elsewhere",
            "localhost",
            &[&issued, NOW, &elsewhere].concat(),
        );
        let past = [
            "-not_before",
            "20200101000000Z",
            "-not_after",
            "20210203000000Z",
        ];
        made.request("expired", "x", &[&issued, &past[..], &localhost].concat());
        let future = [
            "-not_before",
            "20980101000000Z",
            "-not_after",
            "20990101000000Z",
        ];
        made.request("early", "x", &[&issued, &future[..], &localhost].concat());
        made.request("nameless", "localhost", &[&issued, NOW].concat());
        made.request("alone", "Nobody", &[alone, NOW, &localhost].concat());
        made.request(
            "alone-expired",
            "Nobody",
            &[alone, &past[..], &localhost].concat(),
        );
        made.request("old", "Old", &[&["-x509v1"], NOW].concat());
        fs::write(made.file("empty.crt"), "no certificate").unwrap();
        made
    }

    fn request(&self, name: &str, common: &str, more: &[&str]) {
        let folder = std::env::var_os("TANDEM_DEV").map_or("/opt/tandem-dev".into(), PathBuf::from);
        let done = Command::new(folder.join("pg/envs/pg18/bin/openssl"))
            .args(["req", "-new", "-nodes", "-newkey", "ec"])
            .args(["-pkeyopt", "ec_paramgen_curve:P-256", "-subj"])
            .arg(format!("/O=Tandem Tests/CN={common}"))
            .arg("-keyout")
            .arg(self.file(&format!("{name}.key")))
            .arg("-out")
            .arg(self.file(&format!("{name}.crt")))
            .args(more)
            .output()
            .expect("openssl is missing. Run scripts/dev-env.sh pg");
        assert!(
            done.status.success(),
            "{}",
            String::from_utf8_lossy(&done.stderr)
        );
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    /// What a server with this certificate speaks.
    pub fn server(&self, name: &str, version: Version) -> Arc<ServerConfig> {
        let pem = fs::read(self.file(&format!("{name}.crt"))).unwrap();
        let chain = CertificateDer::pem_slice_iter(&pem)
            .map(Result::unwrap)
            .collect();
        let key = PrivateKeyDer::from_pem_file(self.file(&format!("{name}.key"))).unwrap();
        self.server_with(chain, key, version)
    }

    /// Shows the certificate of one and has the key of another, like somebody who copied it.
    pub fn thief(&self, name: &str) -> Arc<ServerConfig> {
        let chain = vec![CertificateDer::from_pem_file(self.file(&format!("{name}.crt"))).unwrap()];
        let key = PrivateKeyDer::from_pem_file(self.file("alone.key")).unwrap();
        self.server_with(chain, key, &version::TLS13)
    }

    fn server_with(
        &self,
        chain: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
        version: Version,
    ) -> Arc<ServerConfig> {
        let provider = super::super::tls::cryptography();
        let signer = provider.key_provider.load_private_key(key).unwrap();
        // Without the check whether key and certificate belong together, which would also refuse the old format.
        let shown = Shown(Arc::new(rustls::sign::CertifiedKey::new(chain, signer)));
        let config = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[version])
            .unwrap()
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(shown));
        Arc::new(config)
    }
}

pub type Version = &'static SupportedProtocolVersion;

#[derive(Debug)]
struct Shown(Arc<rustls::sign::CertifiedKey>);

impl rustls::server::ResolvesServerCert for Shown {
    fn resolve(
        &self,
        _: rustls::server::ClientHello<'_>,
    ) -> Option<Arc<rustls::sign::CertifiedKey>> {
        Some(self.0.clone())
    }
}

impl AsRef<Path> for Certificates {
    fn as_ref(&self) -> &Path {
        &self.folder
    }
}
