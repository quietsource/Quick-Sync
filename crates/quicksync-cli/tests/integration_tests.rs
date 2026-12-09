use std::fs;
use std::process::Command;

use tempfile::tempdir;

fn cpc_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cpc"))
}

#[test]
fn help_commands_succeed() {
    for args in [
        vec!["help"],
        vec!["help", "copy"],
        vec!["help", "move"],
        vec!["help", "sync"],
        vec!["help", "verify"],
        vec!["help", "bench"],
        vec!["help", "info"],
        vec!["copy", "--help"],
        vec!["move", "-h"],
        vec!["info", "--json"],
    ] {
        let out = cpc_bin().args(&args).output().expect("failed to run cpc");
        assert!(
            out.status.success(),
            "cpc {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn copy_mixed_small_and_large_files_with_verify() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("src");
    let dst = tmp.path().join("dst");
    fs::create_dir_all(src.join("nested")).unwrap();

    // 50 small files
    for i in 0..50 {
        let p = src.join("nested").join(format!("small_{i:03}.txt"));
        fs::write(&p, format!("hello copy sync #{i}")).unwrap();
    }

    // 1 large file (10 MiB, triggers parallel chunked I/O with default 8 MiB threshold)
    let large_data: Vec<u8> = (0..(10 * 1024 * 1024)).map(|i| (i % 251) as u8).collect();
    fs::write(src.join("large.bin"), &large_data).unwrap();

    let out = cpc_bin()
        .args([
            "copy",
            src.to_str().unwrap(),
            dst.to_str().unwrap(),
            "--verify",
            "-j",
            "4",
            "--quiet",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "copy failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Verify large file byte-for-byte
    let copied_large = fs::read(dst.join("large.bin")).unwrap();
    assert_eq!(copied_large.len(), large_data.len());
    assert_eq!(copied_large, large_data);

    // Run cpc verify
    let ver = cpc_bin()
        .args(["verify", src.to_str().unwrap(), dst.to_str().unwrap(), "--quiet"])
        .output()
        .unwrap();
    assert!(ver.status.success());

    // Corrupt 1 byte in destination and verify cpc verify catches it
    let mut corrupted = copied_large;
    corrupted[12345] ^= 0xFF;
    fs::write(dst.join("large.bin"), &corrupted).unwrap();

    let ver_fail = cpc_bin()
        .args(["verify", src.to_str().unwrap(), dst.to_str().unwrap(), "--quiet"])
        .output()
        .unwrap();
    assert!(!ver_fail.status.success(), "verify should fail on corrupted file");
}

#[test]
fn move_and_sync_with_delete() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("src");
    let dst = tmp.path().join("dst");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("a.txt"), "alpha").unwrap();
    fs::write(src.join("b.txt"), "beta").unwrap();

    // Sync src -> dst
    let out = cpc_bin()
        .args(["sync", src.to_str().unwrap(), dst.to_str().unwrap(), "--quiet"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "alpha");

    // Add extraneous file in dst and sync with --delete
    fs::write(dst.join("extra.txt"), "remove me").unwrap();
    let out2 = cpc_bin()
        .args([
            "sync",
            src.to_str().unwrap(),
            dst.to_str().unwrap(),
            "--delete",
            "--quiet",
        ])
        .output()
        .unwrap();
    assert!(out2.status.success());
    assert!(!dst.join("extra.txt").exists());

    // Move dst -> moved_dst
    let moved = tmp.path().join("moved_dst");
    let mv = cpc_bin()
        .args(["move", dst.to_str().unwrap(), moved.to_str().unwrap(), "--quiet"])
        .output()
        .unwrap();
    assert!(mv.status.success());
    assert!(!dst.exists());
    assert_eq!(fs::read_to_string(moved.join("b.txt")).unwrap(), "beta");
}

#[test]
fn copy_same_folder_name_does_not_double_nest() {
    let tmp = tempdir().unwrap();
    let drive_f = tmp.path().join("F_drive").join("Dystopia");
    let drive_g = tmp.path().join("G_drive").join("Dystopia");
    fs::create_dir_all(drive_f.join("sub")).unwrap();
    fs::write(drive_f.join("root.txt"), "root").unwrap();
    fs::write(drive_f.join("sub").join("inner.txt"), "inner").unwrap();

    // Case 1: G_drive/Dystopia does NOT exist yet -> auto-created, no nesting
    let out1 = cpc_bin()
        .args([
            "copy",
            drive_f.to_str().unwrap(),
            drive_g.to_str().unwrap(),
            "--quiet",
        ])
        .output()
        .unwrap();
    assert!(out1.status.success());
    assert!(drive_g.join("root.txt").exists());
    assert!(drive_g.join("sub").join("inner.txt").exists());
    assert!(!drive_g.join("Dystopia").exists());

    // Case 2: G_drive/Dystopia ALREADY exists -> still no Dystopia/Dystopia nesting
    let out2 = cpc_bin()
        .args([
            "copy",
            drive_f.to_str().unwrap(),
            drive_g.to_str().unwrap(),
            "--quiet",
        ])
        .output()
        .unwrap();
    assert!(out2.status.success());
    assert!(drive_g.join("root.txt").exists());
    assert!(drive_g.join("sub").join("inner.txt").exists());
    assert!(!drive_g.join("Dystopia").exists());
}

#[test]
fn move_with_exclude_leaves_excluded_folder_behind() {
    let tmp = tempdir().unwrap();
    let drive_f = tmp.path().join("F_drive").join("Dystopia");
    let drive_g = tmp.path().join("G_drive").join("Dystopia");
    fs::create_dir_all(drive_f.join(".tools").join("cache")).unwrap();
    fs::create_dir_all(drive_f.join("src")).unwrap();
    fs::write(drive_f.join(".tools").join("cache").join("big.bin"), "keep in F").unwrap();
    fs::write(drive_f.join("src").join("main.rs"), "fn main() {}").unwrap();
    fs::write(drive_f.join("README.md"), "hello").unwrap();

    let out = cpc_bin()
        .args([
            "move",
            drive_f.to_str().unwrap(),
            "--exclude",
            "/.tools",
            drive_g.to_str().unwrap(),
            "--quiet",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "move with exclude failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Moved files exist in G_drive/Dystopia and were removed from F_drive/Dystopia
    assert_eq!(
        fs::read_to_string(drive_g.join("src").join("main.rs")).unwrap(),
        "fn main() {}"
    );
    assert_eq!(fs::read_to_string(drive_g.join("README.md")).unwrap(), "hello");
    assert!(!drive_f.join("src").exists());
    assert!(!drive_f.join("README.md").exists());

    // Excluded .tools folder was NOT moved and remains intact in F_drive/Dystopia/.tools
    assert!(!drive_g.join(".tools").exists());
    assert_eq!(
        fs::read_to_string(drive_f.join(".tools").join("cache").join("big.bin")).unwrap(),
        "keep in F"
    );
}


