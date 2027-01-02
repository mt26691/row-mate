//! Without a server. What it really writes is compared with Python in `python.rs`.

use super::*;

/// `select 1 as "{ a"`, as 18 writes it, with fewer labels.
const TREE: &str = "({QUERY :commandType 1 :utilityStmt <> :hasAggs false :rtable <> :jointree {FROMEXPR \n:fromlist <> :quals <>} \
    :targetList ({TARGETENTRY :expr {CONST :consttype 23 :constisnull\nfalse :constvalue 4 [ -1 255 0 0 0 0 0 0 ]} :resno 1 \
    :resname \\{\\ a :resjunk false}) :limitCount <>})";

fn doubt_of(text: &str) -> Doubt {
    match read(text) {
        Err(doubt) => doubt,
        Ok(tree) => panic!("read {} queries out of {text}", tree.len()),
    }
}

fn node<'t, 'a>(value: Option<&'t Value<'a>>) -> &'t Node<'a> {
    match value {
        Some(Value::Node(node)) => node,
        other => panic!("expected a node and got {other:?}"),
    }
}

/// A list of so many lists inside each other, in a place where a list can be.
fn nested(depth: usize) -> String {
    let (open, close) = ("(".repeat(depth), ")".repeat(depth));
    // Blanks, or the server would have to cut it.
    format!("({{QUERY :targetList {open}{close}}})")
        .replace('(', " (")
        .replace(')', " )")
}

