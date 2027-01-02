//! What PostgreSQL brings along and may be used without asking. Everything that is not here is not known.

/// Objects with a smaller number were there before anybody could create one. The schema proves nothing: anybody who owns
/// the database can put a function into `pg_catalog`.
pub(super) const FIRST_OF_USERS: u32 = 16384;

/// `json` and `jsonb`.
pub(super) const JSON: [u32; 2] = [114, 3802];
pub(super) const NAME: u32 = 19;
const BPCHAR: u32 = 1042;
/// `name`, `text`, `bpchar`, `varchar`.
pub(super) const TEXT: [u32; 4] = [NAME, 25, BPCHAR, 1043];
/// Truth, numbers, times, `uuid` and the addresses of networks: none of them can hold an object.
pub(super) const SIMPLE: [u32; 20] = [
    16, 20, 21, 23, 26, 700, 701, 790, 1700, 1082, 1083, 1114, 1184, 1186, 1266, 2950, 650, 774,
    829, 869,
];

/// A cast to one of these leaves the keys in a JSON value where they can be found again. `name` cuts them, and an array or
/// a row writes them in another way.
pub(super) fn keeps_keys(of_type: u32) -> bool {
    JSON.contains(&of_type) || TEXT.contains(&of_type) && ![NAME, BPCHAR].contains(&of_type)
}

/// The same for where the value comes from. Every `bpchar` was made by a cast that has read its keys already.
pub(super) fn writes_keys(of_type: u32) -> bool {
    keeps_keys(of_type) || of_type == BPCHAR
}

/// The functions of extensions that somebody has read, as `name(type,type)`. Volatile ones are left out.
///
/// The extension alone proves nothing: whoever owns the database can add a function of his own to it. But only a superuser
/// can create one in C, or one that is a part of the server. The same holds for base types and for the order of a type,
/// so for these it is enough that they belong to one of these extensions.
pub(super) const EXTENSIONS: [(&str, &[&str]); 2] = [
    (
        "citext",
        &[
            "citext(bool)",
            "citext(bpchar)",
            "citext(inet)",
            "citext_cmp(citext,citext)",
            "citext_eq(citext,citext)",
            "citext_ge(citext,citext)",
            "citext_gt(citext,citext)",
            "citext_hash(citext)",
            "citext_hash_extended(citext,int8)",
            "citext_larger(citext,citext)",
            "citext_le(citext,citext)",
            "citext_lt(citext,citext)",
            "citext_ne(citext,citext)",
            "citext_pattern_cmp(citext,citext)",
            "citext_pattern_ge(citext,citext)",
            "citext_pattern_gt(citext,citext)",
            "citext_pattern_le(citext,citext)",
            "citext_pattern_lt(citext,citext)",
            "citext_smaller(citext,citext)",
            "max(citext)",
            "min(citext)",
            "texticlike(citext,citext)",
            "texticlike(citext,text)",
            "texticnlike(citext,citext)",
            "texticnlike(citext,text)",
            "texticregexeq(citext,citext)",
            "texticregexeq(citext,text)",
            "texticregexne(citext,citext)",
            "texticregexne(citext,text)",
        ],
    ),
    (
        "pg_trgm",
        &[
            "show_limit()",
            "show_trgm(text)",
            "similarity(text,text)",
            "similarity_dist(text,text)",
            "similarity_op(text,text)",
            "strict_word_similarity(text,text)",
            "strict_word_similarity_commutator_op(text,text)",
            "strict_word_similarity_dist_commutator_op(text,text)",
            "strict_word_similarity_dist_op(text,text)",
            "strict_word_similarity_op(text,text)",
            "word_similarity(text,text)",
            "word_similarity_commutator_op(text,text)",
            "word_similarity_dist_commutator_op(text,text)",
            "word_similarity_dist_op(text,text)",
            "word_similarity_op(text,text)",
        ],
    ),
];

/// The stable and volatile functions that only read, as `regprocedure` writes them. For an immutable one of PostgreSQL
/// itself see [`is_immutable_allowed`].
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

