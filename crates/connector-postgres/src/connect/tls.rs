//! What a certificate has to fulfil, and what the human reads when it does not.

use std::fmt;
use std::io;
use std::net::IpAddr;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{Resumption, verify_server_cert_signed_by_trust_anchor, verify_server_name};
use rustls::crypto::{
    CryptoProvider, verify_tls12_signature, verify_tls13_signature,
    verify_tls13_signature_with_raw_key,
};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName, SubjectPublicKeyInfoDer, UnixTime};
use rustls::server::ParsedCertificate;
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme,
};
use tandem_connector_api::{ConnectCause, ConnectError, PostgresConfig, TlsMode, TlsReport};
use tokio::net::TcpStream;
use tokio_postgres::tls::{MakeTlsConnect, TlsConnect};
use tokio_postgres_rustls::MakeRustlsConnect;
use x509_cert::certificate::Version;
use x509_cert::der::oid::db::rfc4519;
use x509_cert::der::{DateTime, Decode, Encode};
use x509_cert::ext::pkix::name::GeneralName;
use x509_cert::ext::pkix::{BasicConstraints, SubjectAltName};
use x509_cert::name::Name;
use x509_cert::time::Time;
use x509_cert::{Certificate, TbsCertificate};

use super::way::{broken, hung_up};
use super::{failure, one_line, other};
use crate::sources::{Contents, off_this_thread, read};

pub(super) type Encrypted = <MakeRustlsConnect as MakeTlsConnect<TcpStream>>::Stream;

/// What the TLS of one source has to fulfil. Read once per session, so that a cancel does not read the disk.
pub(super) struct Tls {
    name: ServerName<'static>,
    host: String,
    /// `None` accepts every certificate.
    trusted: Option<Trusted>,
    /// Whether the certificate must be for this host.
    for_this_host: bool,
}

struct Trusted {
    roots: RootCertStore,
    /// The same ones. A server can show one of them as its own, which is what self-signed means.
    certificates: Vec<CertificateDer<'static>>,
    /// From the file of the source, and not from the system.
    of_the_source: bool,
}

impl Tls {
    pub async fn of(to: &PostgresConfig) -> Result<Self, ConnectError> {
        let name = ServerName::try_from(to.host.clone())
            .map_err(|_| other("No certificate can be for a host with this name."))?;
        let trusted = match to.tls {
            TlsMode::Off | TlsMode::Encrypt => None,
            TlsMode::VerifyAuthority | TlsMode::VerifyFull => {
                let file = to.authority.clone();
                Some(off_this_thread(move || Trusted::find(file.as_deref())).await?)
            }
        };
        Ok(Self {
            name,
            host: to.host.clone(),
            trusted,
            for_this_host: to.tls == TlsMode::VerifyFull,
        })
    }

    /// Whether a certificate that passed tells that this is the server of the human. An authority of the system gives
    /// one to everybody who asks, so the name has to be right. The file of the source is for this server alone.
    pub fn proves_the_server(&self) -> bool {
        self.trusted
            .as_ref()
            .is_some_and(|trusted| self.for_this_host || trusted.of_the_source)
    }

    pub async fn shake_hands(
        self: &Arc<Self>,
        stream: TcpStream,
    ) -> Result<(Encrypted, TlsReport), ConnectError> {
        let provider = cryptography();
        let verifier = Arc::new(Verifier {
            tls: self.clone(),
            provider: provider.clone(),
            version: OnceLock::new(),
            refusal: OnceLock::new(),
        });
        let mut config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|error| other(error.to_string()))?
            .dangerous()
            .with_custom_certificate_verifier(verifier.clone())
            .with_no_client_auth();
        // A resumed session shows no certificate, and then nobody checks it.
        config.resumption = Resumption::disabled();

