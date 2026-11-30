use std::path::PathBuf;
use std::process;

use dupefind::{find_duplicates, format_json, format_text, walk_files, OutputFormat};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut min_size: u64 = 1;
    let mut format = OutputFormat::Text;
    let mut i = 1usize;

    while i < args.len() {
        let arg = args[i].clone();

        if arg == "--" {
            i += 1;
            while i < args.len() {
                roots.push(PathBuf::from(&args[i]));
                i += 1;
            }
            break;
        }

        // Only treat `key=value` forms as options when the argument is an option.
        // This allows paths such as `foo=bar.txt` to be scanned normally.
        if arg.starts_with('-') {
            if let Some((key, value)) = arg.split_once('=') {
                match key {
                    "-m" | "--min-size" => min_size = parse_min_size(value),
                    "--format" => format = parse_format(value),
                    _ => {
                        eprintln!("error: unknown option: {}", arg);
                        process::exit(2);
                    }
                }
                i += 1;
                continue;
            }
        }

        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("dupefind {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "-m" | "--min-size" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("error: --min-size requires a value");
                    process::exit(2);
                }
                min_size = parse_min_size(&args[i]);
            }
            "--format" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("error: --format requires a value");
                    process::exit(2);
                }
                format = parse_format(&args[i]);
            }
            arg if arg.starts_with("-m")
                && arg.len() > 2
                && arg[2..].bytes().all(|byte| byte.is_ascii_digit()) =>
            {
                min_size = parse_min_size(&arg[2..]);
            }
            arg if arg.starts_with('-') => {
                eprintln!("error: unknown option: {}", arg);
                process::exit(2);
            }
            _ => roots.push(PathBuf::from(&arg)),
        }
        i += 1;
    }

    if roots.is_empty() {
        roots.push(PathBuf::from("."));
    }

    let (files, mut errors) = walk_files(&roots);
    let (groups, hash_errors) = find_duplicates(&files, min_size);
    errors.extend(hash_errors);

    let output = match format {
        OutputFormat::Text => format_text(&groups, &errors),
        OutputFormat::Json => format_json(&groups, &errors),
    };
    print!("{}", output);

    if !errors.is_empty() {
        process::exit(1);
    }
}

fn parse_min_size(value: &str) -> u64 {
    match value.parse::<u64>() {
        Ok(value) => value,
        Err(_) => {
            eprintln!("error: invalid minimum size: {}", value);
            process::exit(2);
        }
    }
}

fn parse_format(value: &str) -> OutputFormat {
    match value {
        "text" => OutputFormat::Text,
        "json" => OutputFormat::Json,
        other => {
            eprintln!("error: unknown output format: {}", other);
            process::exit(2);
        }
    }
}

fn print_help() {
    println!(
        "dupefind - find duplicate files by size and content\n\nUSAGE:\n    dupefind [OPTIONS] [PATH...]\n\nARGS:\n    [PATH...]    Directories or files to scan (default: current directory)\n\nOPTIONS:\n    -m, --min-size <BYTES>    Minimum file size to consider (default: 1)\n        --format <text|json>   Output format (default: text)\n    -h, --help                Print help\n    -V, --version             Print version\n\nSymlinks are not followed. Files that cannot be read are reported in the\nscan results."
    );
}