/// Immutable functions that take the number of an object and look at nothing but that number.
///
/// With such an argument, "immutable and a part of the server" is not enough: whatever stands behind the number can have
/// code of its own. `satisfies_hash_partition` calls the operator class of a partition key, which can be written in
/// PL/pgSQL, and `pg_indexam_progress_phasename` the access method. Names and texts are another matter: of the immutable
/// functions of 15 to 19, none finds an object by one.
pub(super) const BY_NUMBER: [&str; 25] = [
    "btoidcmp(oid,oid)",
    "btoidvectorcmp(oidvector,oidvector)",
    "hashoid(oid)",
    "hashoidextended(oid,bigint)",
    "hashoidvector(oidvector)",
    "hashoidvectorextended(oidvector,bigint)",
    "int8(oid)",
    "max(oid)",
    "min(oid)",
    "nameconcatoid(name,oid)",
    "oid8(oid)",
    "oideq(oid,oid)",
    "oidge(oid,oid)",
    "oidgt(oid,oid)",
    "oidlarger(oid,oid)",
    "oidle(oid,oid)",
    "oidlt(oid,oid)",
    "oidne(oid,oid)",
    "oidsmaller(oid,oid)",
    "oidvectoreq(oidvector,oidvector)",
    "oidvectorge(oidvector,oidvector)",
    "oidvectorgt(oidvector,oidvector)",
    "oidvectorle(oidvector,oidvector)",
    "oidvectorlt(oidvector,oidvector)",
    "oidvectorne(oidvector,oidvector)",
];

/// Immutable functions that run the parser and the dictionaries of a search configuration. Anybody can change one, also
/// those that PostgreSQL brings along, but only a superuser can bring new code for it.
pub(super) const SEARCH: [&str; 11] = [
    "json_to_tsvector",
    "jsonb_to_tsvector",
    "phraseto_tsquery",
    "plainto_tsquery",
    "to_tsquery",
    "to_tsvector",
    "ts_headline",
    "ts_lexize",
    "ts_parse",
    "ts_token_type",
    "websearch_to_tsquery",
];

/// Whether an immutable function of the server itself may be called. It must not take the inner form of a type.
/// `has_own_search` says that somebody has brought code for searching in texts.
pub(super) fn is_immutable_allowed(signature: &str, has_own_search: bool) -> bool {
    let (name, arguments) = signature.split_once('(').unwrap_or((signature, ""));
    if SEARCH.contains(&name) {
        return !has_own_search;
    }
    let mut arguments = arguments.trim_end_matches(')').split(',');
    // `regclass`, `regproc` and the like are numbers too.
    let is_number = |of_type: &str| of_type.starts_with("oid") || of_type.starts_with("reg");
    !arguments.any(is_number) || BY_NUMBER.contains(&signature)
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
///
/// Every other column counts as written by whoever sends the statement: names, comments, and what a session says of
/// itself, such as `pg_stat_activity.application_name`, for which nobody has to approve anything.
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
    Piece,
    /// Puts values together, and looks at no key.
    Whole,
    /// Says nothing about the values.
    Nothing,
    /// Whether two texts are the same.
    Equal,
    /// Turns a text into something simple.
    Simple,
}

/// Whether it takes out what stands behind a key, or behind one key after the other, and nothing else.
pub(super) fn reads_by_key(function: &str, as_text: bool) -> bool {
    let of_both = function
        .strip_prefix("jsonb_")
        .or_else(|| function.strip_prefix("json_"));
    let names = if as_text {
        ["object_field_text", "extract_path_text"]
    } else {
        ["object_field", "extract_path"]
    };
    of_both.is_some_and(|function| names.contains(&function))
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
    let piece = [
        "array_element",
        "array_element_text",
        "array_elements",
        "array_elements_text",
        "concat",
        "pretty",
        "strip_nulls",
    ];
    let whole = ["agg", "build_array", "build_object", "object_agg"];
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
            } else if piece.contains(&function) {
                Some(OfJson::Piece)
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
