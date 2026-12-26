use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    pub path: PathBuf,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateGroup {
    pub size: u64,
    pub files: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Text,
    Json,
}

pub fn walk_files(roots: &[PathBuf]) -> (Vec<FileInfo>, Vec<String>) {
    let mut files = Vec::new();
    let mut errors = Vec::new();
    let mut seen_errors = HashSet::new();

    // Roots that resolve to the same location should not be traversed more
    // than once. This avoids repeated work and duplicate error reports while
    // leaving partially overlapping roots to be handled below.
    let mut seen_roots = HashSet::new();
    for root in roots {
        // A symbolic link is never traversed, so it must not be treated as
        // the same root as its target. Otherwise a symlink supplied before the
        // target would suppress scanning the target entirely.
        let is_symlink = fs::symlink_metadata(root)
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or(false);
        if is_symlink {
            collect_root(root, &mut files, &mut errors, &mut seen_errors);
            continue;
        }

        if !seen_roots.insert(path_identity(root)) {
            continue;
        }
        collect_root(root, &mut files, &mut errors, &mut seen_errors);
    }

    // The same location can be supplied through overlapping roots using different
    // spellings (for example `dir` and `dir/.`). Canonicalize only for identity
    // tracking so those files are not reported as duplicates of themselves,
    // while the paths shown in the output remain unchanged.
    let mut seen_paths = HashSet::new();
    files.retain(|file| seen_paths.insert(path_identity(&file.path)));

    (files, errors)
}

fn collect_root(
    root: &Path,
    files: &mut Vec<FileInfo>,
    errors: &mut Vec<String>,
    seen_errors: &mut HashSet<(PathBuf, String)>,
) {
    match fs::symlink_metadata(root) {
        Ok(meta) => {
            // Symlinks are skipped consistently, including when supplied as roots.
            if meta.file_type().is_symlink() {
            } else if meta.is_dir() {
                walk_dir(root, files, errors, seen_errors);
            } else if meta.is_file() {
                files.push(FileInfo {
                    path: root.to_path_buf(),
                    size: meta.len(),
                });
            } else {
                push_error(
                    errors,
                    seen_errors,
                    root,
                    "not a regular file or directory",
                );
            }
        }
        Err(err) => push_error(errors, seen_errors, root, &err.to_string()),
    }
}

fn walk_dir(
    dir: &Path,
    files: &mut Vec<FileInfo>,
    errors: &mut Vec<String>,
    seen_errors: &mut HashSet<(PathBuf, String)>,
) {
    match fs::read_dir(dir) {
        Ok(entries) => {
            let mut entries: Vec<_> = entries.collect();
            entries.sort_by_key(|entry| {
                entry
                    .as_ref()
                    .map(|entry| entry.file_name())
                    .unwrap_or_default()
            });

            for entry in entries {
                match entry {
                    Ok(e) => {
                        let path = e.path();
                        match fs::symlink_metadata(&path) {
                            Ok(meta) => {
                                if meta.file_type().is_symlink() {
                                    // Skip symlinks to avoid cycles and surprising results.
                                } else if meta.is_dir() {
                                    walk_dir(&path, files, errors, seen_errors);
                                } else if meta.is_file() {
                                    files.push(FileInfo {
                                        path,
                                        size: meta.len(),
                                    });
                                } else {
                                    push_error(
                                        errors,
                                        seen_errors,
                                        &path,
                                        "not a regular file or directory",
                                    );
                                }
                            }
                            Err(err) => {
                                push_error(errors, seen_errors, &path, &err.to_string())
                            }
                        }
                    }
                    Err(err) => push_error(errors, seen_errors, dir, &err.to_string()),
                }
            }
        }
        Err(err) => push_error(errors, seen_errors, dir, &err.to_string()),
    }
}

fn push_error(
    errors: &mut Vec<String>,
    seen_errors: &mut HashSet<(PathBuf, String)>,
    path: &Path,
    detail: &str,
) {
    let message = format!("{}: {}", path.display(), detail);
    // Use the canonical path identity for deduplication while preserving the path
    // originally supplied by the caller in the reported message.
    let key = (path_identity(path), detail.to_string());
    if seen_errors.insert(key) {
        errors.push(message);
    }
}

fn path_identity(path: &Path) -> PathBuf {
    if let Ok(canonical) = path.canonicalize() {
        return canonical;
    }

    // For missing paths, canonicalize the nearest existing ancestor. This keeps
    // different spellings of the same missing location (including paths that
    // traverse an existing directory through `.` or `..`) from being treated as
    // distinct identities, while still normalizing any remaining components.
    let mut ancestor = path;
    while let Some(parent) = ancestor.parent() {
        if let Ok(canonical_ancestor) = parent.canonicalize() {
            if let Ok(remainder) = path.strip_prefix(parent) {
                return lexical_normalize(&canonical_ancestor.join(remainder));
            }
        }
        if parent == ancestor {
            break;
        }
        ancestor = parent;
    }

    lexical_normalize(path)
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    normalized.push(component.as_os_str());
                }
            }
            _ => normalized.push(component.as_os_str()),
        }
    }
    normalized
}

