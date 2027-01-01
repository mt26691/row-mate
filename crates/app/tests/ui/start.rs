use crate::support::Given;
use gpui_kit::{Role, TestAppContext, test::TestWindowExt};
use tandem_app::strings;

#[gpui_kit::test]
fn without_a_source_it_says_how_to_get_one(cx: &mut TestAppContext) {
    let opened = Given::new().open(cx);
    opened.look(cx, |window, _| {
        let title = window.find("start-title");
        assert_eq!(title.role(), Some(Role::Heading));
        assert_eq!(title.label(), Some(strings::start::ADD_TO_START));
        assert!(title.visible());
        assert!(window.find("start-note").visible());
        let enter = window.find("start-enter");
        assert_eq!(enter.role(), Some(Role::Button));
        assert!(enter.visible());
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
        assert!(window.try_find("start-enter").is_none(), "one is enough");
    });
}
