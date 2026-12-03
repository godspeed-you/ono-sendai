//! A plan over a path is a plan over that path, whatever characters it holds (spec v0.6 §7.1,
//! §7.3).
//!
//! §7.1 freezes a file by its canonical path, and §7.3 revalidates the plan against the same path
//! at `apply`. A path is bytes the operator chose: a Btrfs subvolume is conventionally named
//! `@var`, and a revalidation that read anything but the whole path would find drift where
//! nothing changed, or miss it where something did.

// The core build of #127 leaves this tier out (ADR-0910, ADR-0925).
#![cfg(feature = "change")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

#[path = "change_support/mod.rs"]
mod change_support;

use change_support::{build_disk_home, one, ono_at, text};
use ono_testkit::Shell;

#[test]
fn should_apply_a_plan_whose_path_holds_an_at_sign_from_another_process() {
    let home = build_disk_home("change-paths-at-sign");
    let directory = home.path().join("@var");
    std::fs::create_dir_all(&directory).expect("the directory is created");
    let source = directory.join("source");
    let target = directory.join("target");
    std::fs::write(&source, "after the change\n").expect("the source is written");
    std::fs::write(&target, "before the change\n").expect("the target is written");
    let planned = ono_at(
        home.path(),
        &format!(
            "plan copy file {} {} --overwrite | to json",
            source.display(),
            target.display()
        ),
    );
    planned.assert_success();
    let plan = text(&one(&planned), "id");

    let applied = ono_at(home.path(), &format!("apply {}", &plan[..8]));

    applied.assert_success();
    assert_eq!(
        std::fs::read_to_string(&target).expect("the target is readable"),
        "after the change\n",
        "§7.3: nothing changed between the seal and the apply, so the plan ran"
    );
}

#[test]
fn should_draw_a_plan_over_a_wide_path_inside_the_width() {
    // v0.7 §20.3 (ADR-1143): the plan view lays a target's path out by the cells the terminal
    // draws. A path of CJK names is twice as wide as it has characters, and one of combining marks
    // narrower: at every width each line of the plan fits, measured with the one width function.
    let home = build_disk_home("change-paths-wide");
    let directory = home
        .path()
        .join("データ")
        .join("プロジェクト東京サーバー設定ファイルのディレクトリ");
    std::fs::create_dir_all(&directory).expect("the directory is created");
    for name in [
        "設定ファイル名前長い東京大阪名古屋.conf",
        "e\u{301}\u{302}te\u{301}\u{302}-a\u{300}\u{301}ge\u{301}-u\u{308}ber-long-name.conf",
    ] {
        let target = directory.join(name);
        std::fs::write(&target, "x\n").expect("the target is written");
        // Named whole and named from its directory: the intent line repeats the name as typed,
        // which is where a CJK name has fewer characters than the width and more cells.
        for (written, width) in [
            (target.display().to_string(), 40),
            (target.display().to_string(), 60),
            (target.display().to_string(), 80),
            (name.to_owned(), 40),
            (name.to_owned(), 60),
        ] {
            let run = Shell::new()
                .env("NO_COLOR", "1")
                .env("COLUMNS", width.to_string())
                .env("HOME", home.path().display().to_string())
                .cwd(&directory)
                .args(["-c", &format!("plan remove file '{written}'")])
                .timeout(std::time::Duration::from_secs(120))
                .run();
            run.assert_success();
            assert!(
                run.stdout().contains("PLAN NOT EXECUTED"),
                "the plan was drawn: {}",
                run.output()
            );
            for line in run.stdout().lines() {
                assert!(
                    ono_render::display_width(line) <= width,
                    "{name} at {width} columns: {line:?} is {} cells",
                    ono_render::display_width(line)
                );
            }
        }
    }
}
