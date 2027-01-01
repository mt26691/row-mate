use crate::support::Given;
use gpui_kit::{Role, TestAppContext, test::TestWindowExt};

#[gpui_kit::test]
fn it_says_that_nothing_is_written_and_whether_there_is_a_source(cx: &mut TestAppContext) {
    let opened = Given::new().open(cx);
    opened.look(cx, |window, _| {
        assert_eq!(window.find("status").role(), Some(Role::Status));
        let reads = window.find("status-only-reads");
        assert_eq!(reads.label(), Some("This version only reads"));
        assert!(reads.visible());
        let source = window.find(("status", 0usize));
        assert_eq!(source.label(), Some("No source connected"));
    });
}

#[gpui_kit::test]
fn with_a_source_it_no_longer_says_that_there_is_none(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    opened.look(cx, |window, _| {
        assert!(window.find("status-only-reads").visible());
        assert!(window.try_find(("status", 0usize)).is_none());
    });
}
