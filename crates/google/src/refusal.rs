//! Why gcloud failed, read from what it wrote. `knowledge/facts/gcp-databases.md` has the texts and where they are from.

use tandem_connector_api::CloudRefusal;
use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum No {
    /// What was asked for, and Google did not say that it is the project.
    #[error("not found")]
    NotFound,
    #[error(transparent)]
    Refusal(#[from] CloudRefusal),
}

/// For a list, where nothing else than the project can be missing.
impl From<No> for CloudRefusal {
    fn from(no: No) -> Self {
        match no {
            No::NotFound => Self::UnknownProject,
            No::Refusal(refusal) => refusal,
        }
    }
}

/// The order matters: several of these texts hold the words of a later one.
pub(crate) fn read(words: &str) -> No {
    let words = words.find("ERROR: ").map_or(words, |at| &words[at..]);
    let has = |parts: &[&str]| parts.iter().any(|part| words.contains(part));
    let refusal = if has(&["do not currently have an active account"]) {
        CloudRefusal::NoAccount
    } else if has(&[
        "invalid_grant",
        "Reauthentication failed",
        "does not have any valid credentials",
        "UNAUTHENTICATED",
    ]) {
        CloudRefusal::LoginExpired
    } else if has(&["SERVICE_DISABLED", "has not been used in project"]) {
        // Cloud SQL puts this behind the words of a missing permission.
        CloudRefusal::ApiOff
    } else if has(&["SSLError"]) {
        // Somebody answers, and with a certificate that gcloud does not trust. Only its own words help here.
        other(words)
    } else if has(&[
        "crashed (ConnectionError)",
        "crashed (ConnectTimeout)",
        "crashed (ReadTimeout)",
        // These follow "problem refreshing your current auth tokens", and then gcloud asks the person to sign in.
        "NewConnectionError",
        "NameResolutionError",
        "ConnectTimeoutError",
        "Read timed out",
    ]) {
        CloudRefusal::OutOfReach
    } else if has(&["RESOURCE_EXHAUSTED", "'status': 429", "'status': '429'"]) {
        CloudRefusal::TooManyRequests
    } else if has(&["UNAVAILABLE", "'status': 50", "'status': '50"]) {
        CloudRefusal::Unavailable
    } else if has(&[
        "PERMISSION_DENIED",
        "does not have permission to access",
        // So it says for one instance of Cloud SQL, also if the API is off. It does not mean that the instance is gone.
        "or you are not authorized to access it",
    ]) {
        CloudRefusal::NoPermission {
            said: in_short(words).into(),
        }
    } else if has(&["NOT_FOUND", " not found: "]) {
        // "Project shop-prod not found", and not "Resource 'projects/shop-prod/…' was not found".
        if words.to_lowercase().contains("project ") {
            CloudRefusal::UnknownProject
        } else {
            return No::NotFound;
        }
    } else {
        other(words)
    };
    No::Refusal(refusal)
}

pub(crate) fn other(words: &str) -> CloudRefusal {
    CloudRefusal::Other {
        said: in_short(words).into(),
    }
}

/// Without which of its commands it was, whose login it is, and the error once more as data. And without the advice to
/// sign in: where that helps, it is a refusal of its own.
pub(crate) fn in_short(words: &str) -> String {
    const MOST: usize = 2_000;
    let words = words.strip_prefix("ERROR: ").unwrap_or(words);
    let words = match words.strip_prefix("(gcloud.") {
        Some(rest) => rest.split_once(") ").map_or(words, |(_, rest)| rest),
        None => words,
    };
    let ends = [
        " This command is authenticated as ",
        "\n- '@type': ",
        "\nPlease run:\n",
        "\nIf you would like to report this issue",
    ];
    let end = ends.iter().filter_map(|end| words.find(end)).min();
    let words = words[..end.unwrap_or(words.len())].trim();
    if words.is_empty() {
        return "It ended without a word.".to_owned();
    }
    match words.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}…", &words[..end]),
        None => words.to_owned(),
    }
}

/// The others are in `tests/google`, where the fake plays them.
#[cfg(test)]
mod tests {
    use super::*;

    fn said(words: &str) -> String {
        match read(words) {
            No::Refusal(CloudRefusal::Other { said }) => said.to_string(),
            other => panic!("{other:?}"),
        }
    }

    /// A program of the company opens every connection, and the person has to name its certificate to gcloud. Both texts
    /// have the words of a network that is not there. From gcloud 594, in front of a server with a certificate of its own.
    #[test]
    fn a_certificate_that_gcloud_does_not_trust_is_not_a_missing_network() {
        let reason = "HTTPSConnectionPool(host='127.0.0.1', port=40491): Max retries exceeded with url: /x (Caused by \
            SSLError(SSLCertVerificationError(1, '[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed')))";
        let advice = "gcloud's default CA certificates failed to verify your connection.\n\
            To use a custom CA certificates file, please run the following command:\n  \
            gcloud config set core/custom_ca_certs_file /path/to/ca_certs";
        let crashed = format!(
            "ERROR: gcloud crashed (SSLError): {reason}\n\n{advice}\n\n\
            If you would like to report this issue, please run the following command:\n  gcloud feedback\n"
        );
        let expected = format!("gcloud crashed (SSLError): {reason}\n\n{advice}");
        assert_eq!(said(&crashed), expected);

        let problem = "There was a problem refreshing your current auth tokens:";
        let at_login = format!(
            "ERROR: (gcloud.alloydb.clusters.list) {problem} {reason}\nPlease run:\n\n  $ gcloud auth login\n"
        );
        assert_eq!(said(&at_login), format!("{problem} {reason}"));
    }

    #[test]
    fn what_nobody_knows_is_said_in_its_own_words() {
        assert_eq!(
            said("ERROR: (gcloud.sql.instances.list) Something new\n"),
            "Something new"
        );
        assert_eq!(
            said("bin/gcloud: 1: python: not found"),
            "bin/gcloud: 1: python: not found"
        );
        assert_eq!(said(" \n"), "It ended without a word.");
        let long = said(&"ư".repeat(5_000));
        assert_eq!(long.chars().count(), 2_001);
        assert!(long.ends_with('…'));
    }

    /// gcloud says many things before it fails, and only the failure counts.
    #[test]
    fn a_warning_is_not_the_reason() {
        let words = "WARNING: API has not been used in project x before.\n\
            ERROR: (gcloud.sql.instances.list) RESOURCE_EXHAUSTED: Quota exceeded.\n";
        assert!(matches!(
            read(words),
            No::Refusal(CloudRefusal::TooManyRequests)
        ));
    }
}