        let mut maker = MakeRustlsConnect::new(config);
        let Ok(tls) =
            MakeTlsConnect::<TcpStream>::make_tls_connect(&mut maker, &self.name.to_str());
        let stream = tls
            .connect(stream)
            .await
            .map_err(|error| verifier.failure(&error))?;
        // Only the verifier hears which version it is. Without it there was no handshake that we understand.
        let version = verifier
            .version
            .get()
            .ok_or_else(|| other("The server agreed on TLS without showing a certificate."))?;
        let report = TlsReport {
            version: (*version).to_owned(),
            verified: self.trusted.is_some(),
        };
        Ok((stream, report))
    }
}

/// Deprecated for its key exchange: whoever records a connection now could read it with a quantum computer one day.
/// The only other provider of rustls brings a second large library in C, which the app avoids, see `Cargo.toml`.
#[expect(deprecated, reason = "the other provider is a second large build in C")]
pub(super) fn cryptography() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

impl Trusted {
    fn find(file: Option<&Path>) -> Result<Self, ConnectError> {
        let certificates = match file {
            Some(file) => read_authorities(file)?,
            // The keychain on macOS, with what a company added to it, and the certificate bundle on Linux. A list that
            // comes with the app would lack the company's own, and databases have certificates of such authorities.
            None => rustls_native_certs::load_native_certs().certs,
        };
        let mut roots = RootCertStore::empty();
        let (usable, _) = roots.add_parsable_certificates(certificates.iter().cloned());
        if usable == 0 {
            return Err(refused(
                ConnectCause::UntrustedCertificate,
                match file {
                    Some(file) => format!(
                        "{} holds no certificate that can be used. It must be in the PEM format.",
                        file.display()
                    ),
                    None => "This computer has no list of trusted authorities. Name a certificate file for this source."
                        .into(),
                },
            ));
        }
        Ok(Self {
            roots,
            certificates,
            of_the_source: file.is_some(),
        })
    }
}

fn read_authorities(file: &Path) -> Result<Vec<CertificateDer<'static>>, ConnectError> {
    let why = match read(file) {
        Contents::Bytes(pem) => {
            return Ok(CertificateDer::pem_slice_iter(&pem)
                .filter_map(Result::ok)
                .collect());
        }
        Contents::Missing => "does not exist",
        Contents::Ignored(_) => "cannot be read",
    };
    let message = format!(
        "The certificate file of this source {why}: {}.",
        file.display()
    );
    Err(refused(ConnectCause::UntrustedCertificate, message))
}

fn refused(cause: ConnectCause, message: String) -> ConnectError {
    failure(cause, format!("{message} Your password was not sent."))
}

/// Checks the certificate of one connection, and remembers what rustls would keep to itself or only tell as a text.
struct Verifier {
    tls: Arc<Tls>,
    provider: Arc<CryptoProvider>,
    version: OnceLock<&'static str>,
    refusal: OnceLock<ConnectError>,
}

/// Rustls asks for it. The certificate and the host stay out.
impl fmt::Debug for Verifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Verifier").finish_non_exhaustive()
    }
}

impl Verifier {
    fn check(
        &self,
        shown: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        now: UnixTime,
    ) -> Result<(), rustls::Error> {
        let Some(trusted) = &self.tls.trusted else {
            return Ok(());
        };
        let read = Certificate::from_der(shown).map(|read| read.tbs_certificate);
        let is_in_the_file = trusted.certificates.iter().any(|known| known == shown);
        // Rustls would complain about the form of these first. That would hide what a human can do something about.
        if let Ok(read) = &read {
            let is_self_signed = read.issuer == read.subject;
            if is_self_signed && !is_in_the_file {
                return Err(CertificateError::UnknownIssuer.into());
            }
            if self.tls.for_this_host && names_of(read).is_empty() {
                return Err(CertificateError::NotValidForName.into());
            }
        }
        if is_in_the_file {
            // No authority vouches for it but the human. Rustls accepts that only from an authority's own certificate.
            check_dates(&read.map_err(|_| CertificateError::BadEncoding)?, now)?;
        } else {
            verify_server_cert_signed_by_trust_anchor(
                &ParsedCertificate::try_from(shown)?,
                &trusted.roots,
                intermediates,
                now,
                self.provider.signature_verification_algorithms.all,
            )?;
        }
        if self.tls.for_this_host {
            verify_server_name(&ParsedCertificate::try_from(shown)?, &self.tls.name)?;
        }
        Ok(())
    }

