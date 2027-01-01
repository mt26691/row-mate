//! T110 tests the editor here.

use crate::support::Given;
use gpui_kit::{TestAppContext, test::TestWindowExt};
use tandem_core::Environment;

#[gpui_kit::test]
fn the_row_above_the_text_names_the_source_and_its_environment(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source_of("orders-primary", Environment::Production)
        .open(cx);
    opened.look(cx, |window, cx| window.click(("source", 1u64), cx));
    opened.look(cx, |window, _| {
        assert_eq!(window.find("editor-source").label(), Some("orders-primary"));
        let environment = window.find("editor-environment");
        assert_eq!(environment.label(), Some("Production"));
        assert!(environment.visible());
    });
}
