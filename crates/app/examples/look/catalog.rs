//! What every server of the example contains: the schemas that the mockups of the tree show. All of it is invented.

use std::{sync::Arc, time::Duration};
use tandem_core::{DatabaseCause, DatabaseError, RelationRef};
use tandem_runtime::{
    CatalogScope, Function, Index, Key, KeyKind, KeyPart, NoAccess, Partition, Partitions,
    Relation, RelationKind, Schema, SchemaInfo, TypeKind, UserType,
};
use tandem_testkit::{FakeConnector, database_error, schema_list, script, table};

const BILLING: [&str; 12] = [
    "credit_notes",
    "fee_rules",
    "invoices",
    "ledger_accounts",
    "ledger_entries",
    "payout_batches",
    "payout_distribution",
    "payouts",
    "settlement_lines",
    "settlements",
    "tax_rates",
    "vouchers",
];

/// What a statement about `customers` gives.
pub const CUSTOMERS: [(&str, &str); 8] = [
    ("id", "int8"),
    ("full_name", "text"),
    ("email", "text"),
    ("phone", "text"),
    ("city", "text"),
    ("created_at", "timestamptz"),
    ("email_domain", "text"),
    ("settings", "jsonb"),
];

/// - `many-tables`: `public` has 5,000, and they come slowly.
/// - `no-tables`: there is only an empty `public`.
/// - `no-billing`, `no-functions`: what could not be read.
/// - `slow-schema`: no schema comes before half a minute.
/// - `columns-later`: the schemas tell only the names of their tables, as BigQuery does.
pub fn give(connector: &FakeConnector, asked: &impl Fn(&str) -> bool) -> Vec<Schema> {
    let of = |name: &str| CatalogScope::Schema(name.into());
    if asked("columns-later") {
        connector.tell_columns_later();
    }
    if asked("no-tables") {
        let public = Schema::new("public");
        let list = schema_list(std::slice::from_ref(&public));
        connector.set_catalog(list, vec![public]);
        return Vec::new();
    }
    let many = asked("many-tables");
    let mut billing = schema("billing", tables("billing", &BILLING));
    if asked("no-functions") {
        billing.functions = Err(DatabaseError {
            cause: Some(DatabaseCause::MissingPrivilege),
            ..database_error("42501", "permission denied for table pg_proc")
        }
        .into());
    }
    let system = [information_schema(), pg_catalog()];
    let all = vec![billing, public(many), reporting()].into_iter();
    let mut all: Vec<_> = all.chain(system).collect();
    let relations = all.iter_mut().flat_map(|schema| &mut schema.relations);
    for (number, relation) in (16_400..).zip(relations) {
        Arc::make_mut(relation).relation.number = Some(number);
    }
    let mut list = schema_list(&all);
    for schema in &mut list.schemas {
        schema.is_system = ["information_schema", "pg_catalog"].contains(&&*schema.name);
    }
    list.schemas.push(SchemaInfo {
        name: "pg_toast".into(),
        is_system: true,
        tables: Some(38),
        comment: None,
        no_access: None,
    });
    for name in ["audit", "payroll"] {
        list.schemas.push(SchemaInfo {
            name: name.into(),
            is_system: false,
            tables: Some(7),
            comment: None,
            no_access: Some(NoAccess {
                role: "linh_ro".to_owned().into(),
                owner: "checkout_owner".to_owned().into(),
                remedy: format!("GRANT USAGE ON SCHEMA {name} TO linh_ro;").into(),
            }),
        });
    }
    list.schemas.sort_by(|one, other| one.name.cmp(&other.name));
    list.path = vec!["public".into()];
    connector.set_catalog(list, all.clone());
    if many {
        let pause = Duration::from_millis(500);
        let slowly = (0..10).fold(script(), |script, _| script.rows(400).wait(pause));
        connector.on_catalog(of("public"), slowly);
    }
    if asked("slow-schema") {
        for name in ["billing", "public", "reporting"] {
            connector.on_catalog(of(name), script().wait(Duration::from_secs(30)));
        }
    }
    if asked("no-billing") {
        let text = "canceling statement due to statement timeout";
        let error = DatabaseError {
            cause: Some(DatabaseCause::TimeLimit {
                after: Some(Duration::from_secs(30)),
            }),
            ..database_error("57014", text)
        };
        connector.on_catalog(of("billing"), script().fail(error));
    }
    all
}

