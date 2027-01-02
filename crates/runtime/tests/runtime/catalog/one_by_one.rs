//! A server that tells the names of its tables at once, and what is in them one by one. BigQuery is like that.

use super::*;

fn one(schema: &str, name: &str) -> CatalogScope {
    CatalogScope::Relation {
        schema: schema.into(),
        name: name.into(),
    }
}

fn orders() -> CatalogScope {
    one("public", "orders")
}

/// As [`shop`].
fn lazy_shop() -> FakeConnector {
    let fake = shop();
    fake.tell_columns_later();
    fake
}

/// With the schemas read, and then these tables of `public`.
async fn opened_tables(fake: &FakeConnector, schemas: &[&str], names: &[&str]) -> App {
    let mut app = opened(fake, schemas).await;
    for name in names {
        app.open(one("public", name));
    }
    let view = settle(&mut app).await;
    for name in names {
        assert_eq!(columns(&view, "public", name), Some(vec!["id".into()]));
    }
    app
}

/// `None` if nobody knows them.
fn columns(view: &CatalogView, schema: &str, name: &str) -> Option<Vec<String>> {
    let known = view.relation(schema, name)?.known.as_ref()?;
    let columns = known.content.columns.as_ref()?;
    Some(columns.iter().map(|one| one.name.clone()).collect())
}

/// Those that are known or were asked for, as `schema.name`.
fn all(view: &CatalogView) -> Vec<String> {
    let of = |(schema, name): (&String, &String)| format!("{schema}.{name}");
    let schemas = view.relations.iter();
    let names = schemas.flat_map(|(schema, read)| read.keys().map(move |name| (schema, name)));
    names.map(of).collect()
}

#[tokio::test(start_paused = true)]
async fn what_is_in_a_table_is_read_when_somebody_opens_it() {
    let fake = lazy_shop();
    let mut app = opened(&fake, &["public"]).await;
    let view = app.view();
    assert_eq!(tables(&view, "public"), ["customers", "orders"]);
    let schema = &view.contents["public"].known.as_ref().unwrap().content;
    let unknown = |one: &Arc<Relation>| one.columns.is_none();
    assert!(schema.relations.iter().all(unknown));
    assert_eq!(view.relation("public", "orders"), None);

    // It is found by its name all the same.
    let found = app.catalogs().search(&[app.source()], "ord").await;
    let hits = &found[0].schemas[0].own;
    assert_eq!((hits.len(), hits[0].thing), (1, Thing::Relation(1)));

    app.open(orders());
    // From the moment of the click.
    let reading = |app: &App| app.view().relation("public", "orders").unwrap().clone();
    assert_eq!(reading(&app).reading, Reading::UnderWay { so_far: None });
    let view = settle(&mut app).await;
    assert_eq!(columns(&view, "public", "orders"), Some(vec!["id".into()]));
    assert_eq!(reading(&app).reading, Reading::Idle);
    assert_eq!(fake.catalogs(), [SCHEMAS, of("public"), orders()]);
    assert_eq!(fake.connections(), 1, "the catalog has one session");

    app.open(orders());
    app.open(of("public"));
    sleep(Duration::from_secs(60)).await;
    assert_eq!(fake.catalogs().len(), 3, "it is known");
    assert_eq!(app.view(), view);

    // Who has drawn it sees that it is the same one.
    app.read_again(orders());
    let same = settle(&mut app).await;
    let content = |view: &CatalogView| {
        let cached = view.relation("public", "orders").unwrap();
        (cached.known.as_ref().unwrap().content.clone(), age(cached))
    };
    let ((old, before), (new, after)) = (content(&view), content(&same));
    assert!(Arc::ptr_eq(&old, &new) && after > before);
}

/// Otherwise its columns would be from before the change, and nothing would say so.
#[tokio::test(start_paused = true)]
async fn a_table_is_as_new_as_its_schema() {
    let fake = lazy_shop();
    let mut app = opened_tables(&fake, &["public", "billing"], &["orders"]).await;
    let all_of_it = [SCHEMAS, of("billing"), of("public"), orders()];

    let before = fake.catalogs().len();
    app.read_again(of("public"));
    settle(&mut app).await;
    assert_eq!(read_since(&fake, before), [of("public"), orders()]);

    let before = fake.catalogs().len();
    app.catalogs().read_all_again(&app.source());
    settle(&mut app).await;
    assert_eq!(read_since(&fake, before), all_of_it);

    let before = fake.catalogs().len();
    let mut public = schema("public", &["customers"]);
    let wider = table("public", "orders", &[("id", "bigint"), ("note", "text")]);
    public.relations.push(Arc::new(wider));
    contains(
        &fake,
        vec![
            schema("audit", &[]),
            schema("billing", &["invoices"]),
            public,
        ],
    );
    run(&mut app, "ALTER TABLE orders ADD COLUMN note text").await;
    let view = settle(&mut app).await;
    assert_eq!(read_since(&fake, before), all_of_it);
    let now = columns(&view, "public", "orders").unwrap();
    assert_eq!(now, ["id", "note"]);
}

