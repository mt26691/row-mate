//! What PostgreSQL brings along and may be used without asking. Everything that is not here is not known.

/// Objects with a smaller number were there before anybody could create one. The schema proves nothing: anybody who owns
/// the database can put a function into `pg_catalog`.
pub(super) const FIRST_OF_USERS: u32 = 16384;

/// `json` and `jsonb`.
pub(super) const JSON: [u32; 2] = [114, 3802];
/// `name`, `text`, `bpchar`, `varchar`.
pub(super) const TEXT: [u32; 4] = [19, 25, 1042, 1043];
/// Truth, numbers, times and `uuid`: a piece of JSON that is one of these holds no key.
pub(super) const SIMPLE: [u32; 14] = [
    16, 20, 21, 23, 700, 701, 1700, 1082, 1083, 1114, 1184, 1186, 1266, 2950,
];

/// Extensions that somebody has read. Their functions count as known unless they are volatile.
pub(super) const EXTENSIONS: [&str; 2] = ["citext", "pg_trgm"];

/// The stable and volatile functions that only read, as `regprocedure` writes them. An immutable one of PostgreSQL itself
/// needs no entry, as long as it does not take the inner form of a type, which makes it run code that an argument names.
///
/// Only what the statements in `knowledge/proof/` need, until somebody has read all of them (T503). "Stable" proves
/// nothing: a stable function can run any statement that it is given.
pub(super) const FUNCTIONS: [&str; 24] = [
    "current_setting(text)", // and only for a parameter in `SETTINGS`
    "date(timestamp with time zone)",
    "date_trunc(text,timestamp with time zone)",
    "gen_random_uuid()",
    "generate_series(timestamp with time zone,timestamp with time zone,interval)",
    "json_agg_strict(anyelement)",
    "json_object_agg(\"any\",\"any\")",
    "json_to_recordset(json)",
    "jsonb_agg(anyelement)",
    "jsonb_build_object(\"any\")",
    "jsonb_to_record(jsonb)",
    "now()",
    "pg_column_size(\"any\")",
    "pg_is_in_recovery()",
    "pg_last_xact_replay_timestamp()",
    "pg_total_relation_size(regclass)",
    "pg_typeof(\"any\")",
    "row_to_json(record)",
    "system(internal)", // for TABLESAMPLE, which is the only way to call it
    "timestamptz_mi_interval(timestamp with time zone,interval)",
    "timestamptz_pl_interval(timestamp with time zone,interval)",
    "to_char(timestamp with time zone,text)",
    "to_json(anyelement)",
    "version()",
];

pub(super) fn is_function_allowed(signature: &str) -> bool {
    FUNCTIONS.contains(&signature)
}

/// Parameters of the server that say nothing about anybody. Never one with a dot: applications keep secrets there.
const SETTINGS: [&str; 13] = [
    "client_encoding",
    "datestyle",
    "default_transaction_read_only",
    "lock_timeout",
    "max_connections",
    "search_path",
    "server_encoding",
    "server_version",
    "server_version_num",
    "statement_timeout",
    "timezone",
    "transaction_isolation",
    "work_mem",
];

/// The server does not care about the case either.
pub(super) fn is_setting_allowed(name: &str) -> bool {
    SETTINGS
        .iter()
        .any(|known| known.eq_ignore_ascii_case(name))
}

/// The server's own tables and views that may be read, with the columns that hold statements, definitions or values of
/// somebody and therefore count as masked. They are judged by this list, and nobody looks into the views.
const CATALOG: &[(&str, &[&str])] = &[
    ("pg_am", &[]),
    (
        "pg_attribute",
        &["attfdwoptions", "attmissingval", "attoptions"],
    ),
    ("pg_available_extensions", &[]),
    ("pg_cast", &[]),
    ("pg_class", &["reloptions", "relpartbound"]),
    ("pg_collation", &[]),
    ("pg_constraint", &["conbin"]),
    ("pg_database", &[]),
    ("pg_depend", &[]),
    ("pg_description", &[]),
    ("pg_enum", &[]),
    ("pg_extension", &[]),
    ("pg_index", &["indexprs", "indpred"]),
    ("pg_indexes", &["indexdef"]),
    ("pg_inherits", &[]),
    ("pg_locks", &[]),
    ("pg_matviews", &["definition"]),
    ("pg_namespace", &[]),
    ("pg_operator", &[]),
    ("pg_partitioned_table", &["partexprs"]),
    ("pg_policies", &["qual", "with_check"]),
    ("pg_policy", &["polqual", "polwithcheck"]),
    (
        "pg_proc",
        &[
            "probin",
            "proargdefaults",
            "proconfig",
            "prosqlbody",
            "prosrc",
        ],
    ),
    ("pg_range", &[]),
    ("pg_roles", &["rolconfig", "rolpassword"]),
    ("pg_sequence", &[]),
    ("pg_sequences", &[]),
    ("pg_stat_activity", &["query"]),
    ("pg_stat_archiver", &[]),
    ("pg_stat_bgwriter", &[]),
    ("pg_stat_checkpointer", &[]),
    ("pg_stat_database", &[]),
    ("pg_stat_database_conflicts", &[]),
    ("pg_stat_io", &[]),
    ("pg_stat_progress_analyze", &[]),
    ("pg_stat_progress_cluster", &[]),
    ("pg_stat_progress_copy", &[]),
    ("pg_stat_progress_create_index", &[]),
    ("pg_stat_progress_vacuum", &[]),
    ("pg_stat_replication", &["application_name"]),
    ("pg_stat_replication_slots", &[]),
    ("pg_stat_slru", &[]),
    ("pg_stat_wal", &[]),
    ("pg_tables", &[]),
    ("pg_tablespace", &[]),
    ("pg_timezone_names", &[]),
    ("pg_trigger", &["tgargs", "tgqual"]),
    ("pg_type", &["typdefault", "typdefaultbin"]),
    ("pg_views", &["definition"]),
];