pub fn find_duplicates(
    files: &[FileInfo],
    min_size: u64,
) -> (Vec<DuplicateGroup>, Vec<String>) {
    let mut errors = Vec::new();

    // Keep the same path-identity deduplication as walk_files so callers that
    // supply overlapping roots or repeated paths do not create self-duplicates.
    let mut seen_paths = HashSet::new();
    let files: Vec<&FileInfo> = files
        .iter()
        .filter(|file| seen_paths.insert(path_identity(&file.path)))
        .collect();

    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for file in files {
        if file.size >= min_size {
            by_size.entry(file.size).or_default().push(file.path.clone());
        }
    }

    let mut groups = Vec::new();

    let mut size_groups: Vec<(u64, Vec<PathBuf>)> = by_size.into_iter().collect();
    size_groups.sort_by_key(|(size, _)| *size);
    for (size, mut paths) in size_groups {
        if paths.len() < 2 {
            continue;
        }
        paths.sort();

        let mut by_hash: HashMap<u64, Vec<PathBuf>> = HashMap::new();
        for path in paths {
            match file_hash(&path) {
                Ok(hash) => by_hash.entry(hash).or_default().push(path),
                Err(err) => errors.push(format!("{}: {}", path.display(), err)),
            }
        }

        let mut hash_groups: Vec<(u64, Vec<PathBuf>)> = by_hash.into_iter().collect();
        hash_groups.sort_by_key(|(hash, _)| *hash);
        for (_hash, candidates) in hash_groups {
            if candidates.len() < 2 {
                continue;
            }
            for mut exact in partition_exact(candidates, &mut errors) {
                if exact.len() >= 2 {
                    exact.sort();
                    groups.push(DuplicateGroup {
                        size,
                        files: exact,
                    });
                }
            }
        }
    }

    groups.sort_by(|a, b| {
        b.size
            .cmp(&a.size)
            .then_with(|| a.files.first().cmp(&b.files.first()))
    });

    // Diagnostics are only useful once. Repeated paths are already removed
    // above, but keep this final guard so no duplicate diagnostic survives.
    let mut seen_errors = HashSet::new();
    errors.retain(|error| seen_errors.insert(error.clone()));

    (groups, errors)
}

fn file_hash(path: &Path) -> std::io::Result<u64> {
    use std::hash::Hasher;
    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = read_full(&mut reader, &mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.write(&buffer[..read]);
    }
    Ok(hasher.finish())
}

fn partition_exact(paths: Vec<PathBuf>, errors: &mut Vec<String>) -> Vec<Vec<PathBuf>> {
    let mut groups: Vec<Vec<PathBuf>> = Vec::new();

    for path in paths {
        // A file that cannot be read cannot be verified as a duplicate.
        if let Err(error) = files_equal(&path, &path) {
            errors.push(error);
            continue;
        }

        let mut placed = false;
        let mut skip = false;
        let mut index = 0;
        while index < groups.len() && !placed && !skip {
            // Remove representatives that have become unreadable. Their peers,
            // if any, are identical to one another and remain grouped.
            while !groups[index].is_empty() {
                match files_equal(&groups[index][0], &groups[index][0]) {
                    Ok(_) => break,
                    Err(error) => {
                        errors.push(error);
                        groups[index].remove(0);
                    }
                }
            }

            if groups[index].is_empty() {
                groups.remove(index);
                continue;
            }

            match files_equal(&groups[index][0], &path) {
                Ok(true) => {
                    groups[index].push(path.clone());
                    placed = true;
                }
                Ok(false) => {
                    index += 1;
                }
                Err(error) => {
                    // The candidate was verified as readable before partitioning,
                    // but it may have become unreadable since then. In that case
                    // report the candidate's own diagnostic and skip it. Otherwise
                    // the failure belongs to the representative, which is removed
                    // so its peers can remain grouped.
                    match files_equal(&path, &path) {
                        Err(candidate_error) => {
                            errors.push(candidate_error);
                            skip = true;
                        }
                        Ok(_) => {
                            // The candidate is readable, so the comparison
                            // failure belongs to the representative. Re-check
                            // the representative to report its current
                            // diagnostic, falling back to the original error
                            // if it has become readable again.
                            let representative_error = match files_equal(
                                &groups[index][0],
                                &groups[index][0],
                            ) {
                                Err(representative_error) => representative_error,
                                Ok(_) => error,
                            };
                            errors.push(representative_error);
                            groups[index].remove(0);
                            if groups[index].is_empty() {
                                groups.remove(index);
                            }
                        }
                    }
                }
            }
        }

        if skip {
            continue;
        }

        if !placed {
            groups.push(vec![path]);
        }
    }

    groups
}

