use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use clap::Parser;
use music_compiler::{
    analyze, expand_repeats, link, load, render_wav, write_pdf, DEFAULT_SAMPLE_RATE
};

#[derive(Parser, Debug)]
#[command(name = "music_compiler", about = "Compile a score directory to audio")]
struct Args {
    /** Score directory containing main.score and part files. */
    input: PathBuf,

    /** Sample bank directory. Default: <crate root>/assets/filtered. */
    #[arg(long = "bank")]
    bank: Option<PathBuf>,

    /** Write PDF (via LilyPond) instead of WAV. */
    #[arg(long = "pdf-only")]
    pdf_only: bool
}

fn default_bank() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/filtered")
}

fn main() -> ExitCode {
    let args = Args::parse();
    let started = Instant::now();

    println!("Loading project...");
    let project = match load(&args.input) {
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

    if args.pdf_only {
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

    let out = args.input.join("out.wav");
    let bank = args.bank.unwrap_or_else(default_bank);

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