#[test]
fn a_tree_is_read_as_it_is() {
    let tree = read(TREE).unwrap();
    let [query] = &tree[..] else { panic!() };
    assert_eq!(query.kind, Kind::QUERY);
    assert!(matches!(
        query.get(Label::commandType),
        Some(Value::Word("1"))
    ));
    assert!(matches!(
        query.get(Label::rtable),
        Some(Value::Word(NOTHING))
    ));
    assert!(query.get(Label::returningList).is_none());
    assert_eq!(query.fields().len(), 7);
    let Some(Value::List(targets)) = query.get(Label::targetList) else {
        panic!()
    };
    let target = node(targets.first());
    assert!(matches!(
        target.get(Label::resname),
        Some(Value::Word(r"\{\ a"))
    ));
    let constant = node(target.get(Label::expr));
    let Some(Value::Bytes(bytes)) = constant.get(Label::constvalue) else {
        panic!()
    };
    assert_eq!(bytes[..], [255, 255, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn a_tree_that_ends_early_is_not_known() {
    for end in 0..TREE.len() {
        read(&TREE[..end]).map(|_| ()).expect_err(&TREE[..end]);
    }
    for end in [" ", "\n"] {
        assert!(read(&format!("{TREE}{end}")).is_ok());
    }
    for more in [")", "}", "x", TREE, ":a", "()"] {
        assert_eq!(doubt_of(&format!("{TREE} {more}")), Doubt::Shape, "{more}");
    }
}

#[test]
fn what_we_have_no_word_for_is_not_known() {
    let with = |old: &str, new: &str| {
        assert!(TREE.contains(old), "{old}");
        doubt_of(&TREE.replacen(old, new, 1))
    };
    for (old, new) in [
        ("{FROMEXPR", "{NEWEXPR"),
        ("{FROMEXPR", "{fromexpr"),
        ("{FROMEXPR", "{"),
        (":rtable <>", ":rtable ({NEWNODE :x 1})"),
    ] {
        assert!(
            matches!(with(old, new), Doubt::UnknownNode | Doubt::Shape),
            "{new}"
        );
    }
    for new in [
        ":hasNews false :rtable",
        ":hasAggs true :rtable", // twice
        ":resname x :rtable",    // belongs to another node
        "rtable",                // no label
        ": :rtable",             // no name
        ":rtable <> x :cteList", // two values
        ":r#rtable",             // how Rust would write a word of its own
        "\\:rtable",
    ] {
        assert_eq!(with(":rtable", new), Doubt::UnknownLabel, "{new}");
    }
    assert_eq!(with(":hasAggs false", ":hasAggs"), Doubt::UnknownLabel);
    assert_eq!(with(":quals <>}", ":quals }"), Doubt::Shape);
    assert_eq!(with(":rtable <>", ":rtable )"), Doubt::Shape);
}

/// A name that is written like a part of a tree. The server puts a backslash where it has to, and a bracket such as `[`
/// has a meaning only behind a constant.
#[test]
fn a_name_stays_a_name() {
    for name in [
        ":resjunk",
        "[",
        "]",
        r"\}\ :resjunk\ true\ \}",
        r"\<>",
        "é",
        r"\\",
        "\\\n",
        r"a\(b",
    ] {
        let text = TREE.replace(r"\{\ a", name);
        let tree = read(&text).unwrap_or_else(|doubt| panic!("{name}: {doubt:?}"));
        let Some(Value::List(targets)) = tree[0].get(Label::targetList) else {
            panic!()
        };
        let target = node(targets.first());
        assert!(
            matches!(target.get(Label::resname), Some(Value::Word(word)) if *word == name),
            "{name}"
        );
        assert!(matches!(
            target.get(Label::resjunk),
            Some(Value::Word("false"))
        ));
    }
}

#[test]
fn a_constant_has_exactly_its_bytes() {
    let constant = "4 [ -1 255 0 0 0 0 0 0 ]";
    let with = |new: &str| read(&TREE.replace(constant, new)).map(|_| ());
    for good in ["<>", "2 [ 1 2 ]", "0 [ ]", "1 [ 0 0 0 0 0 0 0 0 ]"] {
        assert_eq!(with(good), Ok(()), "{good}");
    }
    for wrong in [
        "4",
        "4 [ 1 2",
        "4 1 2 ]",
        "3 [ 1 2 ]",
        "1 [ 256 ]",
        "1 [ -129 ]",
        "1 [ 0001 ]",
        "1 [ +1 ]",
        "1 [ - ]",
        "1 [ x ]",
        "1 [ ( ]",
        "-1 [ 1 ]",
        "99999999999999999999 [ 1 ]",
        "{CONST} [ 1 ]",
    ] {
        assert_eq!(with(wrong), Err(Doubt::Shape), "{wrong}");
    }
}

#[test]
fn a_tree_that_is_too_deep_is_not_known() {
    // The query is in a list already, and its value one deeper.
    assert!(read(&nested(199)).is_ok());
    for depth in [200, 201, 100_000] {
        assert_eq!(doubt_of(&nested(depth)), Doubt::TooDeep);
    }
    let nodes = "{FROMEXPR :quals ".repeat(1_000);
    let text = format!("({{QUERY :jointree {nodes}<>");
    assert_eq!(doubt_of(&text), Doubt::TooDeep);
}

#[test]
fn only_a_list_of_queries_is_a_tree() {
    for text in [
        "",
        " \n",
        "<>",
        "()",
        "x",
        "(x)",
        "(())",
        "({CONST :location 1})",
        "{QUERY :hasAggs false}",
        "({QUERY :hasAggs false} <>)",
        "\\",
    ] {
        assert!(read(text).is_err(), "{text}");
    }
    assert_eq!(read("({QUERY} {QUERY})").unwrap().len(), 2);
}

/// The server cuts after 78 bytes if it finds no blank. A run of 77 can be what is left of a line that began with one.
#[test]
fn a_name_that_the_server_may_have_cut_is_not_known() {
    let with = |name: &str| read(&TREE.replace(r"\{\ a", name)).map(|_| ());
    assert_eq!(with(&"a".repeat(76)), Ok(()));
    assert_eq!(with(&"a".repeat(77)), Err(Doubt::Cut));
    assert_eq!(with(&"é".repeat(38)), Ok(()));
    assert_eq!(with(&"é".repeat(39)), Err(Doubt::Cut));
    // A line break in the name, and one that the server made between the backslash and the bracket.
    let halves = |between: &str| format!("{}{between}{}", "a".repeat(40), "a".repeat(40));
    assert_eq!(with(&halves("\\\n")), Err(Doubt::Cut));
    assert_eq!(with(&halves("\\\n}")), Err(Doubt::Cut));
    assert_eq!(with(&halves("\\ ")), Ok(()));
}

#[test]
fn nothing_of_a_statement_is_in_what_we_print() {
    let text = TREE.replace(r"\{\ a", "marker").replace("-1 255", "109 97");
    let tree = read(&text).unwrap();
    let values: Vec<_> = tree[0].fields().iter().map(|(.., value)| value).collect();
    let fetched = Tree {
        text: text.clone(),
        types: vec![23],
    };
    let printed = format!("{tree:?} {values:?} {fetched:?}");
    assert!(printed.contains("QUERY") && printed.contains("bytes"));
    assert!(
        !printed.contains("marker") && !printed.contains("109"),
        "{printed}"
    );
}
