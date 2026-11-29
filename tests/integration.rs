use dupefind::{find_duplicates, walk_files};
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