    fn refuse(&self, shown: &CertificateDer<'_>, error: rustls::Error) -> rustls::Error {
        let refusal = self.tls.refusal(shown, &error);
        // Nothing asks a second time after a refusal.
        let _ = self.refusal.set(refusal);
        error
    }

    fn failure(&self, error: &io::Error) -> ConnectError {
        if let Some(refusal) = self.refusal.get() {
            return refusal.clone();
        }
        match error.get_ref().and_then(|error| error.downcast_ref()) {
            Some(rustls::Error::AlertReceived(alert)) => other(format!(
                "The server ended the TLS handshake: {alert:?}. Nothing else was sent."
            )),
            Some(error) => other(format!(
                "The TLS handshake failed: {error}. Nothing else was sent."
            )),
            None if error.kind() == io::ErrorKind::UnexpectedEof => hung_up(),
            None => broken(error),
        }
    }
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        shown: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        self.check(shown, intermediates, now)
            .map(|()| ServerCertVerified::assertion())
            .map_err(|error| self.refuse(shown, error))
    }

    // The signatures are checked in every mode. They bind the connection to the certificate that was shown, and the
    // certificate to the login if the server supports that. So even where nobody checks the certificate, a SCRAM login
    // finds out somebody in the middle.

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        shown: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let _ = self.version.set("TLS 1.2");
        let known = &self.provider.signature_verification_algorithms;
        verify_tls12_signature(message, shown, signature, known)
            .map_err(|error| self.refuse(shown, error))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        shown: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let _ = self.version.set("TLS 1.3");
        let known = &self.provider.signature_verification_algorithms;
        verify_tls13_signature(message, shown, signature, known)
            .or_else(|error| {
                // Rustls reads no certificates of version 1, which `openssl req` still makes by hand. The key is all
                // that this check needs.
                let key = key_of(shown).ok_or(error)?;
                verify_tls13_signature_with_raw_key(message, &key, signature, known)
            })
            .map_err(|error| self.refuse(shown, error))
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn key_of(shown: &CertificateDer<'_>) -> Option<SubjectPublicKeyInfoDer<'static>> {
    let certificate = Certificate::from_der(shown).ok()?;
    let key = certificate.tbs_certificate.subject_public_key_info;
    Some(SubjectPublicKeyInfoDer::from(key.to_der().ok()?))
}

fn check_dates(shown: &TbsCertificate, now: UnixTime) -> Result<(), CertificateError> {
    let validity = shown.validity;
    let seconds = |time: Time| UnixTime::since_unix_epoch(time.to_unix_duration());
    if now < seconds(validity.not_before) {
        return Err(CertificateError::NotValidYetContext {
            time: now,
            not_before: seconds(validity.not_before),
        });
    }
    if now > seconds(validity.not_after) {
        return Err(CertificateError::ExpiredContext {
            time: now,
            not_after: seconds(validity.not_after),
        });
    }
    Ok(())
}

impl Tls {
    /// Says what is wrong with the certificate, and what would help where that is clear.
    fn refusal(&self, shown: &CertificateDer<'_>, error: &rustls::Error) -> ConnectError {
        let certificate = Certificate::from_der(shown)
            .ok()
            .map(|certificate| certificate.tbs_certificate);
        let issuer = certificate.as_ref().and_then(|c| readable(&c.issuer));
        let by = issuer
            .as_ref()
            .map(|issuer| format!(" It was issued by “{issuer}”."))
            .unwrap_or_default();
        let Some(shown) = certificate else {
            return refused(
                ConnectCause::BadCertificate,
                "The certificate of the server cannot be read.".into(),
            );
        };
        let reason = match error {
            rustls::Error::InvalidCertificate(reason) => reason.clone(),
            _ => CertificateError::ApplicationVerificationFailure,
        };
        let host = &self.host;
        let mut cause = ConnectCause::BadCertificate;
        let message = match reason {
            CertificateError::UnknownIssuer => {
                cause = ConnectCause::UntrustedCertificate;
                if self.trusted.as_ref().is_some_and(|t| t.of_the_source) {
                    format!(
                        "The certificate file of this source does not vouch for the certificate of the server.{by}"
                    )
                } else {
                    let issuer = issuer.map_or("somebody".into(), |issuer| format!("“{issuer}”"));
                    format!(
                        "The certificate of the server was issued by {issuer}, and this computer does not know that \
                         authority. If you do, name its certificate file in the source."
                    )
                }
            }
            // Of the server or of an authority between it and the one that we trust.
            CertificateError::ExpiredContext { not_after, .. } => format!(
                "The certificate of the server expired on {}.",
                day(not_after)
            ),
            CertificateError::NotValidYetContext { not_before, .. } => format!(
                "The certificate of the server is only valid from {} on. The clock of this computer may be wrong.",
                day(not_before)
            ),
            CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
                match names_of(&shown) {
                    names if names.is_empty() => format!(
                        "The certificate of the server is not for {host}: it names no host in its alternative names. Give \
                         the server one that does, or check only the authority."
                    ),
                    names => format!(
                        "The certificate of the server is for {}, and not for {host}.",
                        names.join(", ")
                    ),
                }
            }
            CertificateError::BadSignature => {
                format!("The server could not prove that the certificate is its own.{by}")
            }
            // Rustls is stricter than OpenSSL here, so people come with certificates that work elsewhere.
            _ if shown.version != Version::V3 => {
                cause = ConnectCause::UntrustedCertificate;
                format!(
                    "The certificate of the server has an old format, X.509 version 1. {ANOTHER_ONE}"
                )
            }
            _ if is_for_authorities(&shown) => {
                cause = ConnectCause::UntrustedCertificate;
                format!(
                    "The certificate of the server is one for an authority and not for a server. {ANOTHER_ONE}"
                )
            }
            _ => format!("The certificate of the server cannot be used: {error}.{by}"),
        };
        refused(cause, message)
    }
}

