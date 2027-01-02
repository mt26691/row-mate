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
            fields: Vec::new(),
        });
    let relation = RelationRef {
        number: None,
        schema: Some(schema.into()),
        name: name.into(),
    };
    Relation {
        columns: Some(columns.collect()),
        ..Relation::new(relation, RelationKind::Table)
    }
}

/// The same relation as a server lists it that tells the rest only table by table.
pub fn listed(relation: &Relation) -> Relation {
    Relation {
        partition_column: relation.partition_column.clone(),
        clustering: relation.clustering.clone(),
        days: relation.days.clone(),
        extension: relation.extension.clone(),
        ..Relation::new(relation.relation.clone(), relation.kind)
    }
}

/// All of these schemas, open, with the first one as the path.
pub fn schema_list(schemas: &[Schema]) -> SchemaList {
    let info = |schema: &Schema| {
        let tables = schema.relations.iter().filter(|one| {
            matches!(one.kind, RelationKind::Table | RelationKind::ForeignTable)
                && one.extension.is_none()
        });
        SchemaInfo {
            name: schema.name.clone(),
            is_system: false,
            tables: Some(tables.count() as u64),
            comment: None,
            no_access: None,
        }
    };
    SchemaList {
        schemas: schemas.iter().map(info).collect(),
        path: schemas.iter().take(1).map(|one| one.name.clone()).collect(),
    }
}
