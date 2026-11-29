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
        match args[i].as_str() {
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
                match args[i].parse::<u64>() {
                    Ok(value) => min_size = value,
                    Err(_) => {
                        eprintln!("error: invalid minimum size: {}", args[i]);
                        process::exit(2);
                    }
                }
            }
            "--format" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("error: --format requires a value");
                    process::exit(2);
                }
                match args[i].as_str() {
                    "text" => format = OutputFormat::Text,
                    "json" => format = OutputFormat::Json,
                    other => {
                        eprintln!("error: unknown output format: {}", other);
                        process::exit(2);
                    }
                }
            }
            "--" => {
                i += 1;
                while i < args.len() {
                    roots.push(PathBuf::from(&args[i]));
                    i += 1;
                }
                break;
            }
            arg if arg.starts_with('-') => {
                eprintln!("error: unknown option: {}", arg);
                process::exit(2);
            }
            _ => roots.push(PathBuf::from(&args[i])),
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

fn print_help() {
    println!(
        "dupefind - find duplicate files by size and content\n\nUSAGE:\n    dupefind [OPTIONS] [PATH...]\n\nARGS:\n    [PATH...]    Directories or files to scan (default: current directory)\n\nOPTIONS:\n    -m, --min-size <BYTES>    Minimum file size to consider (default: 1)\n        --format <text|json>   Output format (default: text)\n    -h, --help                Print help\n    -V, --version             Print version\n\nSymlinks are not followed. Files that cannot be read are reported in the\nscan results."
    );
}