fn schema(name: &str, relations: Vec<Relation>) -> Schema {
    let mut relations: Vec<_> = relations.into_iter().map(Arc::new).collect();
    relations.sort_by(|one, other| one.relation.name.cmp(&other.relation.name));
    Schema {
        relations,
        ..Schema::new(name)
    }
}

fn named(schema: &str, name: &str) -> RelationRef {
    RelationRef {
        number: None,
        schema: Some(schema.into()),
        name: name.into(),
    }
}

fn tables(schema: &str, names: &[&str]) -> Vec<Relation> {
    let sizes = [940_000, 3_100, 31_000_000, 640, 18_000, 77_000];
    let sizes = sizes.into_iter().cycle();
    let one = |(name, rows): (&&str, u64)| Relation {
        rows: Some(rows),
        ..table(
            schema,
            name,
            &[("id", "int8"), ("created_at", "timestamptz")],
        )
    };
    names.iter().zip(sizes).map(one).collect()
}

fn view(schema: &str, name: &str, kind: RelationKind) -> Relation {
    Relation {
        kind,
        ..table(schema, name, &[("id", "int8"), ("since", "interval")])
    }
}

fn function(name: &str, arguments: &str, extension: Option<&str>) -> Function {
    Function {
        name: name.into(),
        arguments: arguments.into(),
        returns: Some("void".into()),
        comment: None,
        extension: extension.map(Into::into),
    }
}

fn a_type(name: &str, kind: TypeKind, extension: Option<&str>) -> UserType {
    UserType {
        name: name.into(),
        kind,
        comment: None,
        extension: extension.map(Into::into),
    }
}

