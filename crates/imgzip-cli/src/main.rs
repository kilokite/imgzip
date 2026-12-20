use clap::{Parser, Subcommand};
use imgzip_core::{
    discover_images_in_dir, pack_files, ArchiveReader, ChromaMode, ExtractOptions,
    OutputImageFormat, PackOptions, ProgressEvent, ProgressPhase, QualityPreset,
};
use indicatif::{ProgressBar, ProgressStyle};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;

#[derive(Parser, Debug)]
#[command(
    name = "imgzip",
    version,
    about = "High-ratio video-based archive compression for continuous photo sequences",
    long_about = "Compress large sequences of continuous or visually similar photos into a single random-access .imgz archive using AV1 inter-frame prediction or bit-exact lossless delta coding, while preserving EXIF and ICC metadata."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Compress a directory or list of photos into an .imgz archive
    Pack {
        /// Input photo directory or one or more image files
        #[arg(required = true)]
        inputs: Vec<PathBuf>,

        /// Output .imgz archive path (defaults to <input_name>.imgz for single directory)
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Compression preset: fast, balanced, high, ultra, lossless
        #[arg(short, long, default_value = "balanced")]
        preset: String,

        /// Optional quality override (1..=100, higher = better visual quality)
        #[arg(short, long)]
        quality: Option<u8>,

        /// Optional AV1 encoder speed preset (0..=10, higher = faster)
        #[arg(long)]
        speed: Option<u8>,

        /// Optional chroma subsampling override: yuv420, yuv444
        #[arg(long)]
        chroma: Option<String>,

        /// Max frames per independent closed-GOP chunk (1..=512)
        #[arg(long, default_value_t = 48)]
        gop: u32,

        /// Reorder photos inside each resolution bucket by visual similarity
        #[arg(long)]
        smart_sort: bool,

        /// Strip EXIF and ICC metadata instead of preserving them
        #[arg(long)]
        no_metadata: bool,

        /// Do not recursively scan subdirectories
        #[arg(long)]
        no_recursive: bool,

        /// Number of worker threads (defaults to CPU cores)
        #[arg(short = 'j', long)]
        threads: Option<usize>,

        /// Zstd compression level (1..=19) for metadata and lossless chunks
        #[arg(long, default_value_t = 6)]
        zstd_level: i32,

        /// Output result as JSON
        #[arg(long)]
        json: bool,

        /// Suppress progress output
        #[arg(long)]
        quiet: bool,
    },

    /// Extract all photos from an .imgz archive to a directory
    Unpack {
        /// Input .imgz archive file
        archive: PathBuf,

        /// Destination directory (defaults to ./<archive_stem>)
        output: Option<PathBuf>,

        /// Output image format: original, jpeg, png, webp, bmp, tiff
        #[arg(short, long, default_value = "original")]
        format: String,

        /// JPEG quality (1..=100) when encoding JPEG outputs
        #[arg(long, default_value_t = 92)]
        jpeg_quality: u8,

        /// Do not re-inject stored EXIF and ICC metadata
        #[arg(long)]
        no_metadata: bool,

        /// Do not restore original file modification timestamps
        #[arg(long)]
        no_mtime: bool,

        /// Refuse to overwrite existing files
        #[arg(long)]
        no_overwrite: bool,

        /// Number of worker threads (defaults to CPU cores)
        #[arg(short = 'j', long)]
        threads: Option<usize>,

        /// Output result as JSON
        #[arg(long)]
        json: bool,

        /// Suppress progress output
        #[arg(long)]
        quiet: bool,
    },

    /// Fast random-access extraction of one or more specific photos
    Extract {
        /// Input .imgz archive file
        archive: PathBuf,

        /// One or more archive entry names to extract
        #[arg(required = true)]
        entries: Vec<String>,

        /// Output file path (for single entry; use '-' for stdout) or output directory
        #[arg(short, long)]
        output: PathBuf,

        /// Output image format: original, jpeg, png, webp, bmp, tiff
        #[arg(short, long, default_value = "original")]
        format: String,

        /// JPEG quality (1..=100) when encoding JPEG outputs
        #[arg(long, default_value_t = 92)]
        jpeg_quality: u8,

        /// Do not re-inject stored EXIF and ICC metadata
        #[arg(long)]
        no_metadata: bool,

        /// Do not restore original file modification timestamps
        #[arg(long)]
        no_mtime: bool,

        /// Refuse to overwrite existing files
        #[arg(long)]
        no_overwrite: bool,
    },

    /// List photos stored inside an .imgz archive without decoding video streams
    #[command(alias = "ls")]
    List {
        /// Input .imgz archive file
        archive: PathBuf,

        /// Optional case-insensitive substring filter on entry names
        #[arg(long)]
        filter: Option<String>,

        /// Output entries as JSON
        #[arg(long)]
        json: bool,
    },

    /// Show detailed compression statistics and bucket layout of an .imgz archive
    Info {
        /// Input .imgz archive file
        archive: PathBuf,

        /// Output info as JSON
        #[arg(long)]
        json: bool,
    },

    /// Verify CRC32 integrity of every chunk, alpha stream, metadata blob, and index
    Verify {
        /// Input .imgz archive file
        archive: PathBuf,

        /// Output verification report as JSON
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Commands::Pack {
            inputs,
            output,
            preset,
            quality,
            speed,
            chroma,
            gop,
            smart_sort,
            no_metadata,
            no_recursive,
            threads,
            zstd_level,
            json,
            quiet,
        } => {
            let parsed_preset: QualityPreset = preset.parse().map_err(|e| format!("{e}"))?;
            let parsed_chroma = match chroma {
                Some(c) => match c.trim().to_ascii_lowercase().as_str() {
                    "yuv420" | "420" => Some(ChromaMode::Yuv420),
                    "yuv444" | "444" => Some(ChromaMode::Yuv444),
                    other => {
                        return Err(format!(
                            "unknown chroma '{other}', expected yuv420 or yuv444"
                        ));
                    }
                },
                None => None,
            };

            let options = PackOptions {
                preset: parsed_preset,
                quality,
                speed,
                chroma: parsed_chroma,
                gop_size: gop,
                smart_sort,
                preserve_metadata: !no_metadata,
                threads,
                zstd_level,
            };
            options.validate().map_err(|e| format!("{e}"))?;

            let output_path = resolve_pack_output(&inputs, output)?;
            let files = collect_input_files(&inputs, !no_recursive)?;
            if files.is_empty() {
                return Err("no supported image files found in input(s)".to_string());
            }

            let show_progress = !json && !quiet;
            let bar_holder = Mutex::new(None::<(ProgressPhase, ProgressBar)>);
            let progress_cb = |ev: ProgressEvent| {
                if !show_progress {
                    return;
                }
                let Ok(mut guard) = bar_holder.lock() else {
                    return;
                };
                let needs_new = guard.as_ref().is_none_or(|(p, _)| *p != ev.phase);
                if needs_new {
                    if let Some((_, old)) = guard.take() {
                        old.finish_and_clear();
                    }
                    let pb = if ev.total > 0 {
                        let pb = ProgressBar::new(ev.total as u64);
                        pb.set_style(
                            ProgressStyle::with_template(
                                "{prefix:>10.cyan.bold} [{bar:32.green/dim}] {pos}/{len} ({eta}) {msg}",
                            )
                            .unwrap()
                            .progress_chars("=> "),
                        );
                        pb
                    } else {
                        let pb = ProgressBar::new_spinner();
                        pb.set_style(
                            ProgressStyle::with_template("{prefix:>10.cyan.bold} {spinner} {msg}")
                                .unwrap(),
                        );
                        pb
                    };
                    pb.set_prefix(phase_label(ev.phase));
                    *guard = Some((ev.phase, pb));
                }
                if let Some((_, pb)) = guard.as_ref() {
                    if ev.total > 0 {
                        pb.set_length(ev.total as u64);
                        pb.set_position(ev.completed as u64);
                    }
                    if let Some(item) = ev.item {
                        pb.set_message(item);
                    }
                }
            };

            let report = pack_files(
                &files,
                &output_path,
                options,
                if show_progress {
                    Some(&progress_cb)
                } else {
                    None
                },
            )
            .map_err(|e| format!("{e}"))?;

            if let Ok(mut guard) = bar_holder.lock() {
                if let Some((_, pb)) = guard.take() {
                    pb.finish_and_clear();
                }
            }

            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
                );
            } else if !quiet {
                let secs = (report.elapsed_ms as f64) / 1000.0;
                let fps = if secs > 0.0 {
                    report.photo_count as f64 / secs
                } else {
                    0.0
                };
                println!(
                    "Packed {} photos -> {}",
                    report.photo_count,
                    output_path.display()
                );
                println!(
                    "  Size    : {} -> {} ({:.1}% saved, ratio {:.2}x)",
                    format_bytes(report.original_total_bytes),
                    format_bytes(report.archive_total_bytes),
                    report.space_savings_percent,
                    if report.archive_total_bytes > 0 {
                        report.original_total_bytes as f64 / report.archive_total_bytes as f64
                    } else {
                        1.0
                    }
                );
                println!(
                    "  Layout  : {} bucket(s), {} chunk(s)",
                    report.bucket_count, report.chunk_count
                );
                println!("  Elapsed : {:.2}s ({:.1} photos/s)", secs, fps);
            }

            Ok(())
        }

        Commands::Unpack {
            archive,
            output,
            format,
            jpeg_quality,
            no_metadata,
            no_mtime,
            no_overwrite,
            threads,
            json,
            quiet,
        } => {
            let parsed_fmt: OutputImageFormat = format.parse().map_err(|e| format!("{e}"))?;
            let options = ExtractOptions {
                format: parsed_fmt,
                jpeg_quality,
                preserve_metadata: !no_metadata,
                preserve_mtime: !no_mtime,
                overwrite: !no_overwrite,
                threads,
            };
            options.validate().map_err(|e| format!("{e}"))?;

            let out_dir = output.unwrap_or_else(|| {
                let stem = archive
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("extracted");
                PathBuf::from(stem)
            });

            let reader = ArchiveReader::open(&archive).map_err(|e| format!("{e}"))?;
            let show_progress = !json && !quiet;
            let pb = if show_progress {
                let pb = ProgressBar::new(reader.entries().len() as u64);
                pb.set_style(
                    ProgressStyle::with_template(
                        "{prefix:>10.cyan.bold} [{bar:32.green/dim}] {pos}/{len} ({eta}) {msg}",
                    )
                    .unwrap()
                    .progress_chars("=> "),
                );
                pb.set_prefix("Extracting");
                Some(pb)
            } else {
                None
            };

            let progress_cb = |ev: ProgressEvent| {
                if let Some(pb) = &pb {
                    pb.set_position(ev.completed as u64);
                    if let Some(item) = ev.item {
                        pb.set_message(item);
                    }
                }
            };

            let report = reader
                .extract_all(
                    &out_dir,
                    &options,
                    if show_progress {
                        Some(&progress_cb)
                    } else {
                        None
                    },
                )
                .map_err(|e| format!("{e}"))?;

            if let Some(pb) = pb {
                pb.finish_and_clear();
            }

            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
                );
            } else if !quiet {
                let secs = (report.elapsed_ms as f64) / 1000.0;
                println!(
                    "Extracted {} photos ({}) -> {} in {:.2}s",
                    report.extracted_count,
                    format_bytes(report.total_output_bytes),
                    out_dir.display(),
                    secs
                );
            }

            Ok(())
        }

        Commands::Extract {
            archive,
            entries,
            output,
            format,
            jpeg_quality,
            no_metadata,
            no_mtime,
            no_overwrite,
        } => {
            let parsed_fmt: OutputImageFormat = format.parse().map_err(|e| format!("{e}"))?;
            let options = ExtractOptions {
                format: parsed_fmt,
                jpeg_quality,
                preserve_metadata: !no_metadata,
                preserve_mtime: !no_mtime,
                overwrite: !no_overwrite,
                threads: None,
            };
            options.validate().map_err(|e| format!("{e}"))?;

            let reader = ArchiveReader::open(&archive).map_err(|e| format!("{e}"))?;

            if entries.len() == 1 && output.as_os_str() == "-" {
                let bytes = reader
                    .extract_entry_bytes(&entries[0], &options)
                    .map_err(|e| format!("{e}"))?;
                io::stdout()
                    .write_all(&bytes)
                    .map_err(|e| format!("failed to write to stdout: {e}"))?;
                return Ok(());
            }

            let treat_as_dir = entries.len() > 1
                || output.is_dir()
                || output
                    .to_str()
                    .is_some_and(|s| s.ends_with('/') || s.ends_with('\\'));

            if treat_as_dir {
                std::fs::create_dir_all(&output).map_err(|e| format!("{e}"))?;
                for name in &entries {
                    let entry = reader
                        .get_entry(name)
                        .ok_or_else(|| format!("entry not found: '{name}'"))?;
                    let mut dest = output.clone();
                    for seg in entry.name.split('/') {
                        dest.push(seg);
                    }
                    if options.format != OutputImageFormat::Original {
                        let resolved = options.format.resolve(entry.orig_format);
                        dest.set_extension(resolved.extension());
                    }
                    let written = reader
                        .extract_entry_to_file(&entry.name, &dest, &options)
                        .map_err(|e| format!("{e}"))?;
                    println!(
                        "Extracted {} ({}) -> {}",
                        entry.name,
                        format_bytes(written as u64),
                        dest.display()
                    );
                }
            } else {
                let name = &entries[0];
                let written = reader
                    .extract_entry_to_file(name, &output, &options)
                    .map_err(|e| format!("{e}"))?;
                println!(
                    "Extracted {} ({}) -> {}",
                    name,
                    format_bytes(written as u64),
                    output.display()
                );
            }

            Ok(())
        }

        Commands::List {
            archive,
            filter,
            json,
        } => {
            let reader = ArchiveReader::open(&archive).map_err(|e| format!("{e}"))?;
            let filter_lower = filter.map(|f| f.to_ascii_lowercase());
            let entries: Vec<_> = reader
                .entries()
                .iter()
                .filter(|e| {
                    filter_lower
                        .as_ref()
                        .is_none_or(|f| e.name.to_ascii_lowercase().contains(f))
                })
                .collect();

            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&entries).map_err(|e| e.to_string())?
                );
            } else {
                println!(
                    "{:<40} {:>11} {:>6} {:>10} {:>6} {:>8}",
                    "NAME", "DIMENSIONS", "FMT", "ORIG SIZE", "ALPHA", "META"
                );
                println!("{}", "-".repeat(87));
                for e in &entries {
                    let dims = format!("{}x{}", e.orig_width, e.orig_height);
                    let meta = match (e.exif_blob_id.is_some(), e.icc_blob_id.is_some()) {
                        (true, true) => "EXIF+ICC",
                        (true, false) => "EXIF",
                        (false, true) => "ICC",
                        (false, false) => "-",
                    };
                    println!(
                        "{:<40} {:>11} {:>6} {:>10} {:>6} {:>8}",
                        e.name,
                        dims,
                        e.orig_format.as_str(),
                        format_bytes(e.orig_size_bytes),
                        if e.has_alpha { "yes" } else { "no" },
                        meta
                    );
                }
                println!("\nTotal: {} photo(s)", entries.len());
            }

            Ok(())
        }

        Commands::Info { archive, json } => {
            let reader = ArchiveReader::open(&archive).map_err(|e| format!("{e}"))?;
            let stats = reader.stats();
            if json {
                let payload = serde_json::json!({
                    "stats": stats,
                    "buckets": reader.buckets(),
                });
                println!(
                    "{}",
                    serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?
                );
            } else {
                println!("Archive     : {}", archive.display());
                println!(
                    "Format      : IMGZ v{} ({})",
                    stats.version, stats.generator
                );
                println!("Preset      : {}", stats.preset);
                println!(
                    "Photos      : {} ({} bucket(s), {} chunk(s))",
                    stats.photo_count, stats.bucket_count, stats.chunk_count
                );
                println!("Original    : {}", format_bytes(stats.original_total_bytes));
                println!(
                    "Archive     : {} ({:.1}% saved, {:.2}x smaller)",
                    format_bytes(stats.archive_total_bytes),
                    stats.space_savings_percent,
                    if stats.archive_total_bytes > 0 {
                        stats.original_total_bytes as f64 / stats.archive_total_bytes as f64
                    } else {
                        1.0
                    }
                );
                println!(
                    "Breakdown   : payload {} | metadata {} | index {}",
                    format_bytes(stats.payload_bytes),
                    format_bytes(stats.metadata_bytes),
                    format_bytes(stats.index_bytes),
                );
                println!("\nBuckets:");
                for b in reader.buckets() {
                    println!(
                        "  #{} {}x{} (encoded {}x{}) | codec={} | chroma={} | alpha={} | lossless={}",
                        b.id,
                        b.orig_width,
                        b.orig_height,
                        b.encoded_width,
                        b.encoded_height,
                        b.codec.as_str(),
                        b.chroma.as_str(),
                        b.has_alpha,
                        b.lossless
                    );
                }
            }
            Ok(())
        }

        Commands::Verify { archive, json } => {
            let reader = ArchiveReader::open(&archive).map_err(|e| format!("{e}"))?;
            let report = reader.verify().map_err(|e| format!("{e}"))?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
                );
            } else {
                println!(
                    "OK: {} verified ({} photos, {} chunks, {} alpha streams, metadata={})",
                    archive.display(),
                    report.photo_count,
                    report.verified_chunks,
                    report.verified_alpha_chunks,
                    report.verified_metadata_blob
                );
            }
            Ok(())
        }
    }
}

