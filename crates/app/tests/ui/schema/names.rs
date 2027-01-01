//! Names are whatever somebody once wrote between two quotes.

use super::*;

const LONG: &str = "a_name_of_sixty_three_bytes_is_as_long_as_postgres_allows_it_xx";

#[gpui_kit::test]
fn every_name_opens_its_own_table_and_is_copied_as_it_can_be_written(cx: &mut TestAppContext) {
    assert_eq!(LONG.len(), 63);
    let names = [
        "Order Items",
        "a\"b",
        "a/b",
        "a%2Fb",
        "line\nbreak",
        "đơn_hàng",
        LONG,
    ];
    let given = Given::new().source("orders-dev");
    let schema = Schema {
        name: "Kho hàng".into(),
        relations: relations(names.iter().map(|name| table("Kho hàng", name, &[]))),
        functions: Ok(Vec::new()),
        types: Ok(Vec::new()),
    };
    given
        .connector
        .set_catalog(schema_list(std::slice::from_ref(&schema)), vec![schema]);
    let opened = given.open(cx);
    click(&opened, arrow("1"), cx);
    click(&opened, arrow("1/Kho hàng"), cx);
    let all = rows(&opened, cx);
    assert_eq!(all.len(), 2 + names.len());
    for (at, name) in names.iter().enumerate() {
        let path = name.replace('%', "%25").replace('/', "%2F");
        let path = format!("1/Kho hàng/table/{path}");
        click(&opened, ElementId::Name(path.into()), cx);
        press(&opened, &["ctrl-c"], cx);
        let quoted = copied(cx).unwrap();
        assert!(quoted.starts_with("\"Kho hàng\"."), "{quoted}");
        assert!(quoted.contains(&name.replace('"', "\"\"")), "{quoted}");
        press(&opened, &["enter"], cx);
        assert_eq!(
            opened.connector.statements().get(at),
            Some(&format!("SELECT * FROM {quoted}"))
        );
    }
    let broken = all.iter().find(|row| row.contains("line")).unwrap();
    assert!(!broken.contains('\n'), "a row is one line: {broken:?}");
}
