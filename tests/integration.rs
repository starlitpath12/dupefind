use dupefind::{find_duplicates, format_json, reclaimable_bytes, walk_files, DuplicateGroup, FileInfo};
use std::fs;
use std::path::PathBuf;

fn temp_root(label: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    path.push(format!("dupefind-it-{}-{}", std::process::id(), label));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn finds_exact_duplicates() {
    let root = temp_root("exact");
    fs::create_dir_all(root.join("nested")).unwrap();
    fs::write(root.join("one.txt"), b"same content").unwrap();
    fs::write(root.join("nested/two.txt"), b"same content").unwrap();
    fs::write(root.join("three.txt"), b"different").unwrap();

    let (files, errors) = walk_files(&[root.clone()]);
    assert!(errors.is_empty(), "{:?}", errors);
    let (groups, errors) = find_duplicates(&files, 1);
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].size, 12);
    assert_eq!(groups[0].files.len(), 2);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn min_size_excludes_small_files() {
    let root = temp_root("min");
    fs::write(root.join("a.txt"), b"same").unwrap();
    fs::write(root.join("b.txt"), b"same").unwrap();

    let (files, _) = walk_files(&[root.clone()]);
    let (groups, _) = find_duplicates(&files, 100);
    assert!(groups.is_empty());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn groups_empty_files_when_allowed() {
    let root = temp_root("empty");
    fs::write(root.join("a.txt"), b"").unwrap();
    fs::write(root.join("b.txt"), b"").unwrap();

    let (files, _) = walk_files(&[root.clone()]);
    let (groups, _) = find_duplicates(&files, 0);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].size, 0);
    assert_eq!(groups[0].files.len(), 2);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn different_content_same_size_not_grouped() {
    let root = temp_root("same-size");
    fs::write(root.join("a.txt"), b"abcd").unwrap();
    fs::write(root.join("b.txt"), b"abce").unwrap();

    let (files, _) = walk_files(&[root.clone()]);
    let (groups, _) = find_duplicates(&files, 1);
    assert!(groups.is_empty());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn json_output_reports_groups_errors_and_reclaimable_bytes() {
    let groups = vec![DuplicateGroup {
        size: 5,
        files: vec![PathBuf::from("first.txt"), PathBuf::from("second.txt")],
    }];
    let errors = vec!["missing.txt: No such file or directory".to_string()];

    let json = format_json(&groups, &errors);

    assert!(json.contains("\"size\": 5"));
    assert!(json.contains("\"first.txt\""));
    assert!(json.contains("\"second.txt\""));
    assert!(json.contains("\"reclaimableBytes\": 5"));
    assert!(json.contains("\"errors\": [\"missing.txt: No such file or directory\"]"));
}

#[test]
fn reclaimable_bytes_sums_redundant_file_sizes() {
    let groups = vec![
        DuplicateGroup {
            size: 10,
            files: vec![PathBuf::from("a"), PathBuf::from("b"), PathBuf::from("c")],
        },
        DuplicateGroup {
            size: 4,
            files: vec![PathBuf::from("d"), PathBuf::from("e")],
        },
    ];

    assert_eq!(reclaimable_bytes(&groups), 24);
}

#[cfg(unix)]
#[test]
fn walk_files_skips_symbolic_links() {
    use std::os::unix::fs::symlink;

    let root = temp_root("symlink");
    fs::write(root.join("real.txt"), b"content").unwrap();
    symlink(root.join("real.txt"), root.join("link.txt")).unwrap();

    let (files, errors) = walk_files(&[root.clone()]);
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, root.join("real.txt"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn overlapping_roots_are_not_self_duplicates() {
    let root = temp_root("overlap");
    fs::write(root.join("only.txt"), b"content").unwrap();

    let (files, errors) = walk_files(&[root.clone(), root.clone()]);
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(files.len(), 1);

    let (groups, errors) = find_duplicates(&files, 1);
    assert!(errors.is_empty(), "{:?}", errors);
    assert!(groups.is_empty());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn overlapping_roots_do_not_duplicate_errors() {
    let root = temp_root("overlap-errors");
    let missing = root.join("missing");

    let (files, errors) = walk_files(&[missing.clone(), missing.clone()]);
    assert!(files.is_empty());
    assert_eq!(errors.len(), 1);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn find_duplicates_deduplicates_overlapping_paths() {
    let root = temp_root("find-overlap");
    fs::write(root.join("a.txt"), b"same content").unwrap();
    fs::write(root.join("b.txt"), b"same content").unwrap();

    let files = vec![
        FileInfo {
            path: root.join("a.txt"),
            size: 12,
        },
        FileInfo {
            path: root.join("./a.txt"),
            size: 12,
        },
        FileInfo {
            path: root.join("b.txt"),
            size: 12,
        },
    ];

    let (groups, errors) = find_duplicates(&files, 1);
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].files.len(), 2);
    assert_eq!(
        groups[0]
            .files
            .iter()
            .filter(|path| *path == root.join("a.txt"))
            .count(),
        1
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn large_identical_files_are_duplicates() {
    let root = temp_root("large");
    let data = vec![b'x'; 100_000];
    fs::write(root.join("a.bin"), &data).unwrap();
    fs::write(root.join("b.bin"), &data).unwrap();

    let (files, errors) = walk_files(&[root.clone()]);
    assert!(errors.is_empty(), "{:?}", errors);
    let (groups, errors) = find_duplicates(&files, 1);
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].files.len(), 2);

    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn symlink_root_does_not_hide_target_root() {
    use std::os::unix::fs::symlink;

    let root = temp_root("symlink-root");
    fs::create_dir_all(root.join("dir")).unwrap();
    fs::write(root.join("dir/file.txt"), b"content").unwrap();
    let link = root.join("link");
    symlink(root.join("dir"), &link).unwrap();

    let (files, errors) = walk_files(&[link, root.join("dir")]);
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, root.join("dir/file.txt"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn find_duplicates_reports_missing_candidate() {
    let root = temp_root("missing-candidate");
    fs::write(root.join("a.txt"), b"same").unwrap();
    fs::write(root.join("b.txt"), b"same").unwrap();

    let files = vec![
        FileInfo {
            path: root.join("a.txt"),
            size: 4,
        },
        FileInfo {
            path: root.join("b.txt"),
            size: 4,
        },
        FileInfo {
            path: root.join("missing.txt"),
            size: 4,
        },
    ];

    let (groups, errors) = find_duplicates(&files, 1);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].files.len(), 2);
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("missing.txt"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn find_duplicates_reports_all_unreadable_candidates() {
    let root = temp_root("all-unreadable");
    let files = vec![
        FileInfo {
            path: root.join("missing-a.txt"),
            size: 4,
        },
        FileInfo {
            path: root.join("missing-b.txt"),
            size: 4,
        },
    ];

    let (groups, errors) = find_duplicates(&files, 1);
    assert!(groups.is_empty());
    assert_eq!(errors.len(), 2);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn walk_files_deduplicates_missing_root_spellings() {
    let root = temp_root("missing-root-spelling");
    let missing = root.join("missing");

    let (files, errors) = walk_files(&[missing.clone(), root.join("./missing")]);
    assert!(files.is_empty());
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("missing"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn walk_files_deduplicates_missing_root_spellings_through_existing_parent() {
    let root = temp_root("missing-parent-spelling");
    let missing = root.join("missing");

    let (files, errors) = walk_files(&[missing.clone(), root.join("nested/../missing")]);
    assert!(files.is_empty());
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("missing"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn find_duplicates_deduplicates_missing_candidate_spellings() {
    let root = temp_root("find-missing-spelling");
    let files = vec![
        FileInfo {
            path: root.join("missing.txt"),
            size: 4,
        },
        FileInfo {
            path: root.join("nested/../missing.txt"),
            size: 4,
        },
    ];

    let (groups, errors) = find_duplicates(&files, 1);
    assert!(groups.is_empty());
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("missing.txt"));

    let _ = fs::remove_dir_all(&root);
}
