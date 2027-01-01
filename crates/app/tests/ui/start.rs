use crate::support::Given;
use gpui_kit::{
    Role, TestAppContext,
    test::{TestQueryExt, TestWindowExt},
};
use tandem_app::strings;

#[gpui_kit::test]
fn without_a_source_it_says_so_and_offers_nothing_it_cannot_do(cx: &mut TestAppContext) {
    let opened = Given::new().open(cx);
    opened.look(cx, |window, _| {
        let title = window.find("start-title");
        assert_eq!(title.role(), Some(Role::Heading));
        assert_eq!(title.label(), Some(strings::start::NO_SOURCE));
        assert!(title.visible());
        assert!(window.find("start-note").visible());
        assert!(window.find_all_by_role(Role::Button).is_empty());
    });
}

#[gpui_kit::test]
fn with_sources_it_says_where_to_begin(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    opened.look(cx, |window, _| {
        assert_eq!(
            window.find("start-title").label(),
            Some(strings::start::CHOOSE)
        );
    });
}