#[tokio::test(start_paused = true)]
async fn a_table_that_is_gone_leaves_nothing() {
    let fake = lazy_shop();
    let mut app = opened_tables(&fake, &["public"], &["customers", "orders"]).await;
    contains(&fake, vec![schema("public", &["orders"])]);
    app.read_again(of("public"));
    let view = settle(&mut app).await;
    assert_eq!(all(&view), ["public.orders"]);
    let left = fake.catalogs().len();
    sleep(HOUR).await;
    assert_eq!(fake.catalogs().len(), left, "nobody looks for it again");

    // The whole schema.
    contains(&fake, vec![schema("billing", &[])]);
    app.read_again(SCHEMAS);
    let view = settle(&mut app).await;
    assert!(all(&view).is_empty());
    assert!(view.contents.is_empty());

    // After a change nobody reads again what could not be read before, so its schema is the only one who knows.
    let fake = lazy_shop();
    let mut app = opened(&fake, &["public"]).await;
    let denied = database_error("accessDenied", "Access Denied");
    fake.on_catalog(orders(), script().fail(denied));
    app.open(orders());
    let view = settle(&mut app).await;
    assert_eq!(all(&view), ["public.orders"]);
    contains(&fake, vec![schema("public", &["customers"])]);
    let before = fake.catalogs().len();
    run(&mut app, "DROP TABLE orders").await;
    let view = settle(&mut app).await;
    assert_eq!(read_since(&fake, before), [SCHEMAS, of("public")]);
    assert!(all(&view).is_empty(), "{:?}", all(&view));
}

#[tokio::test(start_paused = true)]
async fn a_table_that_cannot_be_read_says_why() {
    let denied = DatabaseError {
        cause: Some(DatabaseCause::MissingPrivilege),
        ..database_error("accessDenied", "Access Denied")
    };
    for (script, error) in [
        (script().fail(denied.clone()), RunError::from(denied)),
        // The list still has it, so it stays in the tree, and nobody asks again and again.
        (
            script().fail(does_not_exist(None)),
            does_not_exist(None).into(),
        ),
        (script().lose_connection(), RunError::ConnectionLost),
        (script().panic(), RunError::Broken),
    ] {
        let fake = lazy_shop();
        let mut app = opened(&fake, &["public"]).await;
        fake.on_catalog(orders(), script.clone());
        app.open(orders());
        let view = settle(&mut app).await;
        let now = view.relation("public", "orders").unwrap();
        assert_eq!(now.reading, Reading::Failed(error.clone()));
        assert!(now.known.is_none(), "{error}");
        assert_eq!(tables(&view, "public"), ["customers", "orders"]);
        assert_eq!(view.contents["public"].reading, Reading::Idle);

        let tried = fake.catalogs().len();
        app.open(orders());
        sleep(HOUR).await;
        assert_eq!(fake.catalogs().len(), tried, "the human decides: {error}");

        fake.on_catalog(orders(), nothing_special());
        app.read_again(orders());
        let view = settle(&mut app).await;
        assert!(columns(&view, "public", "orders").is_some(), "{error}");

        // What was read stays.
        fake.on_catalog(orders(), script);
        app.read_again(orders());
        let after = settle(&mut app).await;
        let now = after.relation("public", "orders").unwrap();
        assert_eq!(now.reading, Reading::Failed(error.clone()));
        assert!(columns(&after, "public", "orders").is_some(), "{error}");
    }
}

#[tokio::test(start_paused = true)]
async fn nothing_but_the_whole_table_is_believed() {
    for way in [
        Way::SendsTheWrongCatalog,
        Way::SendsTheCatalogTwice,
        Way::LeavesTheCatalogOut,
        Way::SaysThatItIsBroken,
    ] {
        let odd = Odd::new(&shop(), way);
        let mut app = App::with(Arc::new(odd), Arc::default());
        app.open(orders());
        let view = settle(&mut app).await;
        let now = view.relation("public", "orders").unwrap();
        let broken = Reading::Failed(RunError::Broken);
        assert_eq!((&now.reading, &now.known), (&broken, &None));
    }
    // Here it would look as if the columns were read, and there were none.
    let fake = shop();
    let listed = tandem_testkit::listed(&table("public", "orders", &[("id", "bigint")]));
    let public = Schema {
        relations: vec![Arc::new(listed)],
        ..Schema::new("public")
    };
    contains(&fake, vec![public]);
    let mut app = App::new(&fake);
    app.open(orders());
    let view = settle(&mut app).await;
    let now = view.relation("public", "orders").unwrap();
    assert_eq!(now.reading, Reading::Failed(RunError::Broken));
}

/// Somebody else can have opened it in the meantime, so it must not be half there.
#[tokio::test(start_paused = true)]
async fn a_list_does_not_take_away_what_somebody_waits_for() {
    let (fake, gate) = (lazy_shop(), Gate::new());
    let mut app = opened(&fake, &["public"]).await;
    fake.on_catalog(of("public"), script().hold(&gate));
    contains(&fake, vec![schema("public", &["customers"])]);
    app.read_again(of("public"));
    gate.reached().await;
    app.open(orders());
    gate.open();
    let view = settle(&mut app).await;
    assert!(all(&view).is_empty(), "the server has said that it is gone");
    let asked = fake.catalogs();
    assert_eq!(asked[2..], [of("public"), orders()]);
}
