use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use clap::Parser;
use directories::ProjectDirs;
use music_compiler::{
    analyze, expand_repeats, link, load, render_wav, write_pdf, DEFAULT_SAMPLE_RATE
};

const LANGUAGE_DOC: &str = include_str!("../docs/language.md");
const PDF_DOC: &str = include_str!("../docs/pdf-compliation.md");
const README_DOC: &str = include_str!("../README.md");

const INIT_FILES: &[(&str, &str)] = &[
    ("main.score", include_str!("../examples/init/main.score")),
    (
        "piano-left.score",
        include_str!("../examples/init/piano-left.score")
    ),
    (
        "piano-right.score",
        include_str!("../examples/init/piano-right.score")
    ),
    ("score.jsonc", include_str!("../examples/init/score.jsonc")),
];

#[derive(Parser, Debug)]
#[command(name = "musc", about = "Compile a score directory to audio")]
struct Args {
    /** Score directory containing main.score and part files. */
    input: Option<PathBuf>,

    /** Sample bank directory. Default: <crate root>/assets/filtered. */
    #[arg(long = "bank")]
    bank: Option<PathBuf>,

    /** Write PDF (via LilyPond) instead of WAV. */
    #[arg(long = "pdf")]
    pdf: bool,

    /** Install bundled documentation into the user data directory. */
    #[arg(long = "setup")]
    setup: bool,

    /** Initialize <dir> with a starter score project. */
    #[arg(long = "init", value_name = "DIR")]
    init: Option<PathBuf>,
}

fn default_bank() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/filtered")
}

/** Stable per-user data directory for musc. */
fn musc_data_dir() -> Result<PathBuf, String> {
    ProjectDirs::from("", "", "musc")
        .map(|dirs| dirs.data_dir().to_path_buf())
        .ok_or_else(|| "could not determine user data directory".to_string())
}

fn run_setup() -> ExitCode {
    let data_dir = match musc_data_dir() {
        Ok(dir) => dir,
        Err(err) => {
            eprintln!("Error: {err}");
            return ExitCode::FAILURE;
        }
    };
    let docs_dir = data_dir.join("docs");

    if let Err(err) = fs::create_dir_all(&docs_dir) {
        eprintln!("Error: failed to create {}: {err}", docs_dir.display());
        return ExitCode::FAILURE;
    }

    let files = [
        ("language.md", LANGUAGE_DOC),
        ("pdf-compliation.md", PDF_DOC),
        ("README.md", README_DOC),
    ];
    for (name, contents) in files {
        let path = docs_dir.join(name);
        if let Err(err) = fs::write(&path, contents) {
            eprintln!("Error: failed to write {}: {err}", path.display());
            return ExitCode::FAILURE;
        }
    }

    println!("Installed docs to {}", docs_dir.display());
    ExitCode::SUCCESS
}

fn run_init(dir: PathBuf) -> ExitCode {
    if let Err(err) = fs::create_dir_all(&dir) {
        eprintln!("Error: failed to create {}: {err}", dir.display());
        return ExitCode::FAILURE;
    }

    for (name, _) in INIT_FILES {
        let path = dir.join(name);
        if path.exists() {
            eprintln!("Error: {} already exists", path.display());
            return ExitCode::FAILURE;
        }
    }

    for (name, contents) in INIT_FILES {
        let path = dir.join(name);
        if let Err(err) = fs::write(&path, contents) {
            eprintln!("Error: failed to write {}: {err}", path.display());
            return ExitCode::FAILURE;
        }
    }

    println!("Initialized score project in {}", dir.display());
    ExitCode::SUCCESS
}

fn run_compile(input: PathBuf, bank: Option<PathBuf>, pdf: bool) -> ExitCode {
    let started = Instant::now();

    println!("Loading project...");
    let project = match load(&input) {
        Ok(project) => project,
        Err(err) => {
            eprintln!("Error: {err}");
            return ExitCode::FAILURE;
        }
    };

    println!("Linking parts...");
    let linked = match link(project) {
        Ok(linked) => linked,
        Err(err) => {
            eprintln!("Error: {err}");
            return ExitCode::FAILURE;
        }
    };

    if pdf {
        println!("Writing PDF...");
        return match write_pdf(&linked) {
            Ok(paths) => {
                let joined = paths
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                println!(
                    "Wrote {} in {:.2} seconds",
                    joined,
                    started.elapsed().as_secs_f64()
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("Error: {err}");
                ExitCode::FAILURE
            }
        };
    }

    let out = input.join("out.wav");
    let bank = bank.unwrap_or_else(default_bank);

    println!("Analyzing events...");
    let expanded = match expand_repeats(linked) {
        Ok(expanded) => expanded,
        Err(err) => {
            eprintln!("Error: {err}");
            return ExitCode::FAILURE;
        }
    };

    let events = match analyze(expanded) {
        Ok(events) => events,
        Err(err) => {
            eprintln!("Error: {err}");
            return ExitCode::FAILURE;
        }
    };

    println!("Rendering audio...");
    match render_wav(&events, &bank, &out, DEFAULT_SAMPLE_RATE) {
        Ok(()) => {
            println!(
                "Compiled to {} ({} events in {:.2} seconds)",
                out.display(),
                events.events.len(),
                started.elapsed().as_secs_f64()
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args = Args::parse();

    if args.setup {
        return run_setup();
    }

    if let Some(dir) = args.init {
        return run_init(dir);
    }

    let Some(input) = args.input else {
        eprintln!("Error: missing score directory (or use `musc --setup` / `musc --init <dir>`)");
        return ExitCode::FAILURE;
    };
    run_compile(input, args.bank, args.pdf)
}
