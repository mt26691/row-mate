//! Certificates made for this run of the tests, so that no key stands in the repository and none can expire there.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::{ClientHello, ResolvesServerCert, ServerConfig};
use rustls::sign::CertifiedKey;
use rustls::{SupportedProtocolVersion, version};

use super::super::tls::cryptography;

pub type Version = &'static SupportedProtocolVersion;

/// What issued the good ones, and all others that do not say something else.
pub const AUTHORITY: &str = "Test Authority";

/// A folder with certificates and their keys. It is gone when no test needs it any more.
pub struct Certificates {
    folder: PathBuf,
}

/// The same ones for all tests that run at the same time, because making them takes a moment.
pub fn made() -> Arc<Certificates> {
    static SHARED: Mutex<Weak<Certificates>> = Mutex::new(Weak::new());
    let mut shared = SHARED.lock().unwrap();
    shared.upgrade().unwrap_or_else(|| {
        let made = Arc::new(Certificates::make());
        *shared = Arc::downgrade(&made);
        made
    })
}

impl Certificates {
    fn make() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "tandem-certificates-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let made = Self {
            folder: std::env::temp_dir().join(name),
        };
        fs::create_dir_all(&made.folder).unwrap();
        // Without it, openssl takes the one of the system, and that adds to every certificate that it is an authority.
        fs::write(
            made.file("config"),
            "[req]\ndistinguished_name = dn\n[dn]\n",
        )
        .unwrap();
        fs::write(made.file("empty.crt"), "no certificate").unwrap();

        const LOCALHOST: &str = "subjectAltName=DNS:localhost";
        const FOR_AUTHORITIES: &str = "basicConstraints=critical,CA:TRUE";
        let now = ["-days", "2"].as_slice();
        let past = [
            "-not_before",
            "20200101000000Z",
            "-not_after",
            "20210203000000Z",
        ]
        .as_slice();
        let future = [
            "-not_before",
            "20980101000000Z",
            "-not_after",
            "20990101000000Z",
        ]
        .as_slice();
        let elsewhere = "subjectAltName=DNS:db.example.com,IP:192.0.2.7";

        made.by_itself("authority", AUTHORITY, now, &[FOR_AUTHORITIES]);
        // What `openssl req -x509` makes, and so what small servers have.
        made.by_itself("alone", "Nobody", now, &[FOR_AUTHORITIES, LOCALHOST]);
        made.by_itself("alone-expired", "Nobody", past, &[LOCALHOST]);
        made.by_itself("alone-old", "Nobody", &[now, &["-x509v1"]].concat(), &[]);

        made.by_the_authority("good", "x", now, &[LOCALHOST]);
        made.by_the_authority("elsewhere", "localhost", now, &[elsewhere]);
        made.by_the_authority("expired", "x", past, &[LOCALHOST]);
        made.by_the_authority("early", "x", future, &[LOCALHOST]);
        made.by_the_authority("nameless", "localhost", now, &[]);
        made.by_the_authority("for-authorities", "x", now, &[LOCALHOST, FOR_AUTHORITIES]);
        made.by_the_authority("old", "localhost", &[now, &["-x509v1"]].concat(), &[]);
        made
    }

    fn by_itself(&self, name: &str, common: &str, more: &[&str], extensions: &[&str]) {
        self.run(name, common, &[more, &["-x509"]].concat(), extensions);
    }

    fn by_the_authority(&self, name: &str, common: &str, more: &[&str], extensions: &[&str]) {
        let (authority, key) = (self.file("authority.crt"), self.file("authority.key"));
        let issued = [
            "-CA",
            authority.to_str().unwrap(),
            "-CAkey",
            key.to_str().unwrap(),
        ];
        self.run(name, common, &[more, &issued].concat(), extensions);
    }

    fn run(&self, name: &str, common: &str, more: &[&str], extensions: &[&str]) {
        let folder = std::env::var_os("TANDEM_DEV").map_or("/opt/tandem-dev".into(), PathBuf::from);
        let done = Command::new(folder.join("pg/envs/pg18/bin/openssl"))
            .args(["req", "-new", "-nodes", "-newkey", "ec"])
            .args(["-pkeyopt", "ec_paramgen_curve:P-256", "-subj"])
            .arg(format!("/O=Tandem Tests/CN={common}"))
            .arg("-config")
            .arg(self.file("config"))
            .arg("-keyout")
            .arg(self.file(&format!("{name}.key")))
            .arg("-out")
            .arg(self.file(&format!("{name}.crt")))
            .args(more)
            .args(
                extensions
                    .iter()
                    .flat_map(|extension| ["-addext", extension]),
            )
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
        self.server_with(name, name, version)
    }

    /// Shows the certificate of one and has the key of another, like somebody who copied it.
    pub fn thief(&self, name: &str) -> Arc<ServerConfig> {
        self.server_with(name, "alone", &version::TLS13)
    }

    fn server_with(&self, certificate: &str, key: &str, version: Version) -> Arc<ServerConfig> {
        let certificate = CertificateDer::from_pem_file(self.file(&format!("{certificate}.crt")));
        let key = PrivateKeyDer::from_pem_file(self.file(&format!("{key}.key")));
        let provider = cryptography();
        let signer = provider.key_provider.load_private_key(key.unwrap());
        // Rustls checks here whether key and certificate belong together, but not with a resolver of our own.
        let shown = CertifiedKey::new(vec![certificate.unwrap()], signer.unwrap());
        let config = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[version])
            .unwrap()
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(Shown(Arc::new(shown))));
        Arc::new(config)
    }
}

impl Drop for Certificates {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[derive(Debug)]
struct Shown(Arc<CertifiedKey>);

impl ResolvesServerCert for Shown {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
}
