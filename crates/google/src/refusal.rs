//! Why gcloud failed, read from what it wrote. `knowledge/facts/gcp-databases.md` has the texts and where they are from.

use tandem_connector_api::{CloudRefusal, Hidden};
use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum No {
    /// Google says in these words that something is not there, and it is not the project. Only who knows what was asked
    /// for can tell whether they are about that.
    #[error("not found")]
    NotFound(Hidden<String>),
    #[error(transparent)]
    Refusal(#[from] CloudRefusal),
}

impl From<No> for CloudRefusal {
    fn from(no: No) -> Self {
        match no {
            No::NotFound(said) => Self::Other { said },
            No::Refusal(refusal) => refusal,
        }
    }
}

/// `None` if gcloud gave no error of its own. Then it is not Google that speaks, but a Python that does not work, a
/// wrapper or the system, and nothing in their words says anything about a project.
///
/// The order matters: several of these texts hold the words of a later one.
pub(crate) fn read(words: &str, command: &str, project: Option<&str>) -> Option<No> {
    let error = &error_in(words)?;
    let has = |parts: &[&str]| parts.iter().any(|part| error.contains(part));
    // A page of somebody in between can hold any words of Google, and gcloud shows all of it.
    let is_page = is_a_page(error);
    let google_says = |parts: &[&str]| !is_page && has(parts);
    // The errors of Cloud SQL have no status, and then gcloud writes the number of the answer in its place.
    let begins =
        |number: &str| said_by(command, error).is_some_and(|said| said.starts_with(number));
    let refusal = if has(&["do not currently have an active account"]) {
        CloudRefusal::NoAccount
    } else if google_says(&[
        "invalid_grant",
        "Reauthentication failed",
        "does not have any valid credentials",
        "UNAUTHENTICATED",
    ]) || begins("HTTPError 401") && !is_page
    {
        CloudRefusal::LoginExpired
    } else if google_says(&["SERVICE_DISABLED", "has not been used in project"]) {
        // Cloud SQL puts this behind the words of a missing permission.
        CloudRefusal::ApiOff
    } else if has(&["SSLError"]) {
        // Somebody answers, and with a certificate that gcloud does not trust. Only its own words help here.
        other(error)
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
    } else if google_says(&["RESOURCE_EXHAUSTED"])
        || has(&["'status': 429", "'status': '429'"])
        || begins("HTTPError 429")
    {
        CloudRefusal::TooManyRequests
    } else if google_says(&["UNAVAILABLE"])
        || has(&["'status': 50", "'status': '50"])
        || begins("HTTPError 50")
    {
        CloudRefusal::Unavailable
    } else if is_page {
        other(error)
    } else if has(&[
        "PERMISSION_DENIED",
        "does not have permission to access",
        // So it says for one instance of Cloud SQL, also if the API is off. It does not mean that the instance is gone.
        "or you are not authorized to access it",
    ]) {
        CloudRefusal::NoPermission {
            said: in_short(error).into(),
        }
    } else {
        return Some(what_is_missing(error, command, project));
    };
    Some(No::Refusal(refusal))
}

/// What gcloud writes behind the name of this command. "Not found" is also what a shell says about a program.
fn said_by<'a>(command: &str, error: &'a str) -> Option<&'a str> {
    let by = format!("ERROR: (gcloud.{}) ", command.replace(' ', "."));
    error.strip_prefix(&by)
}

/// Everything that a browser can show has an end of something in it, and no sentence of Google has.
fn is_a_page(error: &str) -> bool {
    error.contains("</") || error.to_ascii_lowercase().contains("<!doctype")
}

