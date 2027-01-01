//! Catalogs are large. These make the usual ones, and a test changes what it is about.

use tandem_connector_api::{
    Column, Relation, RelationKind, RelationRef, Schema, SchemaInfo, SchemaList,
};

/// A table with these columns, each a name and a type. They allow NULL, and nothing else is known about them.
pub fn table(schema: &str, name: &str, columns: &[(&str, &str)]) -> Relation {
    let columns = (1..)
        .zip(columns)
        .map(|(number, (name, type_name))| Column {
            number: Some(number),
            name: (*name).into(),
            type_name: (*type_name).into(),
            nullable: true,
            default: None,
            comment: None,
        });
    Relation {
        relation: RelationRef {
            number: None,
            schema: Some(schema.into()),
            name: name.into(),
        },
        kind: RelationKind::Table,
        rows: None,
        comment: None,
        columns: columns.collect(),
        keys: Vec::new(),
        indexes: Vec::new(),
        partitions: None,
        extension: None,
    }
}

/// All of these schemas, open, with the first one as the path.
pub fn schema_list(schemas: &[Schema]) -> SchemaList {
    let info = |schema: &Schema| {
        let is_table =
            |kind: RelationKind| matches!(kind, RelationKind::Table | RelationKind::ForeignTable);
        let tables = schema.relations.iter().filter(|one| is_table(one.kind));
        SchemaInfo {
            name: schema.name.clone(),
            is_system: false,
            tables: tables.count() as u64,
            comment: None,
            no_access: None,
        }
    };
    SchemaList {
        schemas: schemas.iter().map(info).collect(),
        path: schemas.iter().take(1).map(|one| one.name.clone()).collect(),
    }
}
