//! What gcloud lists, and what of it is for us.

use std::collections::BTreeMap;

use serde::Deserialize;
use tandem_connector_api::{
    Admission, Authority, CloudAccount, CloudPlace, CloudProject, CloudRefusal, CloudService,
    FoundCertificate, FoundInstance, FoundInstances, GoogleCertificate, Hidden, InstanceKind,
    InstanceName, InstanceState, NotPostgres, Presence, SilentRegions,
};

use crate::refusal::{No, other, whole};
use crate::{Answer, Google};

type Labels = BTreeMap<String, String>;

pub(crate) async fn accounts(google: &Google) -> Result<Vec<CloudAccount>, CloudRefusal> {
    #[derive(Deserialize)]
    struct Account {
        account: String,
        status: Option<String>,
    }
    let answer = google.ask("auth list", None, None, &[]).await?;
    let accounts: Vec<Account> = answer.read()?;
    if accounts.is_empty() {
        return Err(CloudRefusal::NoAccount);
    }
    let accounts = accounts.into_iter().map(|account| CloudAccount {
        name: account.account.into(),
        is_active: account.status.as_deref() == Some("ACTIVE"),
    });
    Ok(accounts.collect())
}

pub(crate) async fn projects(
    google: &Google,
    account: &str,
) -> Result<Vec<CloudProject>, CloudRefusal> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Project {
        project_id: String,
        name: Option<String>,
        labels: Option<Labels>,
    }
    let answer = google
        .ask("projects list", Some(account), None, &[])
        .await?;
    let projects: Vec<Project> = answer.read()?;
    let projects = projects.into_iter().map(|project| CloudProject {
        name: project
            .name
            .unwrap_or_else(|| project.project_id.clone())
            .into(),
        id: project.project_id.into(),
        labels: project.labels.unwrap_or_default().into(),
    });
    Ok(projects.collect())
}

pub(crate) async fn instances(
    google: &Google,
    of: &CloudPlace,
    service: CloudService,
) -> Result<FoundInstances, CloudRefusal> {
    match service {
        CloudService::AlloyDb => alloy_db(google, of).await,
        CloudService::CloudSql => cloud_sql(google, of).await,
    }
}

/// Every refusal that is not about the instance itself says that nobody knows.
pub(crate) async fn is_there(
    google: &Google,
    account: &str,
    name: &InstanceName,
) -> Result<Presence, CloudRefusal> {
    #[derive(Deserialize)]
    struct Instance {
        name: String,
        /// Only Cloud SQL has it here. In the name of AlloyDB it is a part.
        region: Option<String>,
    }
    // They stand in arguments and in the path that gcloud makes of them. It would take `--impersonate-service-account=…`
    // for an option, a whole path for an instance of another project, and `-` for every one.
    if !is_well_formed(name) {
        return Err(other("This is not the name of an instance."));
    }
    let (command, options, instance) = match name {
        InstanceName::AlloyDb {
            region,
            cluster,
            instance,
            ..
        } => {
            let place = [
                format!("--cluster={}", **cluster),
                format!("--region={}", **region),
            ];
            ("alloydb instances describe", place.to_vec(), instance)
        }
        InstanceName::CloudSql { instance, .. } => ("sql instances describe", Vec::new(), instance),
    };
    let mut arguments = vec![(**instance).clone()];
    arguments.extend(options);
    let project = Some(name.project());
    match google
        .ask(command, Some(account), project, &arguments)
        .await
    {
        Ok(answer) => {
            let found: Instance = answer.read()?;
            if !is_answer_about(&found.name, name) {
                return Err(CloudRefusal::NotUnderstood);
            }
            match (name, &found.region) {
                (InstanceName::CloudSql { region, .. }, Some(other_one))
                    if *other_one != **region =>
                {
                    // A name is there once in a project of Cloud SQL, and Google finds it without the region.
                    let said = format!(
                        "Google has this name in {other_one}, and not in {}.",
                        **region
                    );
                    Err(other(&said))
                }
                (InstanceName::CloudSql { .. }, None) => Err(CloudRefusal::NotUnderstood),
                _ => Ok(Presence::There),
            }
        }
        Err(No::NotFound(said)) if says_gone(&said, name) => Ok(Presence::NotFound),
        Err(no) => Err(no.into()),
    }
}