fn files_equal(a: &Path, b: &Path) -> Result<bool, String> {
    // A quick size check avoids reading files whose lengths already differ.
    let size_a = fs::metadata(a)
        .map_err(|err| format!("{}: {}", a.display(), err))?
        .len();
    let size_b = fs::metadata(b)
        .map_err(|err| format!("{}: {}", b.display(), err))?
        .len();
    if size_a != size_b {
        return Ok(false);
    }

    let mut ra = BufReader::with_capacity(64 * 1024, File::open(a)
        .map_err(|err| format!("{}: {}", a.display(), err))?);
    let mut rb = BufReader::with_capacity(64 * 1024, File::open(b)
        .map_err(|err| format!("{}: {}", b.display(), err))?);
    let mut ba = [0u8; 64 * 1024];
    let mut bb = [0u8; 64 * 1024];
    loop {
        // Read each buffer to completion so both sides use the same chunk
        // size; a short read is not a content difference.
        let na = read_full(&mut ra, &mut ba)
            .map_err(|err| format!("{}: {}", a.display(), err))?;
        let nb = read_full(&mut rb, &mut bb)
            .map_err(|err| format!("{}: {}", b.display(), err))?;
        if na != nb {
            return Ok(false);
        }
        if na == 0 {
            return Ok(true);
        }
        if ba[..na] != bb[..nb] {
            return Ok(false);
        }
    }
}

fn read_full<R: Read>(reader: &mut R, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut total = 0;
    while total < buf.len() {
        match reader.read(&mut buf[total..]) {
            Ok(0) => break,
            Ok(read) => total += read,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
    Ok(total)
}

pub fn reclaimable_bytes(groups: &[DuplicateGroup]) -> u64 {
    groups.iter().fold(0u64, |total, group| {
        total.saturating_add(
            group
                .size
                .saturating_mul(group.files.len().saturating_sub(1) as u64),
        )
    })
}

pub fn format_text(groups: &[DuplicateGroup], errors: &[String]) -> String {
    let mut output = String::new();

    if groups.is_empty() {
        output.push_str("No duplicate files found.\n");
    } else {
        let redundant: usize = groups
            .iter()
            .map(|group| group.files.len().saturating_sub(1))
            .sum();
        output.push_str(&format!(
            "Found {} duplicate group(s) ({} redundant file(s), {} bytes reclaimable)\n\n",
            groups.len(),
            redundant,
            reclaimable_bytes(groups)
        ));
        for group in groups {
            output.push_str(&format!(
                "Size: {} bytes ({} files, {} redundant)\n",
                group.size,
                group.files.len(),
                group.files.len().saturating_sub(1)
            ));
            for path in &group.files {
                output.push_str(&format!("  {}\n", path.display()));
            }
            output.push('\n');
        }
    }

    if !errors.is_empty() {
        output.push_str(&format!(
            "Skipped {} file(s) due to errors:\n",
            errors.len()
        ));
        for error in errors {
            output.push_str(&format!("  {}\n", error));
        }
    }

    output
}

pub fn format_json(groups: &[DuplicateGroup], errors: &[String]) -> String {
    let mut output = String::new();
    output.push_str("{\n");
    output.push_str("  \"groups\": [\n");

    for (group_index, group) in groups.iter().enumerate() {
        if group_index > 0 {
            output.push_str(",\n");
        }
        output.push_str(&format!(
            "    {\"size\": {}, \"files\": [",
            group.size
        ));
        for (file_index, path) in group.files.iter().enumerate() {
            if file_index > 0 {
                output.push(',');
            }
            output.push_str(&format!("\"{}\"", json_escape(&path.to_string_lossy())));
        }
        output.push_str("]}");
    }

    output.push_str("\n  ],\n");
    output.push_str(&format!(
        "  \"reclaimableBytes\": {},\n",
        reclaimable_bytes(groups)
    ));
    output.push_str("  \"errors\": [");
    for (index, error) in errors.iter().enumerate() {
        if index > 0 {
            output.push(',');
        }
        output.push_str(&format!("\"{}\"", json_escape(error)));
    }
    output.push_str("]\n}\n");

    output
}

fn json_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                escaped.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => escaped.push(c),
        }
    }
    escaped
}
