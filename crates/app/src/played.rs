//! What the runtime tells, played by tests: which columns are masked, and what is known about a result. There is no
//! connector yet that could tell it, and a test has to choose the moment.

use crate::support::Opened;
use gpui_kit::TestAppContext;
use std::time::{Duration, SystemTime};
use tandem_core::{
    CheckOrder, Command, FoundColumns, MaskList, MaskedColumn, RelationRef, ResultCheck, RunError,
    RunId, SourceChange, SourceId, StatementFacts,
};

/// The order that waits is answered with this, whatever its number is.
#[track_caller]
pub(crate) fn masked_columns(
    opened: &Opened,
    source: SourceId,
    answer: Result<(Vec<MaskedColumn>, Vec<RelationRef>), RunError>,
    cx: &mut TestAppContext,
) {
    let masks = opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().policy(source).masks.clone());
    for number in 1..100 {
        let order = CheckOrder {
            number,
            masks: masks.clone(),
        };
        let found = answer.clone().map(|(masked, tables)| {
            let list = MaskList {
                // The clock of the wall does not move with that of a test.
                at: (SystemTime::now() - Duration::from_secs(60)).into(),
                masked,
                tables,
            };
            FoundColumns::new(&order, list)
        });
        let change = SourceChange::MaskedColumns {
            order: number,
            found,
        };
        let command = Command::SourceChanged { source, change };
        let heard = opened.desk.update(cx, |desk, cx| desk.hear(command, cx));
        if heard.is_ok() {
            return opened.settle(cx);
        }
    }
    panic!("nobody looks for its columns");
}

/// The check that is under way has this answer. `None` if nothing came of it.
#[track_caller]
pub(crate) fn result(
    opened: &Opened,
    run: RunId,
    facts: Option<StatementFacts>,
    cx: &mut TestAppContext,
) {
    let order = opened.desk.read_with(cx, |desk, _| {
        match &desk
            .workspace()
            .run(run)
            .expect("there is no such run")
            .check
        {
            ResultCheck::UnderWay(order) => order.number,
            other => panic!("nobody checks it: {other:?}"),
        }
    });
    let command = Command::ResultChecked {
        run,
        order,
        facts: facts.map(Box::new),
    };
    let heard = opened.desk.update(cx, |desk, cx| desk.hear(command, cx));
    heard.expect("nobody wanted it");
    opened.settle(cx);
}
