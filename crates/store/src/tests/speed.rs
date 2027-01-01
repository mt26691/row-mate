//! How long saving takes, and how much goes to the disk. Says nothing in a debug build.

use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{env, fs};

use tandem_core::{StoredWorkspace, Tab, WorkspaceStore};

use super::saved_workspaces::{tab, workspace};
use super::{Place, leniently};

/// What this process has handed to the system for its files so far.
pub fn written() -> u64 {
    let io = fs::read_to_string("/proc/self/io").unwrap();
    let line = io.lines().find_map(|line| line.strip_prefix("wchar: "));
    line.unwrap().parse().unwrap()
}

/// Lines as in a query, and not two the same.
pub fn text(bytes: usize) -> String {
    let lines = (0..)
        .map(|line| format!("SELECT {line} AS id, 'Đơn hàng' FROM orders WHERE id = {line};\n"));
    let mut text = String::new();
    for line in lines {
        if text.len() > bytes {
            break;
        }
        text.push_str(&line);
    }
    text
}

fn type_key(before: &StoredWorkspace, at: usize) -> StoredWorkspace {
    let mut now = before.clone();
    let tab: &mut Tab = Arc::make_mut(&mut now.tabs[at]);
    let text = &mut tab.text.clone().into_inner();
    text.insert(text.len() / 2, "x");
    tab.text = text.clone().into();
    tab.revision = tab.revision.next();
    now
}

/// On the disk that holds the folder for temporary files, so set `TMPDIR` if that is none.
#[test]
#[ignore = "measures"]
fn speed_of_saving() {
    println!("in {}", env::temp_dir().display());
    let many = || (0..200).map(|number| tab(number, &text(2_000)));
    let cases = [
        ("one tab of 2 KB", workspace([tab(1, &text(2_000))])),
        ("200 tabs of 2 KB", workspace(many())),
        ("one tab of 5 MB", workspace([tab(1, &text(5_000_000))])),
        (
            "200 tabs of 2 KB and one of 5 MB",
            workspace(many().chain([tab(900, &text(5_000_000))])),
        ),
    ];
    for (name, first) in cases {
        let place = Place::new();
        let store = leniently(&place.data()).unwrap();
        let timed = |now: &StoredWorkspace, before: Option<&StoredWorkspace>| {
            let (start, bytes) = (Instant::now(), written());
            store.save_workspace(now, before).unwrap();
            (start.elapsed(), written() - bytes)
        };
        let (took, bytes) = timed(&first, None);
        println!("{name}: all of it {took:?}, {} KB", bytes / 1000);
        let mut before = first;
        for at in [0, before.tabs.len() - 1] {
            let mut keys: Vec<(Duration, u64)> = Vec::new();
            for _ in 0..40 {
                let now = type_key(&before, at);
                keys.push(timed(&now, Some(&before)));
                before = now;
            }
            let bytes = keys.iter().map(|key| key.1).sum::<u64>() / 40_000;
            keys.sort();
            let (middle, longest) = (keys[20].0, keys[39].0);
            println!("  one key in tab {at}: {middle:?}, at most {longest:?}, {bytes} KB each");
        }
        let (took, bytes) = timed(&before.clone(), None);
        println!("  after a start, when nobody knows what is there: {took:?}, {bytes} bytes");
        drop(store);
        let start = Instant::now();
        let store = leniently(&place.data()).unwrap();
        let opened = start.elapsed();
        store.stored().unwrap();
        println!(
            "  opened in {opened:?}, and read in {:?}",
            start.elapsed() - opened
        );
    }
}
