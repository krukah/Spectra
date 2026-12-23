use std::fs::File;
use std::io::Write;
use std::time::Duration;

use super::super::input::*;

#[test]
fn replay_delivers_every_line_then_closes() {
    let path = std::env::temp_dir().join("dashboard_replay_test.tsv");
    let mut f = File::create(&path).unwrap();
    writeln!(f, "B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-52\t6\tA").unwrap();
    writeln!(f, "# up=1s seen=1 mgmt=1 drop=0 sent=1").unwrap();
    drop(f);
    let got: Vec<String> = Input::Replay {
        path: path.clone(),
        line_delay: Duration::ZERO,
    }
    .spawn(115_200)
    .unwrap()
    .iter()
    .collect();
    assert_eq!(got.len(), 2, "got {got:?}");
    assert!(got[0].starts_with('B'));
    assert!(got[1].starts_with('#'));
    let _ = std::fs::remove_file(path);
}

/// Invalid UTF-8 must not kill the reader: boot-log noise is binary.
#[test]
fn invalid_utf8_is_replaced_not_fatal() {
    let path = std::env::temp_dir().join("dashboard_utf8_test.tsv");
    let mut f = File::create(&path).unwrap();
    f.write_all(&[0xFF, 0xFE, b'j', b'u', b'n', b'k', b'\n']).unwrap();
    f.write_all(b"B\t00:11:22:33:44:55\t00:11:22:33:44:55\t-52\t6\tA\n")
        .unwrap();
    drop(f);
    let got: Vec<String> = Input::Replay {
        path: path.clone(),
        line_delay: Duration::ZERO,
    }
    .spawn(115_200)
    .unwrap()
    .iter()
    .collect();
    assert_eq!(got.len(), 2, "reader stopped early: {got:?}");
    assert!(got[1].starts_with('B'), "good line after bad must survive");
    let _ = std::fs::remove_file(path);
}

#[test]
fn missing_file_is_an_error_not_a_panic() {
    let missing = Input::Replay {
        path: "/nonexistent/nope.tsv".into(),
        line_delay: Duration::ZERO,
    };
    assert!(missing.spawn(115_200).is_err());
}
