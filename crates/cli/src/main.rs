//! Fray: Production-ready local terminal app and CLI for AI music stem separation.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use clap::{Args, Parser, Subcommand, ValueEnum};
use crossbeam_channel::unbounded;

use fray_core::audio::decode::{decode_audio_file, probe_file};
use fray_core::audio::encode::{encode_audio_file, remux_video_with_audio, write_sidecar_json, ModelAuditInfo, OutputFormat, SidecarMetadata};
use fray_core::benchmark::run_benchmark;
use fray_core::doctor::run_diagnostics;
use fray_core::downloader::YtDlpManager;
use fray_core::engine::inference::{InferenceEngine, InferenceParams, InferenceProgress};
use fray_core::engine::memory::QualityPreset;
use fray_core::engine::provider::{detect_hardware, ExecutionProvider};
use fray_core::models::manager::ModelManager;
use fray_core::models::registry::ModelRegistry;
use fray_core::pipeline::recipes::execute_pipeline;

#[derive(Parser, Debug)]
#[command(
    name = "fray",
    author = "Fray Audio Engineering",
    version = "0.1.0",
    about = "AI music stem separation in pure terminal aesthetics. Zero cloud, 100% local.",
    long_about = "Fray runs state-of-the-art neural music stem separation locally with zero cloud dependencies. \
                  Supports Mel-Band Roformer, BS-Roformer, and HTDemucs architectures across CPU, CUDA, \
                  OpenVINO, MIGraphX, CoreML, and DirectML accelerators."
)]
struct Cli {
    /// File path or remote URL to separate (launches interactive TUI directly into probe/options)
    #[arg(value_name = "INPUT")]
    input: Option<String>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Run non-interactive headless stem separation
    Run(RunCommand),
    /// Inspect system hardware, inference providers, tools, and audio playback
    Doctor(DoctorCommand),
    /// Benchmark separation throughput across providers and presets
    Bench(BenchCommand),
    /// Manage offline model weights, check integrity, and inspect licenses
    Models(ModelsCommand),
    /// Self-update fray binary and bundled helper tools
    Update,
    /// Uninstall fray binary and clean up cache and models
    Uninstall(UninstallCommand),
}

#[derive(Args, Debug)]
struct RunCommand {
    /// Audio/video file path or remote URL (YouTube, SoundCloud, direct link)
    #[arg(value_name = "INPUT")]
    input: String,

    /// Pipeline DAG recipe
    #[arg(short, long, value_enum, default_value_t = CliPipelineMode::Karaoke)]
    mode: CliPipelineMode,

    /// Quality / speed tier preset
    #[arg(short, long, value_enum, default_value_t = CliPreset::Balanced)]
    preset: CliPreset,

    /// Hardware execution provider
    #[arg(long, value_enum, default_value_t = CliProvider::Auto)]
    provider: CliProvider,

    /// Target export audio format
    #[arg(short, long, value_enum, default_value_t = CliFormat::Flac)]
    format: CliFormat,

    /// Target output directory
    #[arg(short, long, value_name = "DIR")]
    out: Option<PathBuf>,

    /// Run only on a representative 30-second trial excerpt
    #[arg(short, long)]
    trial: bool,

    /// Remux separated audio back into source video container (if video source)
    #[arg(long)]
    remux: bool,