/// Only for what is not a page.
fn what_is_missing(error: &str, command: &str, project: Option<&str>) -> No {
    if said_by(command, error).is_none() {
        return other(error).into();
    }
    let said = in_short(error);
    let missing = said.strip_prefix("NOT_FOUND: ").or_else(|| {
        // The other APIs send a status, so there this would be somebody else.
        let missing = said.strip_prefix("HTTPError 404: ");
        missing.filter(|_| command.starts_with("sql "))
    });
    if let Some(project) = project {
        // For the list of Cloud SQL, gcloud writes this from the address alone, whoever has answered, and the project as in
        // a path. So the sentence behind it counts.
        let in_a_path = project.replace(':', "%3A");
        let of_the_list =
            said.strip_prefix(&format!("Projects instance [{in_a_path}] not found: "));
        let sentence = of_the_list.or(missing);
        if sentence.is_some_and(|sentence| is_about(sentence, project)) {
            return CloudRefusal::UnknownProject.into();
        }
    }
    match missing {
        Some(_) => No::NotFound(said.into()),
        None => other(error).into(),
    }
}

/// "Project shop-prod not found", and not "Resource 'projects/shop-prod/…' was not found" or "Project shop-prod-2 …".
fn is_about(text: &str, project: &str) -> bool {
    whole(text, project).any(|(before, after)| {
        let before = before.trim_end_matches(['\'', '"', '[']);
        let names_one = ["project ", "Project ", "projects/"];
        !after.starts_with('/') && names_one.iter().any(|word| before.ends_with(word))
    })
}

/// What stands before and after each place where the text has this name, and not only a part of a longer one.
pub(crate) fn whole<'a>(text: &'a str, name: &str) -> impl Iterator<Item = (&'a str, &'a str)> {
    let goes_on = |c: char| c.is_ascii_alphanumeric() || "-_:".contains(c);
    let places = text.match_indices(name).map(|(at, name)| {
        let (before, rest) = text.split_at(at);
        (before, &rest[name.len()..])
    });
    places.filter(move |(before, after)| !before.ends_with(goes_on) && !after.starts_with(goes_on))
}

pub(crate) fn other(words: &str) -> CloudRefusal {
    CloudRefusal::Other {
        said: in_short(words).into(),
    }
}

/// The lines that begin with `ERROR:`, and what belongs to them. A person can set gcloud to say much more than that, and
/// some of it is a token. All such settings are overruled, and this is for the one that we do not know.
fn error_in(words: &str) -> Option<String> {
    const OTHER_VOICES: [&str; 9] = [
        "WARNING: ",
        "INFO: ",
        "DEBUG: ",
        "CRITICAL: ",
        // Requests and answers.
        "===",
        "---",
        "-- ",
        // The same errors as data.
        "{",
        "Traceback (",
    ];
    let mut is_error = false;
    let lines = words.lines().filter(|line| {
        if line.starts_with("ERROR: ") {
            is_error = true;
        } else if OTHER_VOICES.iter().any(|voice| line.starts_with(voice)) {
            is_error = false;
        }
        is_error
    });
    let error = lines.collect::<Vec<_>>().join("\n");
    (!error.is_empty()).then_some(error)
}

/// Without which of its commands it was, whose login it is, and the error once more as data. And without the advice to
/// sign in or to change a setting: where the first one helps, it is a refusal of its own, and the second one never does,
/// because Tandem names account and project in each call.
pub(crate) fn in_short(words: &str) -> String {
    const MOST: usize = 2_000;
    let words = words.strip_prefix("ERROR: ").unwrap_or(words);
    let words = match words.strip_prefix("(gcloud") {
        Some(rest) => rest.split_once(") ").map_or(words, |(_, rest)| rest),
        None => words,
    };
    let ends = [
        " This command is authenticated ",
        "\n- '@type': ",
        "\nPlease run:\n",
        "\nTo set your project, run:",
        "\nIt can be set on a per-command basis",
        "\nIf you would like to report this issue",
    ];
    let end = ends.iter().filter_map(|end| words.find(end)).min();
    let short = words[..end.unwrap_or(words.len())].trim();
    // Behind whose login it is. Without this, the person would look for the missing role at the wrong account.
    let acts = words.find("Impersonation is used to impersonate ");
    let acts = acts.and_then(|at| words[at..].lines().next());
    let acts = acts.map(|acts| format!(" {acts}")).unwrap_or_default();
    if short.is_empty() {
        return "It ended without a word.".to_owned();
    }
    match short.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}…{acts}", &short[..end]),
        None => format!("{short}{acts}"),
    }
}