fn public(many: bool) -> Schema {
    const NAMES: [(&str, u64); 12] = [
        ("account_notes", 88_000),
        ("payment_audit_2019", 33_000_000),
        ("payment_audit_2020", 38_000_000),
        ("payment_audit_2021", 41_000_000),
        ("payment_audit_2022", 44_000_000),
        ("payment_methods", 640),
        ("payment_provider_callback_attempts", 19_000_000),
        ("payment_provider_callback_errors", 2_300_000),
        ("payments", 8_600_000),
        ("refunds", 212_000),
        ("đơn hoàn", 3_100),
        ("Đối soát", 77_000),
    ];
    let with = |name: &str, rows, columns: &[(&str, &str)]| Relation {
        rows: Some(rows),
        ..table("public", name, columns)
    };
    let id = ("id", "int8");
    let mut all = vec![
        orders(),
        attempts(),
        with("customers", 1_200_000, &CUSTOMERS),
        with("address_book", 1_100_000, &[id, ("reach_at", "text")]),
        with(
            "webhook_events",
            19_000_000,
            &[id, ("body", "provider_payload")],
        ),
        Relation {
            kind: RelationKind::View,
            rows: None,
            ..with(
                "customer_contact",
                0,
                &[
                    ("customer_id", "int8"),
                    ("mail", "text"),
                    ("reach_at", "text"),
                ],
            )
        },
        Relation {
            kind: RelationKind::MaterializedView,
            ..with(
                "customers_by_city",
                640,
                &[("city", "text"), ("first_contact", "text")],
            )
        },
    ];
    for (name, rows) in NAMES {
        all.extend(tables("public", &[name]).into_iter().map(|one| Relation {
            rows: Some(rows),
            ..one
        }));
    }
    let more = if many { 5_000 } else { 41 } - all.len();
    for at in 0..more {
        all.extend(tables("public", &[&format!("warehouse_{at:04}")]));
    }
    for (name, kind) in [
        ("captures_per_day", RelationKind::MaterializedView),
        ("open_orders", RelationKind::View),
        ("stuck_captures", RelationKind::View),
    ] {
        all.push(view("public", name, kind));
    }
    for (name, kind) in [
        ("geography_columns", RelationKind::View),
        ("geometry_columns", RelationKind::View),
        ("spatial_ref_sys", RelationKind::Table),
    ] {
        all.push(Relation {
            extension: Some("postgis".into()),
            rows: (kind == RelationKind::Table).then_some(8_500),
            ..view("public", name, kind)
        });
    }
    let own = [
        "cancel_order",
        "close_batch",
        "find_duplicates",
        "mark_payment_failed",
        "mark_refunded",
        "nearest_district",
        "next_working_day",
        "payout_due_on",
        "recount_orders",
        "show_stuck_orders",
        "split_batch",
        "touch",
    ];
    let own = own.map(|name| function(name, "order_id bigint, reason text", None));
    let similar = ["show_limit", "show_trgm", "similarity_dist"].map(str::to_owned);
    let similar = similar
        .into_iter()
        .chain((3..29).map(|at| format!("gtrgm_{at:02}")));
    let similar = similar.map(|name| function(&name, "text, text", Some("pg_trgm")));
    let places = [
        ("addgeometrycolumn", "varchar, varchar, varchar, int4"),
        ("box", "box3d"),
        ("box", "geometry"),
        ("box2d", "box3d"),
    ];
    let places = places.map(|(name, takes)| function(name, takes, Some("postgis")));
    let more = (4..770).map(|at| function(&format!("st_{at:03}"), "geometry", Some("postgis")));
    let functions = own.into_iter().chain(similar).chain(places).chain(more);
    let mut functions: Vec<_> = functions.collect();
    functions.sort_by(|one, other| one.name.cmp(&other.name));
    let types = [
        ("amount", TypeKind::Domain, None),
        ("order_state", TypeKind::Enum, None),
        ("payment_status", TypeKind::Enum, None),
        ("pickup_window", TypeKind::Range, None),
        ("gtrgm", TypeKind::Base, Some("pg_trgm")),
        ("trgm_pair", TypeKind::Composite, Some("pg_trgm")),
    ];
    let types = types.map(|(name, kind, of)| a_type(name, kind, of));
    let shapes = (0..9).map(|at| a_type(&format!("shape_{at}"), TypeKind::Base, Some("postgis")));
    Schema {
        functions: Ok(functions),
        types: Ok(types.into_iter().chain(shapes).collect()),
        ..schema("public", all)
    }
}

fn reporting() -> Schema {
    let views = (1..10).map(|at| view("reporting", &format!("month_{at}"), RelationKind::View));
    Schema {
        functions: Ok(vec![
            function("refresh_all", "", None),
            function("refresh_one", "name text", None),
        ]),
        ..schema("reporting", views.collect())
    }
}

/// As the tree shows them in the mockups. The numbers are about those of a small database.
fn pg_catalog() -> Schema {
    const TABLES: [(&str, u64); 14] = [
        ("pg_aggregate", 157),
        ("pg_am", 7),
        ("pg_amop", 945),
        ("pg_amproc", 696),
        ("pg_attrdef", 0),
        ("pg_attribute", 3_100),
        ("pg_auth_members", 3),
        ("pg_class", 415),
        ("pg_constraint", 112),
        ("pg_database", 4),
        ("pg_index", 164),
        ("pg_namespace", 5),
        ("pg_proc", 3_380),
        ("pg_type", 620),
    ];
    const ACTIVITY: [(&str, &str); 8] = [
        ("datid", "oid"),
        ("datname", "name"),
        ("pid", "int4"),
        ("leader_pid", "int4"),
        ("usesysid", "oid"),
        ("usename", "name"),
        ("application_name", "text"),
        ("client_addr", "inet"),
    ];
    let tables = TABLES.map(|(name, rows)| Relation {
        rows: (rows > 0).then_some(rows),
        ..table("pg_catalog", name, &[("oid", "oid")])
    });
    let views = ["pg_locks", "pg_settings", "pg_stat_all_indexes", "pg_views"];
    let views = views.map(|name| view("pg_catalog", name, RelationKind::View));
    let activity = Relation {
        kind: RelationKind::View,
        ..table("pg_catalog", "pg_stat_activity", &ACTIVITY)
    };
    let all = tables.into_iter().chain(views).chain([activity]);
    Schema {
        functions: Ok(vec![
            function("lower", "text", None),
            function("pg_sleep", "float8", None),
            function("record_out", "record", None),
        ]),
        types: Ok(vec![a_type("int8", TypeKind::Base, None)]),
        ..schema("pg_catalog", all.collect())
    }
}