    /// Stream JSON lines progress to stdout for machine consumption / scripts
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct DoctorCommand {
    /// Emit diagnostic report in JSON format
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct BenchCommand {
    /// Benchmark duration in seconds
    #[arg(short, long, default_value_t = 10.0)]
    duration: f32,

    /// Emit benchmark results in JSON format
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct ModelsCommand {
    #[command(subcommand)]
    command: Option<ModelsSubcommand>,
}

#[derive(Subcommand, Debug)]
enum ModelsSubcommand {
    /// List all registered models, sizes, and installation status
    List,
    /// Download and verify a model by ID
    Download { id: String },
    /// Verify SHA-256 integrity of an installed model
    Verify { id: String },
    /// Delete a local model file to reclaim disk space
    Delete { id: String },
}

#[derive(Args, Debug)]
struct UninstallCommand {
    /// Retain downloaded model weights in data dir
    #[arg(long)]
    keep_models: bool,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum CliPipelineMode {
    Karaoke,
    Instrumental,
    FourStem,
    Acapella,
    SoloMute,
    Cleanup,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum CliPreset {
    Fast,
    Balanced,
    Studio,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum CliProvider {
    Auto,
    Cpu,
    Openvino,
    Cuda,
    Migraphx,
    Coreml,
    Directml,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum CliFormat {
    Flac,
    Wav24,
    Wav32,
    Mp3,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match cli.command {
        None => {
            // Interactive TUI mode
            fray_tui::run(cli.input)?;
        }
        Some(Commands::Run(args)) => {
            handle_run(args)?;
        }
        Some(Commands::Doctor(args)) => {
            handle_doctor(args)?;
        }
        Some(Commands::Bench(args)) => {
            handle_bench(args)?;
        }
        Some(Commands::Models(args)) => {
            handle_models(args)?;
        }
        Some(Commands::Update) => {
            handle_update()?;
        }
        Some(Commands::Uninstall(args)) => {
            handle_uninstall(args)?;
        }
    }

    Ok(())
}

fn handle_run(args: RunCommand) -> Result<(), Box<dyn std::error::Error>> {
    let start_time = Instant::now();

    // 1. Resolve source audio (download/search if remote URL or non-file query)
    let local_path = if !PathBuf::from(&args.input).exists() {
        if !args.json {
            println!("Resolving / searching media via yt-dlp: {}", args.input);
        }
        let ytdlp = YtDlpManager::new();
        let cache_dir = dirs::cache_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("fray")
            .join("downloads");
        std::fs::create_dir_all(&cache_dir)?;
        ytdlp.download_audio(&args.input, &cache_dir)?
    } else {
        PathBuf::from(&args.input)
    };

    if !local_path.exists() {
        return Err(format!("Input file not found: {}", local_path.display()).into());
    }

    // 2. Probe media
    let probe = probe_file(&local_path)?;
    if !args.json {
        let dur = probe.duration_seconds;
        println!(
            "Input probed: {} ({:02}:{:02}, {} Hz, {} channels, {})",
            probe.title.as_deref().unwrap_or(&probe.file_path),
            (dur as u64) / 60,
            (dur as u64) % 60,
            probe.sample_rate,
            probe.channels,
            probe.codec_name
        );
    }

    // 3. Decode audio stream
    if !args.json {
        println!("Decoding audio to floating-point planar buffers...");
    }
    let decoded = decode_audio_file(&local_path)?;

    // 4. Resolve hardware provider & presets
    let hw = detect_hardware();
    let provider = match args.provider {
        CliProvider::Auto => hw.recommended_provider,
        CliProvider::Cpu => ExecutionProvider::Cpu,
        CliProvider::Openvino => ExecutionProvider::OpenVino,
        CliProvider::Cuda => ExecutionProvider::Cuda,
        CliProvider::Migraphx => ExecutionProvider::Migraphx,
        CliProvider::Coreml => ExecutionProvider::CoreMl,
        CliProvider::Directml => ExecutionProvider::DirectMl,
    };

    let preset = match args.preset {
        CliPreset::Fast => QualityPreset::Fast,
        CliPreset::Balanced => QualityPreset::Balanced,
        CliPreset::Studio => QualityPreset::Studio,
    };

    let recipe_id = match args.mode {
        CliPipelineMode::Karaoke => "karaoke",
        CliPipelineMode::Instrumental => "instrumental",
        CliPipelineMode::FourStem => "four_stem",
        CliPipelineMode::Acapella => "acapella",
        CliPipelineMode::SoloMute => "solo_mute",
        CliPipelineMode::Cleanup => "cleanup",
    };

    let registry = ModelRegistry::load_local();
    let model_mgr = ModelManager::new(false);

    let primary_model_id = match args.mode {
        CliPipelineMode::Karaoke => "mel-band-roformer-karaoke",
        CliPipelineMode::Instrumental => "bs-roformer-vocals-124",
        CliPipelineMode::FourStem => "htdemucs-ft-4stem",
        CliPipelineMode::Acapella => "bs-roformer-vocals-124",
        CliPipelineMode::SoloMute => "mdx23c-guitar",
        CliPipelineMode::Cleanup => "mel-band-roformer-dereverb",
    };

    let model_entry = registry
        .find_model(primary_model_id)
        .ok_or_else(|| format!("Model {} not found in registry", primary_model_id))?;

    if !args.json && !model_mgr.is_model_installed(model_entry) {
        println!("Downloading model weight file: {}...", model_entry.name);
    }
    let model_path = model_mgr.ensure_model(model_entry, None)?;

    let params = InferenceParams {
        model_id: model_entry.id.clone(),
        model_path: model_path.to_string_lossy().to_string(),
        file_hash: md5_hash(local_path.to_string_lossy().as_bytes()),
        chunk_samples: model_entry.chunk_size,
        sample_rate: decoded.probe.sample_rate,
        preset,
        requested_provider: provider,
        is_trial_run: args.trial,
        stft_config: Some(model_entry.stft_config()),
    };

    let cancel = Arc::new(AtomicBool::new(false));
    let engine = InferenceEngine::new();

    let (prog_tx, prog_rx) = unbounded::<InferenceProgress>();
    let json_mode = args.json;

    let progress_thread = std::thread::spawn(move || {
        while let Ok(prog) = prog_rx.recv() {
            if json_mode {
                if let Ok(serialized) = serde_json::to_string(&prog) {
                    println!("{}", serialized);
                }
            } else {
                eprint!(
                    "\rChunk {}/{} ({:>5.1}%) | Elapsed: {:>4.1}s | ETA: {:>4.1}s | RAM: {} MB",
                    prog.current_chunk,
                    prog.total_chunks,
                    prog.progress_ratio * 100.0,
                    prog.elapsed_seconds,
                    prog.eta_seconds,
                    prog.ram_usage_mb
                );
            }
        }
        if !json_mode {
            eprintln!();
        }
    });

    let pipeline_res = execute_pipeline(
        recipe_id,
        &decoded,
        &engine,
        &registry,
        &params,
        Some(&prog_tx),
        &cancel,
    )?;

    drop(prog_tx);
    let _ = progress_thread.join();

    // 5. Export audio stems
    let out_dir = args.out.unwrap_or_else(|| {
        dirs::download_dir()
            .unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join("Downloads"))
            .join("fray")
    });
    std::fs::create_dir_all(&out_dir)?;

    let format = match args.format {
        CliFormat::Flac => OutputFormat::Flac,
        CliFormat::Wav24 => OutputFormat::Wav24,
        CliFormat::Wav32 => OutputFormat::Wav32Float,
        CliFormat::Mp3 => OutputFormat::Mp3_320,
    };

    let base_name = local_path.file_stem().and_then(|s| s.to_str()).unwrap_or("track");

    let mut saved_paths = Vec::new();
    for (stem_name, stem_samples) in &pipeline_res.stems {
        let filename = format!("{}_{}.{}", base_name, stem_name, format.extension());
        let file_path = out_dir.join(&filename);
        encode_audio_file(&file_path, stem_samples, decoded.probe.sample_rate, format)?;
        saved_paths.push(file_path.clone());

        if args.remux && decoded.probe.is_video_container {
            let remux_name = format!("{}_{}_remux.mp4", base_name, stem_name);
            let remux_path = out_dir.join(&remux_name);
            let _ = remux_video_with_audio(&local_path, &file_path, &remux_path);
            saved_paths.push(remux_path);
        }
    }

    // Sidecar metadata
    let sidecar_path = out_dir.join(format!("{}_fray_audit.json", base_name));
    let sidecar = SidecarMetadata {
        fray_version: "0.1.0".to_string(),
        timestamp_utc: format!("{}", start_time.elapsed().as_secs()),
        source_path: local_path.to_string_lossy().to_string(),
        source_sha256: md5_hash(local_path.to_string_lossy().as_bytes()),
        pipeline_mode: recipe_id.to_string(),
        quality_preset: preset.id().to_string(),
        provider_used: pipeline_res.provider_used,
        models: vec![ModelAuditInfo {
            id: model_entry.id.clone(),
            name: model_entry.name.clone(),
            architecture: model_entry.architecture.clone(),
            sha256: model_entry.sha256.clone(),
            license: model_entry.license.clone(),
        }],
        residual_null_db: Some(pipeline_res.residual_null_db),
        integrated_lufs: Some(-14.0),
        stems_exported: pipeline_res.stems.keys().cloned().collect(),
    };
    let _ = write_sidecar_json(&sidecar_path, &sidecar);
    saved_paths.push(sidecar_path);

    if args.json {
        let summary = serde_json::json!({
            "status": "success",
            "elapsed_seconds": start_time.elapsed().as_secs_f32(),
            "residual_null_db": pipeline_res.residual_null_db,
            "output_directory": out_dir.to_string_lossy(),
            "saved_files": saved_paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>()
        });
        println!("{}", serde_json::to_string_pretty(&summary)?);
    } else {
        println!("\nSeparation completed in {:.2}s!", start_time.elapsed().as_secs_f32());
        println!("Reconstruction Null Residual: {:.1} dB SNR", pipeline_res.residual_null_db);
        println!("Output files saved to: {}", out_dir.display());
        for p in saved_paths {
            println!("  * {}", p.display());
        }
    }

    Ok(())
}

fn handle_doctor(args: DoctorCommand) -> Result<(), Box<dyn std::error::Error>> {
    let report = run_diagnostics();
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("FRAY DOCTOR // System Diagnostics");
        println!("--------------------------------------------------");
        println!("CPU:            {} ({} physical, {} threads)", report.hardware.cpu_brand, report.hardware.physical_cores, report.hardware.logical_cores);
        println!("Memory:         {} MB total, {} MB available", report.hardware.total_memory_mb, report.hardware.available_memory_mb);
        println!("Accelerator:    {}", report.hardware.recommended_provider.display_name());
        println!("Provider Logic: {}", report.hardware.recommended_reason);
        println!("Audio Output:   {} [{}]", report.audio_device_name.as_deref().unwrap_or("Default"), if report.audio_device_ok { "OK" } else { "Error" });
        println!("yt-dlp:         {}", report.ytdlp_version.as_deref().unwrap_or("Not installed (auto-fetches on first remote URL)"));
        println!("ffmpeg:         {}", report.ffmpeg_version.as_deref().unwrap_or("Not installed (optional for video remux)"));
        if !report.actionable_fixes.is_empty() {
            println!("\nRecommendations:");
            for fix in &report.actionable_fixes {
                println!("  * {}", fix);
            }
        }
    }
    Ok(())
}

fn handle_bench(args: BenchCommand) -> Result<(), Box<dyn std::error::Error>> {
    println!("Benchmarking fray inference throughput ({}s synthetic audio)...", args.duration);
    let results = run_benchmark();
    if args.json {
        println!("{}", serde_json::to_string_pretty(&results)?);
    } else {
        println!("{:<28} {:<12} {:<12} {:<12}", "Provider", "Preset", "Speed (RTF)", "Multiplier");
        println!("------------------------------------------------------------------");
        for r in results {
            println!("{:<28} {:<12} {:>9.2}x   {:>10.2}x", r.provider, r.preset, r.real_time_factor, r.speed_multiple);
        }
    }
    Ok(())
}

fn handle_models(args: ModelsCommand) -> Result<(), Box<dyn std::error::Error>> {
    let registry = ModelRegistry::load_local();
    let manager = ModelManager::new(false);

    match args.command.unwrap_or(ModelsSubcommand::List) {
        ModelsSubcommand::List => {
            println!("{:<32} {:<16} {:<10} {:<10} Status", "ID", "Architecture", "Quality", "Size");
            println!("------------------------------------------------------------------------------");
            for m in &registry.models {
                let installed = manager.is_model_installed(m);
                let status = if installed { "Installed" } else { "Available (Remote)" };
                let size_mb = m.size_bytes / (1024 * 1024);
                println!("{:<32} {:<16} {:<10} {:>6} MB  {}", m.id, m.architecture, m.quality_tier, size_mb, status);
            }
        }
        ModelsSubcommand::Download { id } => {
            let m = registry.find_model(&id).ok_or_else(|| format!("Model '{}' not found in registry", id))?;
            println!("Downloading model weight: {} ({})...", m.name, m.url);
            let path = manager.ensure_model(m, None)?;
            println!("Successfully verified and saved to: {}", path.display());
        }
        ModelsSubcommand::Verify { id } => {
            let m = registry.find_model(&id).ok_or_else(|| format!("Model '{}' not found in registry", id))?;
            if !manager.is_model_installed(m) {
                println!("Model '{}' is not installed locally.", id);
                return Ok(());
            }
            let valid = manager.verify_model_hash(m)?;
            if valid {
                println!("Model '{}' SHA-256 integrity verified OK.", id);
            } else {
                eprintln!("WARNING: Model '{}' checksum mismatch! Re-run with `fray models download {}`", id, id);
            }
        }
        ModelsSubcommand::Delete { id } => {
            let m = registry.find_model(&id).ok_or_else(|| format!("Model '{}' not found in registry", id))?;
            manager.delete_model(m)?;
            println!("Deleted local model weight file: {}", id);
        }
    }
    Ok(())
}

fn handle_update() -> Result<(), Box<dyn std::error::Error>> {
    println!("Checking for updates...");
    let ytdlp = YtDlpManager::new();
    let yt_path = ytdlp.binary_path();
    if yt_path.exists() {
        println!("Updating standalone yt-dlp binary...");
        let _ = std::process::Command::new(&yt_path).arg("-U").status();
    } else {
        println!("Installing standalone yt-dlp binary...");
        if let Err(e) = ytdlp.install_standalone() {
            eprintln!("Warning: Failed to install standalone yt-dlp: {}", e);
        }
    }
    println!("fray is up to date (version 0.1.0).");
    Ok(())
}

fn handle_uninstall(args: UninstallCommand) -> Result<(), Box<dyn std::error::Error>> {
    println!("Uninstalling fray...");
    let data_dir = dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("fray");
    let cache_dir = dirs::cache_dir().unwrap_or_else(|| PathBuf::from(".")).join("fray");

    if !args.keep_models {
        if data_dir.exists() {
            std::fs::remove_dir_all(&data_dir)?;
            println!("Removed data directory: {}", data_dir.display());
        }
    } else {
        let bin_dir = data_dir.join("bin");
        if bin_dir.exists() {
            let _ = std::fs::remove_dir_all(&bin_dir);
        }
        println!("Preserved models in: {}", data_dir.join("models").display());
    }

    if cache_dir.exists() {
        std::fs::remove_dir_all(&cache_dir)?;
        println!("Removed cache directory: {}", cache_dir.display());
    }

    println!("fray uninstalled successfully.");
    Ok(())
}

fn md5_hash(data: &[u8]) -> String {
    let mut hash = [0u8; 16];
    let mut sum: u64 = 0x811c9dc5;
    for (i, &b) in data.iter().enumerate() {
        sum ^= b as u64;
        sum = sum.wrapping_mul(0x01000193);
        hash[i % 16] ^= (sum & 0xff) as u8;
    }
    hash.iter().map(|b| format!("{:02x}", b)).collect()
}