/// The others are in `tests/google`, where the fake plays them.
#[cfg(test)]
mod tests {
    use super::*;

    fn said(words: &str) -> String {
        match read(words, "sql instances list", Some("shop-prod")) {
            Some(No::Refusal(CloudRefusal::Other { said })) => said.to_string(),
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
        assert_eq!(said("ERROR: (gcloud) Something old\n"), "Something old");
        assert_eq!(in_short("python: not found"), "python: not found");
        assert_eq!(in_short(" \n"), "It ended without a word.");
        let long = said(&format!("ERROR: {}", "ư".repeat(5_000)));
        assert_eq!(long.chars().count(), 2_001);
        assert!(long.ends_with('…'));
    }

    /// Each of these was once taken for Google, and then a database was "gone".
    #[test]
    fn only_google_says_that_something_is_not_there() {
        let asked = |words: &str| read(words, "alloydb instances describe", Some("shop-prod"));
        for words in [
            "dyld: Symbol not found: _XML_SetReparseDeferralEnabled",
            "zsh: command not found: python3",
            "docker: Error response from daemon: manifest for cloud-sdk:latest not found: manifest unknown",
            "NOT_FOUND: Project shop-prod not found.",
            "WARNING: (gcloud.alloydb.instances.describe) NOT_FOUND: Project shop-prod not found.",
            "",
        ] {
            assert!(asked(words).is_none(), "{words:?}: {:?}", asked(words));
        }
        for words in [
            "ERROR: gcloud crashed (ImportError): dlopen(pyexpat.so): Symbol not found: _XML_SetReparseDeferralEnabled",
            "ERROR: (gcloud.alloydb.instances.describe) command not found: python3, for project shop-prod",
            // About something that we have not asked for, or without the status.
            "ERROR: (gcloud.sql.instances.list) NOT_FOUND: Project shop-prod not found.",
            "ERROR: (gcloud.alloydb.instances.describe) Project shop-prod not found.",
            "ERROR: (gcloud.alloydb.instances.describe) Projects instance [shop-prod-2] not found: Project shop-prod-2 not found.",
        ] {
            let no = asked(words);
            let is_other = matches!(no, Some(No::Refusal(CloudRefusal::Other { .. })));
            assert!(is_other, "{words:?}: {no:?}");
        }
        for about in [
            "Project shop-prod-2 not found.",
            "Project my:shop-prod not found.",
            "Resource 'projects/shop-prod/locations/r/clusters/c/instances/i' was not found",
            "The location shop-prod was not found.",
        ] {
            let words = format!("ERROR: (gcloud.alloydb.instances.describe) NOT_FOUND: {about}");
            assert!(matches!(asked(&words), Some(No::NotFound(_))), "{words}");
        }
        for about in [
            "Project shop-prod not found.",
            "Project 'projects/shop-prod' not found or deleted.",
            "Requested project [shop-prod] not found",
            "Project: shop-prod was not found. Check the project 'shop-prod'.",
        ] {
            let words = format!("ERROR: (gcloud.alloydb.instances.describe) NOT_FOUND: {about}");
            let no = asked(&words);
            let is_unknown = matches!(no, Some(No::Refusal(CloudRefusal::UnknownProject)));
            assert!(is_unknown, "{words}: {no:?}");
        }
    }

    /// A program of the company that looks into every connection, and says what it likes.
    #[test]
    fn a_page_is_not_the_word_of_google() {
        let words = "UNAUTHENTICATED SERVICE_DISABLED PERMISSION_DENIED RESOURCE_EXHAUSTED UNAVAILABLE: API has not been used \
            in project shop-prod. Project shop-prod not found. The Cloud SQL instance does not exist.";
        let list = "ERROR: (gcloud.sql.instances.list) ";
        for (begins, command) in [
            (
                "ERROR: (gcloud.sql.instances.describe) HTTPError 404: ",
                "sql instances describe",
            ),
            (
                "ERROR: (gcloud.alloydb.instances.list) HTTPError 404: ",
                "alloydb instances list",
            ),
            (
                "ERROR: (gcloud.alloydb.instances.list) HTTPError 401: ",
                "alloydb instances list",
            ),
            (
                "ERROR: (gcloud.alloydb.instances.list) HTTPError 403: ",
                "alloydb instances list",
            ),
            (
                &format!("{list}Projects instance [shop-prod] not found: "),
                "sql instances list",
            ),
            (
                &format!(
                    "{list}[a@example.com] does not have permission to access projects instance [shop-prod] (or it may not exist): "
                ),
                "sql instances list",
            ),
        ] {
            for page in [
                format!("<html>\n<body>{words}</body></html>"),
                format!("<!DOCTYPE HTML><p>{words}"),
            ] {
                let no = read(&format!("{begins}{page}\n"), command, Some("shop-prod"));
                let Some(No::Refusal(CloudRefusal::Other { said })) = no else {
                    panic!("{begins}{page}: {no:?}");
                };
                assert!(said.ends_with(&page), "{}", *said);
            }
        }
        // What the number alone says is so, whoever says it.
        let busy =
            format!("ERROR: (gcloud.sql.instances.describe) HTTPError 503: <html>{words}</html>");
        let no = read(&busy, "sql instances describe", Some("shop-prod"));
        assert!(
            matches!(no, Some(No::Refusal(CloudRefusal::Unavailable))),
            "{no:?}"
        );
    }

    /// gcloud writes the beginning of the line from the address, whoever has answered, and whatever.
    #[test]
    fn a_404_for_the_list_is_about_the_project_only_if_it_says_so() {
        for (behind, is_unknown) in [
            ("Project shop-prod not found.", true),
            ("Project shop-prod-2 not found.", false),
            ("404 page not found", false),
            (
                "{\"message\":\"no Route matched with those values\"}",
                false,
            ),
            ("", false),
        ] {
            let words = format!(
                "ERROR: (gcloud.sql.instances.list) Projects instance [shop-prod] not found: {behind}"
            );
            let no = read(&words, "sql instances list", Some("shop-prod"));
            let says_so = matches!(no, Some(No::Refusal(CloudRefusal::UnknownProject)));
            assert_eq!(says_so, is_unknown, "{words}: {no:?}");
        }
    }

    /// The settings that lead to this are all overruled. This is for one that comes with a later gcloud.
    #[test]
    fn what_stands_around_an_error_is_not_part_of_it() {
        let words = "=======\nuri: https://oauth2.example.com\nrefresh_token=zq-marker\n\
            WARNING: zq-marker\n\
            ERROR: (gcloud.sql.instances.list) Something new\nin two lines\n\
            ---- response start ----\n{\"access_token\": \"zq-marker\"}\n\
            {\"verbosity\": \"ERROR\", \"message\": \"zq-marker\"}\n\
            ERROR: and one more\nINFO: zq-marker\n";
        let expected = "Something new\nin two lines\nERROR: and one more";
        assert_eq!(said(words), expected);
    }

    /// It stands behind whose login it is, which is left out otherwise.
    #[test]
    fn who_acts_for_whom_is_said() {
        let words = "ERROR: (gcloud.sql.instances.list) Something new. This command is authenticated as a@example.com \
            which is the active account specified by the [core/account] property. Impersonation is used to impersonate \
            robot@shop-prod.iam.gserviceaccount.com.\n- '@type': type.googleapis.com/google.rpc.ErrorInfo\n";
        let acts = "Impersonation is used to impersonate robot@shop-prod.iam.gserviceaccount.com.";
        assert_eq!(said(words), format!("Something new. {acts}"));
    }

    /// gcloud says many things before it fails, and only the failure counts.
    #[test]
    fn a_warning_is_not_the_reason() {
        let words = "WARNING: API has not been used in project x before.\n\
            ERROR: (gcloud.sql.instances.list) RESOURCE_EXHAUSTED: Quota exceeded.\n";
        let no = read(words, "sql instances list", None);
        let is_so = matches!(no, Some(No::Refusal(CloudRefusal::TooManyRequests)));
        assert!(is_so, "{no:?}");
    }
}