fn resolve_pack_output(inputs: &[PathBuf], output: Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(out) = output {
        return Ok(out);
    }
    if inputs.len() == 1 {
        let p = &inputs[0];
        let stem = p
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty() && *s != "." && *s != "..")
            .unwrap_or("archive");
        return Ok(PathBuf::from(format!("{stem}.imgz")));
    }
    Err("please specify --output <ARCHIVE.imgz> when packing multiple inputs".to_string())
}

fn collect_input_files(
    inputs: &[PathBuf],
    recursive: bool,
) -> Result<Vec<(PathBuf, String)>, String> {
    if inputs.len() == 1 && inputs[0].is_dir() {
        return discover_images_in_dir(&inputs[0], recursive).map_err(|e| format!("{e}"));
    }

    let mut collected = Vec::new();
    let mut used_names = std::collections::HashSet::new();
    for (idx, input) in inputs.iter().enumerate() {
        if input.is_dir() {
            let prefix = input
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("dir")
                .to_string();
            let dir_files = discover_images_in_dir(input, recursive).map_err(|e| format!("{e}"))?;
            for (path, rel) in dir_files {
                let mut name = format!("{prefix}/{rel}");
                if !used_names.insert(name.clone()) {
                    name = format!("{prefix}_{idx}/{rel}");
                    used_names.insert(name.clone());
                }
                collected.push((path, name));
            }
        } else if input.is_file() {
            let mut name = file_name_str(input)?;
            if !used_names.insert(name.clone()) {
                // Disambiguate colliding basenames from different folders using parent folder name
                if let Some(parent) = input
                    .parent()
                    .and_then(|p| p.file_name())
                    .and_then(|s| s.to_str())
                {
                    let candidate = format!("{parent}/{name}");
                    if used_names.insert(candidate.clone()) {
                        name = candidate;
                    } else {
                        name = format!("{parent}_{idx}/{name}");
                        used_names.insert(name.clone());
                    }
                } else {
                    name = format!("file_{idx}_{name}");
                    used_names.insert(name.clone());
                }
            }
            collected.push((input.clone(), name));
        } else {
            return Err(format!("input path does not exist: {}", input.display()));
        }
    }
    Ok(collected)
}

fn file_name_str(path: &Path) -> Result<String, String> {
    path.file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("invalid UTF-8 file name: {}", path.display()))
}

fn phase_label(phase: ProgressPhase) -> &'static str {
    match phase {
        ProgressPhase::Scanning => "Scanning",
        ProgressPhase::Decoding => "Decoding",
        ProgressPhase::Sorting => "Sorting",
        ProgressPhase::Encoding => "Encoding",
        ProgressPhase::Writing => "Writing",
        ProgressPhase::Extracting => "Extracting",
        ProgressPhase::Verifying => "Verifying",
    }
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