/// The same for `information_schema`.
const INFORMATION: &[(&str, &[&str])] = &[
    ("applicable_roles", &[]),
    ("check_constraints", &["check_clause"]),
    ("column_privileges", &[]),
    ("columns", &["column_default", "generation_expression"]),
    ("constraint_column_usage", &[]),
    ("constraint_table_usage", &[]),
    ("domains", &["domain_default"]),
    ("element_types", &[]),
    ("enabled_roles", &[]),
    ("information_schema_catalog_name", &[]),
    ("key_column_usage", &[]),
    ("parameters", &["parameter_default"]),
    ("referential_constraints", &[]),
    ("role_table_grants", &[]),
    ("routines", &["routine_definition"]),
    ("schemata", &[]),
    ("sequences", &[]),
    ("table_constraints", &[]),
    ("table_privileges", &[]),
    ("tables", &[]),
    ("triggers", &["action_condition", "action_statement"]),
    ("view_column_usage", &[]),
    ("view_table_usage", &[]),
    ("views", &["view_definition"]),
];

/// The masked columns of a table or view of the server itself, and `None` if it may not be read.
pub(super) fn masked_in_catalog(schema: &str, name: &str) -> Option<&'static [&'static str]> {
    let list = match schema {
        "pg_catalog" => CATALOG,
        "information_schema" => INFORMATION,
        _ => return None,
    };
    match list.iter().find(|(known, _)| *known == name) {
        Some((_, masked)) => Some(masked),
        None if schema == "pg_catalog" && counts_use(name) => Some(&[]),
        None => None,
    }
}

/// `pg_stat_user_tables`, `pg_statio_all_indexes` and the like: how often something was read.
fn counts_use(name: &str) -> bool {
    let name = name
        .strip_prefix("pg_statio_")
        .or_else(|| name.strip_prefix("pg_stat_"));
    let Some((whose, what)) = name.and_then(|name| name.split_once('_')) else {
        return false;
    };
    ["all", "user", "sys"].contains(&whose) && ["tables", "indexes", "sequences"].contains(&what)
}

/// What a built-in function makes of a JSON value that can hold masked keys. Every function that is not here counts as
/// reading all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OfJson {
    /// Looks at the keys that it is given.
    ByKey,
    /// Hands on the value, or a part of it, and looks at no key.
    Whole,
    /// Says nothing about the values.
    Nothing,
    /// Whether two texts are the same. Whoever asks has to know the value already.
    Equal,
    /// Turns a text into something simple.
    Simple,
}

pub(super) fn of_json(function: &str) -> Option<OfJson> {
    let of_both = function
        .strip_prefix("jsonb_")
        .or_else(|| function.strip_prefix("json_"));
    let by_key = [
        "contained",
        "contains",
        "delete",
        "exists",
        "exists_all",
        "exists_any",
        "extract_path",
        "extract_path_text",
        "object_field",
        "object_field_text",
    ];
    let whole = [
        "agg",
        "array_element",
        "array_element_text",
        "array_elements",
        "array_elements_text",
        "build_array",
        "build_object",
        "concat",
        "object_agg",
        "pretty",
        "strip_nulls",
    ];
    let nothing = ["array_length", "object_keys", "typeof"];
    match function {
        "texteq" | "textne" => Some(OfJson::Equal),
        "bool" | "numeric" | "int2" | "int4" | "int8" | "float4" | "float8" => Some(OfJson::Simple),
        "to_json" | "to_jsonb" | "row_to_json" | "array_to_json" | "array_agg" => {
            Some(OfJson::Whole)
        }
        "count" => Some(OfJson::Nothing),
        _ => {
            let function = of_both?;
            if by_key.contains(&function) {
                Some(OfJson::ByKey)
            } else if whole.contains(&function) {
                Some(OfJson::Whole)
            } else if nothing.contains(&function) {
                Some(OfJson::Nothing)
            } else {
                None
            }
        }
    }
}