/// Each part as Google lets people name it. The project can be an old one: with the domain of its company, or with a digit
/// at the beginning. Cloud SQL also takes the number of a project.
fn is_well_formed(name: &InstanceName) -> bool {
    let is_plain = |part: &str, most: usize| {
        let plain = |byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-');
        (1..=most).contains(&part.len())
            && part.bytes().all(plain)
            && !part.starts_with('-')
            && !part.ends_with('-')
    };
    let is_part = |part: &str, most| {
        is_plain(part, most) && part.starts_with(|c: char| c.is_ascii_lowercase())
    };
    let is_project = |project: &str| match project.split_once(':') {
        Some((domain, id)) => is_plain(id, 63) && domain.split('.').all(|part| is_plain(part, 63)),
        None => is_plain(project, 63),
    };
    match name {
        InstanceName::AlloyDb {
            project,
            region,
            cluster,
            instance,
        } => {
            is_project(project)
                && [region, cluster, instance]
                    .iter()
                    .all(|part| is_part(part, 63))
        }
        InstanceName::CloudSql {
            project,
            region,
            instance,
        } => is_project(project) && is_part(region, 63) && is_part(instance, 98),
    }
}

/// Whether this is what Google calls the instance that we asked for. AlloyDB writes the whole path.
fn is_answer_about(found: &str, name: &InstanceName) -> bool {
    match name {
        InstanceName::AlloyDb { project, .. } => {
            let Some((of, rest)) = found
                .strip_prefix("projects/")
                .and_then(|path| path.split_once('/'))
            else {
                return false;
            };
            // The number of the project says nothing against it. Another name does.
            let is_number = of.bytes().all(|byte| byte.is_ascii_digit());
            (of == **project || is_number)
                && format!("projects/{}/{rest}", **project) == path_of(name)
        }
        InstanceName::CloudSql { instance, .. } => found == **instance,
    }
}

/// As AlloyDB names an instance. Cloud SQL has no such path.
fn path_of(name: &InstanceName) -> String {
    match name {
        InstanceName::AlloyDb {
            project,
            region,
            cluster,
            instance,
        } => format!(
            "projects/{}/locations/{}/clusters/{}/instances/{}",
            **project, **region, **cluster, **instance
        ),
        InstanceName::CloudSql { instance, .. } => (**instance).clone(),
    }
}

/// Only a sentence about this very instance, or about its cluster, without which there is no instance either. AlloyDB names
/// what is missing. Cloud SQL does not, and its whole answer is one sentence that it has for nothing else, to a command that
/// asked for one instance only.
fn says_gone(said: &str, name: &InstanceName) -> bool {
    match name {
        InstanceName::AlloyDb { .. } => {
            let path = path_of(name);
            let cluster = path.split_once("/instances/").map(|(cluster, _)| cluster);
            let mut missing = [Some(&*path), cluster].into_iter().flatten();
            missing.any(|path| whole(said, path).any(|(_, after)| !after.starts_with('/')))
        }
        InstanceName::CloudSql { .. } => {
            // Without a status, gcloud writes the number.
            let said = ["HTTPError 404: ", "NOT_FOUND: "].map(|status| said.strip_prefix(status));
            said.contains(&Some("The Cloud SQL instance does not exist."))
        }
    }
}

