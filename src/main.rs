//! Command-line interface.
//!
//! rsearch index <dir> [-o index.rsx]     index every .txt / .md file in a directory
//! rsearch search <query> [-i index.rsx] [-n 10]
//! rsearch shell [-i index.rsx]           interactive search
//! rsearch stats [-i index.rsx]

use std::env;
use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use rsearch::{parse, search, snippet, Index};

const USAGE: &str = "usage:
  rsearch index <dir> [-o index.rsx]     index .txt and .md files (first line = title)
  rsearch search <query> [-i index.rsx] [-n 10]
  rsearch shell [-i index.rsx]
  rsearch stats [-i index.rsx]

query syntax: words  +required  -excluded  \"exact phrase\"  prefix*";

struct Opts {
    positional: Vec<String>,
    index: PathBuf,
    out: PathBuf,
    limit: usize,
}

fn parse_args(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        positional: vec![],
        index: "index.rsx".into(),
        out: "index.rsx".into(),
        limit: 10,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-i" => o.index = it.next().ok_or("-i needs a path")?.into(),
            "-o" => o.out = it.next().ok_or("-o needs a path")?.into(),
            "-n" => {
                o.limit = it
                    .next()
                    .ok_or("-n needs a number")?
                    .parse()
                    .map_err(|_| "-n needs a number")?
            }
            _ => o.positional.push(a.clone()),
        }
    }
    Ok(o)
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_files(&path, out)?;
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("txt" | "md")
        ) {
            out.push(path);
        }
    }
    Ok(())
}

fn build(dir: &Path, out: &Path) -> Result<(), String> {
    let start = Instant::now();
    let mut files = Vec::new();
    collect_files(dir, &mut files).map_err(|e| format!("reading {}: {e}", dir.display()))?;
    files.sort();
    let mut idx = Index::new();
    for f in &files {
        let text = fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let mut lines = text.splitn(2, '\n');
        let title = lines.next().unwrap_or("").trim_start_matches('#').trim();
        let title = if title.is_empty() {
            f.file_stem().unwrap().to_string_lossy().into_owned()
        } else {
            title.into()
        };
        idx.add(&title, lines.next().unwrap_or(""));
    }
    idx.save(out)
        .map_err(|e| format!("writing {}: {e}", out.display()))?;
    let size = fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    println!(
        "indexed {} documents, {} terms -> {} ({} KB) in {:.0?}",
        idx.len(),
        idx.postings.len(),
        out.display(),
        size / 1024,
        start.elapsed()
    );
    Ok(())
}

fn run_query(idx: &Index, q: &str, limit: usize, color: bool) {
    let start = Instant::now();
    let query = parse(q);
    let hits = search(idx, &query, limit);
    let (open, close, dim, reset) = if color {
        ("\x1b[1;33m", "\x1b[0m", "\x1b[2m", "\x1b[0m")
    } else {
        ("[", "]", "", "")
    };
    println!(
        "{dim}{} result(s) in {:.2?}{reset}\n",
        hits.len(),
        start.elapsed()
    );
    for (rank, h) in hits.iter().enumerate() {
        let d = &idx.docs[h.doc as usize];
        println!(
            "{}. {}  {dim}(score {:.3}){reset}",
            rank + 1,
            d.title,
            h.score
        );
        println!("   {}\n", snippet(&d.body, &h.matched, 24, open, close));
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let opts = match parse_args(&args[1..]) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("error: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let color = io::stdout().is_terminal();
    let load =
        || Index::load(&opts.index).map_err(|e| format!("loading {}: {e}", opts.index.display()));

    let result = match cmd.as_str() {
        "index" => match opts.positional.first() {
            Some(dir) => build(Path::new(dir), &opts.out),
            None => Err("index needs a directory".into()),
        },
        "search" => {
            load().map(|idx| run_query(&idx, &opts.positional.join(" "), opts.limit, color))
        }
        "stats" => load().map(|idx| {
            println!("documents:    {}", idx.len());
            println!("unique terms: {}", idx.postings.len());
            println!("avg length:   {:.1} terms", idx.avg_len());
        }),
        "shell" => load().map(|idx| {
            println!(
                "{} documents loaded. Type a query (empty line to quit).",
                idx.len()
            );
            let stdin = io::stdin();
            loop {
                print!("search> ");
                io::stdout().flush().ok();
                let mut line = String::new();
                if stdin.lock().read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                    break;
                }
                run_query(&idx, line.trim(), opts.limit, color);
            }
        }),
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown command '{other}'")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