fn information_schema() -> Schema {
    let views = ["check", "domain", "referential", "table"].map(|of| {
        let name = format!("{of}_constraints");
        view("information_schema", &name, RelationKind::View)
    });
    let tables = ["sql_features", "sql_implementation_info", "sql_parts"];
    let tables = tables.map(|name| table("information_schema", name, &[("feature_id", "text")]));
    schema(
        "information_schema",
        tables.into_iter().chain(views).collect(),
    )
}

fn index(name: &str, column: &str, condition: Option<&str>) -> Index {
    Index {
        name: name.into(),
        parts: vec![KeyPart::Column(column.into())],
        unique: false,
        method: "btree".into(),
        condition: condition.map(|condition| condition.to_owned().into()),
        valid: true,
    }
}

fn primary(name: &str, columns: &[&str]) -> Key {
    Key {
        name: name.into(),
        columns: columns.iter().map(|&column| column.into()).collect(),
        kind: KeyKind::Primary,
    }
}

fn partition(name: String, bound: String, rows: u64) -> Partition {
    Partition {
        relation: named("public", &name),
        bound: bound.into(),
        rows: Some(rows),
        partitions: None,
    }
}

fn orders() -> Relation {
    let months = (0..24_u16).map(|at| {
        let (year, month) = (2026 + at / 12, at % 12 + 1);
        let bound = format!("FOR VALUES FROM ('{year}-{month:02}-01') TO (…)");
        partition(
            format!("orders_{year}_{month:02}"),
            bound,
            388_000 - u64::from(at) * 9_000,
        )
    });
    Relation {
        rows: Some(8_400_000),
        keys: vec![primary("orders_pkey", &["id", "created_at"])],
        indexes: vec![
            index("orders_by_customer", "customer_id", None),
            index("orders_open", "created_at", Some("status = 'open'")),
            index("orders_by_provider_ref", "provider_ref", None),
            index("orders_by_day", "created_at", None),
        ],
        partitions: Some(Partitions {
            by: vec![KeyPart::Column("created_at".into())],
            all: months.collect(),
        }),
        ..table(
            "public",
            "orders",
            &[("id", "int8"), ("created_at", "timestamptz")],
        )
    }
}

fn attempts() -> Relation {
    let days = (0..400).map(|at| {
        let bound = format!("FOR VALUES IN ({at})");
        partition(format!("payment_attempts_{at:03}"), bound, 28_000)
    });
    Relation {
        rows: Some(11_300_000),
        keys: vec![
            primary("payment_attempts_pkey", &["id"]),
            Key {
                name: "payment_attempts_payment_fk".into(),
                columns: vec!["payment_id".into()],
                kind: KeyKind::Foreign {
                    to: named("public", "payments"),
                    columns: vec!["id".into()],
                },
            },
        ],
        indexes: vec![index("payment_attempts_by_day", "created_at", None)],
        partitions: Some(Partitions {
            by: vec![KeyPart::Column("shard".into())],
            all: days.collect(),
        }),
        ..table(
            "public",
            "payment_attempts",
            &[
                ("id", "int8"),
                ("payment_id", "int8"),
                ("created_at", "timestamptz"),
            ],
        )
    }
}