// ---- AlloyDB

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AlloyCluster {
    name: String,
    database_version: Option<String>,
    labels: Option<Labels>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AlloyInstance {
    name: String,
    uid: Option<String>,
    instance_type: Option<String>,
    state: Option<String>,
    ip_address: Option<String>,
    public_ip_address: Option<String>,
    read_pool_config: Option<ReadPool>,
    client_connection_config: Option<ClientConnection>,
    labels: Option<Labels>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReadPool {
    node_count: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientConnection {
    require_connectors: Option<bool>,
}

async fn alloy_db(google: &Google, of: &CloudPlace) -> Result<FoundInstances, CloudRefusal> {
    let (account, project) = (Some(&**of.account), Some(&**of.project));
    let everywhere = ["--cluster=-", "--region=-"].map(str::to_owned);
    let instances = google.ask("alloydb instances list", account, project, &everywhere);
    let clusters = google.ask("alloydb clusters list", account, project, &[]);
    // Without the clusters an instance only lacks its version and their labels. So their refusal does not count, and
    // nobody waits for them if the instances are refused.
    let clusters = async { Ok(clusters.await) };
    let (instances, clusters) = tokio::try_join!(instances, clusters)?;

    let mut silent = Silent::default();
    silent.add(&instances);
    let rows: Vec<AlloyInstance> = instances.read()?;
    let mut of_clusters = BTreeMap::new();
    if let Ok(clusters) = clusters {
        silent.add(&clusters);
        for cluster in clusters.read::<Vec<AlloyCluster>>().unwrap_or_default() {
            of_clusters.insert(cluster.name.clone(), cluster);
        }
    }
    let rows = rows.into_iter().map(|row| {
        let cluster = row
            .name
            .rsplit_once("/instances/")
            .map(|(cluster, _)| cluster);
        let cluster = of_clusters.get(cluster.unwrap_or_default());
        alloy_instance(row, cluster, &of.project)
    });
    Ok(FoundInstances {
        instances: rows
            .collect::<Option<_>>()
            .ok_or(CloudRefusal::NotUnderstood)?,
        silent: silent.regions(),
        not_postgres: NotPostgres::default(),
    })
}

/// `None` if it does not have the name of an instance.
fn alloy_instance(
    row: AlloyInstance,
    cluster: Option<&AlloyCluster>,
    project: &Hidden<String>,
) -> Option<FoundInstance> {
    let parts: Vec<&str> = row.name.split('/').collect();
    let [
        "projects",
        _,
        "locations",
        region,
        "clusters",
        of,
        "instances",
        instance,
    ] = parts[..]
    else {
        return None;
    };
    let name = InstanceName::AlloyDb {
        // As we asked. Google may write the number of the project here, and then this would be another instance.
        project: project.clone(),
        region: region.to_owned().into(),
        cluster: of.to_owned().into(),
        instance: instance.to_owned().into(),
    };
    let nodes = row.read_pool_config.and_then(|pool| pool.node_count);
    let kind = match row.instance_type.as_deref() {
        Some("PRIMARY") => InstanceKind::Primary,
        Some("READ_POOL") => InstanceKind::ReadPool { nodes },
        Some("SECONDARY") => InstanceKind::Secondary,
        other => InstanceKind::Other(other.unwrap_or("INSTANCE_TYPE_UNSPECIFIED").to_owned()),
    };
    let connectors = row
        .client_connection_config
        .and_then(|how| how.require_connectors);
    let mut labels = cluster
        .and_then(|cluster| cluster.labels.clone())
        .unwrap_or_default();
    labels.extend(row.labels.unwrap_or_default());
    Some(FoundInstance {
        name,
        id: some_text(row.uid),
        version: cluster.and_then(|cluster| version(cluster.database_version.as_deref()?)),
        kind,
        state: state(row.state, "READY"),
        private_address: some_text(row.ip_address),
        public_address: some_text(row.public_ip_address),
        certificate: FoundCertificate::NotGiven,
        admits: match connectors {
            Some(true) => Admission::OnlyConnectors,
            _ => Admission::Everyone,
        },
        labels: labels.into(),
    })
}

/// The regions that did not answer, from the warning about them.
#[derive(Default)]
struct Silent {
    named: Vec<Hidden<String>>,
    /// There is a warning of this kind that we cannot read, or there can be one that we have not seen.
    is_unclear: bool,
}

impl Silent {
    fn add(&mut self, answer: &Answer) {
        self.is_unclear |= answer.words_are_cut;
        for line in answer
            .words
            .lines()
            .filter(|line| line.contains("unreachable"))
        {
            let Some((_, places)) = line.split_once("locations were unreachable: ") else {
                self.is_unclear = true;
                continue;
            };
            for place in places.split(',') {
                let region: Hidden<String> = last_part(place.trim()).to_owned().into();
                if !self.named.contains(&region) {
                    self.named.push(region);
                }
            }
        }
    }

    fn regions(self) -> SilentRegions {
        if self.is_unclear {
            return SilentRegions::NeverSaid;
        }
        SilentRegions::Named(self.named)
    }
}

// ---- Cloud SQL

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SqlInstance {
    name: String,
    region: String,
    create_time: Option<String>,
    database_version: Option<String>,
    instance_type: Option<String>,
    state: Option<String>,
    master_instance_name: Option<String>,
    node_count: Option<u32>,
    ip_addresses: Option<Vec<SqlAddress>>,
    server_ca_cert: Option<SqlCertificate>,
    dns_name: Option<String>,
    dns_names: Option<Vec<SqlDnsName>>,
    settings: Option<SqlSettings>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SqlAddress {
    #[serde(rename = "type")]
    kind: Option<String>,
    ip_address: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SqlCertificate {
    cert: Option<String>,
    sha1_fingerprint: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SqlDnsName {
    name: Option<String>,
    dns_scope: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SqlSettings {
    connector_enforcement: Option<String>,
    user_labels: Option<Labels>,
    ip_configuration: Option<SqlIpConfiguration>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SqlIpConfiguration {
    ssl_mode: Option<String>,
    require_ssl: Option<bool>,
    server_ca_mode: Option<String>,
}

async fn cloud_sql(google: &Google, of: &CloudPlace) -> Result<FoundInstances, CloudRefusal> {
    let (account, project) = (Some(&**of.account), Some(&**of.project));
    let answer = google
        .ask("sql instances list", account, project, &[])
        .await?;
    let rows: Vec<SqlInstance> = answer.read()?;
    let mut not_postgres = NotPostgres::default();
    let mut instances = Vec::new();
    for row in rows {
        let product = row.database_version.as_deref().unwrap_or_default();
        if product.starts_with("POSTGRES_") {
            instances.push(sql_instance(row, &of.project));
        } else if product.starts_with("MYSQL_") {
            not_postgres.my_sql += 1;
        } else if product.starts_with("SQLSERVER_") {
            not_postgres.sql_server += 1;
        } else {
            not_postgres.unknown += 1;
        }
    }
    Ok(FoundInstances {
        instances,
        silent: SilentRegions::NeverSaid,
        not_postgres,
    })
}

fn sql_instance(row: SqlInstance, project: &Hidden<String>) -> FoundInstance {
    let settings = row.settings.unwrap_or_default();
    let network = settings.ip_configuration.unwrap_or_default();
    let kind = match row.instance_type.as_deref() {
        Some("CLOUD_SQL_INSTANCE") => InstanceKind::Primary,
        Some("READ_REPLICA_INSTANCE") => InstanceKind::Replica {
            of: some_text(row.master_instance_name.as_deref().map(after_the_project)),
        },
        Some("READ_POOL_INSTANCE") => InstanceKind::ReadPool {
            nodes: row.node_count,
        },
        other => InstanceKind::Other(other.unwrap_or("SQL_INSTANCE_TYPE_UNSPECIFIED").to_owned()),
    };
    let addresses = row.ip_addresses.unwrap_or_default();
    let address = |kind: &str| {
        let mut of_kind = addresses
            .iter()
            .filter(|address| address.kind.as_deref() == Some(kind));
        of_kind.find_map(|address| some_text(address.ip_address.clone()))
    };
    let (private_address, public_address) = (address("PRIVATE"), address("PRIMARY"));
    let only_certificates = match network.ssl_mode.as_deref() {
        Some(mode) => mode == "TRUSTED_CLIENT_CERTIFICATE_REQUIRED",
        // The older setting, which counts only where the newer one is missing.
        None => network.require_ssl == Some(true),
    };
    let admits = if settings.connector_enforcement.as_deref() == Some("REQUIRED") {
        Admission::OnlyConnectors
    } else if only_certificates {
        Admission::OnlyClientCertificates
    } else {
        Admission::Everyone
    };
    let dns_name = some_text(row.dns_name).or_else(|| {
        let names = row.dns_names.into_iter().flatten();
        // The others stand for a whole cluster.
        let mut of_this = names.filter(|name| name.dns_scope.as_deref() == Some("INSTANCE"));
        of_this.find_map(|name| some_text(name.name))
    });
    FoundInstance {
        name: InstanceName::CloudSql {
            project: project.clone(),
            region: row.region.into(),
            instance: row.name.into(),
        },
        id: some_text(row.create_time),
        version: row.database_version.as_deref().and_then(version),
        kind,
        state: state(row.state, "RUNNABLE"),
        private_address,
        public_address,
        certificate: certificate(
            row.server_ca_cert,
            network.server_ca_mode.as_deref(),
            dns_name,
        ),
        admits,
        labels: settings.user_labels.unwrap_or_default().into(),
    }
}

fn certificate(
    given: Option<SqlCertificate>,
    mode: Option<&str>,
    dns_name: Option<Hidden<String>>,
) -> FoundCertificate {
    let Some(given) = given else {
        return FoundCertificate::NotGiven;
    };
    let Some(certificate) = some_text(given.cert) else {
        return FoundCertificate::NotGiven;
    };
    let authority = Authority {
        certificate,
        fingerprint: some_text(given.sha1_fingerprint),
    };
    // "Unspecified" is the first kind, as Google's description of the API says. That nothing at all is the same is only
    // what we make of it: Google leaves such values out. Every other word, also one that is new to us, is a kind that
    // others may share.
    let is_own = matches!(
        mode,
        None | Some("GOOGLE_MANAGED_INTERNAL_CA" | "CA_MODE_UNSPECIFIED")
    );
    if is_own {
        return FoundCertificate::Given(GoogleCertificate::Own { authority });
    }
    // Google writes the dot of the root at the end, and no certificate has it.
    let dns_name = some_text(dns_name.map(|name| name.trim_end_matches('.').to_owned()));
    match dns_name {
        Some(dns_name) => FoundCertificate::Given(GoogleCertificate::Shared {
            authority,
            dns_name,
        }),
        None => FoundCertificate::SharedWithoutName,
    }
}

// ---- Both

fn state(state: Option<String>, running: &str) -> InstanceState {
    match state {
        Some(state) if state == running => InstanceState::Running,
        // For Cloud SQL this is a word of gcloud, which looks into the settings of the instance for it.
        Some(state) if state == "STOPPED" => InstanceState::Stopped,
        state => InstanceState::Other(state.unwrap_or_else(|| "STATE_UNSPECIFIED".into())),
    }
}

/// `POSTGRES_9_6` is `9.6`.
fn version(of: &str) -> Option<String> {
    let parts = of.strip_prefix("POSTGRES_")?.split('_');
    let is_number =
        |part: &&str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let numbers: Vec<&str> = parts.take_while(is_number).collect();
    (!numbers.is_empty()).then(|| numbers.join("."))
}

fn some_text(text: Option<String>) -> Option<Hidden<String>> {
    text.filter(|text| !text.is_empty()).map(Into::into)
}

fn last_part(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// `shop-prod:reports`, and the project can have a colon of its own.
fn after_the_project(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_owned()
}