const ANOTHER_ONE: &str = "Name this very certificate in the source, or give the server a new one.";

fn is_for_authorities(shown: &TbsCertificate) -> bool {
    matches!(
        shown.get(),
        Ok(Some((_, BasicConstraints { ca: true, .. })))
    )
}

fn day(time: UnixTime) -> String {
    DateTime::from_unix_duration(Duration::from_secs(time.as_secs())).map_or_else(
        |_| "an unknown day".into(),
        |day| format!("{}-{:02}-{:02}", day.year(), day.month(), day.day()),
    )
}

/// The name that people know an authority by. Everything that is in it if it has none.
fn readable(name: &Name) -> Option<String> {
    let common = name
        .0
        .iter()
        .flat_map(|part| part.0.iter())
        .find(|part| part.oid == rfc4519::CN)
        .and_then(|part| str::from_utf8(part.value.value()).ok());
    let shown = common.map_or_else(|| one_line(&name.to_string()), one_line);
    (!shown.is_empty()).then_some(shown)
}

fn names_of(shown: &TbsCertificate) -> Vec<String> {
    let Ok(Some((_, SubjectAltName(names)))) = shown.get() else {
        return Vec::new();
    };
    names
        .iter()
        .filter_map(|name| match name {
            GeneralName::DnsName(name) => Some(one_line(name.as_str())),
            GeneralName::IpAddress(ip) => address(ip.as_bytes()).map(|ip| ip.to_string()),
            _ => None,
        })
        .take(MOST_NAMES)
        .collect()
}

fn address(bytes: &[u8]) -> Option<IpAddr> {
    <[u8; 4]>::try_from(bytes)
        .map(IpAddr::from)
        .or_else(|_| <[u8; 16]>::try_from(bytes).map(IpAddr::from))
        .ok()
}

/// A certificate can hold hundreds of names, and nobody reads them in a message.
const MOST_NAMES: usize = 5;
