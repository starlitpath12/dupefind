# dupefind

`dupefind` is a Rust command-line tool for finding duplicate files in one or more directories. It groups files by size, hashes their contents to avoid unnecessary comparisons, and verifies exact byte equality before reporting a duplicate group.

## Features

- Recursively scans files and directories.
- Groups candidate files by size before hashing.
- Uses a fast non-cryptographic hash as a filter, then exact byte comparison.
- Reports reclaimable bytes for each duplicate group.
- Supports plain text and JSON output.
- Skips symbolic links and reports unreadable files instead of stopping.
- Does not modify or delete files.
- De-duplicates identical paths when the same location is provided more than once.

## Build

```sh
cargo build --release
```

The binary is written to `target/release/dupefind`.

## Usage

```sh
dupefind [OPTIONS] [PATH...]
```

If no path is given, the current directory is scanned.

Examples:

```sh
# Scan the current directory
dupefind

# Scan specific directories
dupefind ~/Pictures ~/Documents

# Ignore files smaller than 1 MiB and emit JSON
dupefind --min-size 1048576 --format json .
```

Options:

- `-m, --min-size <BYTES>`: minimum file size to consider. Default: `1`.
- `--format <text|json>`: output format. Default: `text`.
- `-h, --help`: print help.
- `-V, --version`: print version.

## Output

Text output lists each duplicate group with its size, file count, redundant file count, and paths. JSON output contains `groups`, `reclaimableBytes`, and `errors`.

## Testing

```sh
cargo test
```

## Safety and limitations

`dupefind` is read-only. It never deletes files. Its hash is only a filter; exact byte comparison prevents false positives from hash collisions. Symbolic links are skipped. Files that cannot be read are reported and cause a non-zero exit status.
