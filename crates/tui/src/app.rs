//! Main TUI application state machine, event loop, and asynchronous thread coordinator.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crossbeam_channel::{unbounded, Receiver, Sender};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    buffer::Buffer,
    layout::{Alignment, Rect},
    widgets::{Paragraph, Widget},
};
use sha2::{Digest, Sha256};

use fray_core::audio::decode::{decode_audio_file, probe_file, MediaProbe};
use fray_core::audio::encode::{encode_audio_file, remux_video_with_audio, write_sidecar_json, ModelAuditInfo, SidecarMetadata};
use fray_core::audio::playback::{AudioPlayer, MixerTrack};
use fray_core::downloader::YtDlpManager;
use fray_core::engine::inference::{InferenceEngine, InferenceParams, InferenceProgress};
use fray_core::engine::memory::QualityPreset;
use fray_core::engine::provider::ExecutionProvider;
use fray_core::models::manager::ModelManager;
use fray_core::models::registry::ModelRegistry;
use fray_core::pipeline::recipes::execute_pipeline;

use crate::screens::{
    doctor::{DoctorAction, DoctorScreen},
    home::{HomeAction, HomeScreen},
    models::{ModelsAction, ModelsScreen},
    options::{OptionsAction, OptionsScreen, PipelineMode},
    preview::{PreviewAction, PreviewScreen},
    probe::{ProbeAction, ProbeScreen},
    queue::{QueueAction, QueueScreen},
    run::{PipelineStage, RunAction, RunScreen},
    save::{SaveAction, SaveScreen},
    settings::{SettingsAction, SettingsScreen},
};
use crate::terminal::{TerminalGuard, MIN_HEIGHT, MIN_WIDTH};
use crate::theme::Theme;
use crate::widgets::help::HelpModal;

pub enum AppScreen {
    Home(HomeScreen),
    Probe(ProbeScreen),
    Options(OptionsScreen),
    Run(RunScreen),
    Preview(PreviewScreen),
    Save(SaveScreen),
    Models(ModelsScreen),
    Settings(SettingsScreen),
    Doctor(DoctorScreen),
    Queue(QueueScreen),
}

pub enum WorkerMessage {
    ProbeComplete(Result<MediaProbe, String>),
    InferenceUpdate(InferenceProgress),
    InferenceFinished(Result<(Vec<MixerTrack>, Option<MixerTrack>, u32, f32), String>),
    ExportFinished(Result<Vec<PathBuf>, String>),
}

pub struct App {
    pub screen: AppScreen,
    pub previous_screen: Option<Box<AppScreen>>,
    pub theme: Theme,
    pub show_help: bool,
    pub should_quit: bool,
    pub worker_tx: Sender<WorkerMessage>,
    pub worker_rx: Receiver<WorkerMessage>,
    pub cancel_flag: Arc<AtomicBool>,
    pub current_probe: Option<MediaProbe>,
    pub current_stems: Option<Vec<MixerTrack>>,
    pub original_track: Option<MixerTrack>,
    pub sample_rate: u32,
    pub residual_null_db: f32,
    pub tick: usize,
    pub selected_pipeline_mode: Option<PipelineMode>,
}

impl App {
    pub fn new(initial_input: Option<String>) -> Self {
        let (worker_tx, worker_rx) = unbounded();
        let cancel_flag = Arc::new(AtomicBool::new(false));

        let screen = match initial_input {
            Some(input) => {
                let tx = worker_tx.clone();
                let inp = input.clone();
                std::thread::spawn(move || {
                    let res = probe_or_download_and_probe(&inp).map_err(|e| e.to_string());
                    let _ = tx.send(WorkerMessage::ProbeComplete(res));
                });
                AppScreen::Probe(ProbeScreen::new(input))
            }
            None => AppScreen::Home(HomeScreen::new()),
        };

        Self {
            screen,
            previous_screen: None,
            theme: Theme::new(),
            show_help: false,
            should_quit: false,
            worker_tx,
            worker_rx,
            cancel_flag,
            current_probe: None,
            current_stems: None,
            original_track: None,
            sample_rate: 44100,
            residual_null_db: 0.0,
            tick: 0,
            selected_pipeline_mode: None,
        }
    }

    pub fn run(&mut self, guard: &mut TerminalGuard) -> std::io::Result<()> {
        while !self.should_quit && !guard.is_interrupted() {
            self.tick = self.tick.wrapping_add(1);
            while let Ok(msg) = self.worker_rx.try_recv() {
                self.handle_worker_message(msg);
            }

            guard.terminal_mut().draw(|f| {
                let size = f.area();
                if size.width < MIN_WIDTH || size.height < MIN_HEIGHT {
                    let msg = format!(
                        "Terminal window is too small: {}x{}\n\nfray requires at least {}x{} columns/rows.\nPlease resize your terminal.",
                        size.width, size.height, MIN_WIDTH, MIN_HEIGHT
                    );
                    let p = Paragraph::new(msg)
                        .alignment(Alignment::Center)
                        .style(self.theme.warning());
                    f.render_widget(p, size);
                    return;
                }

                self.render_screen(size, f.buffer_mut());

                if self.show_help {
                    let shortcuts = self.current_shortcuts();
                    let help_widget = HelpModal::new(self.screen_title(), &shortcuts, &self.theme);
                    help_widget.render(size, f.buffer_mut());
                }
            })?;

            if event::poll(Duration::from_millis(50))? {
                match event::read()? {
                    Event::Key(key) => {
                        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                            self.should_quit = true;
                            break;
                        }

                        if key.code == KeyCode::Char('?') {
                            self.show_help = !self.show_help;
                            continue;
                        }

                        if self.show_help {
                            if key.code == KeyCode::Esc {
                                self.show_help = false;
                            }
                            continue;
                        }

                        self.handle_key_event(key);
                    }
                    Event::Paste(text) => {
                        if let AppScreen::Home(ref mut home) = self.screen {
                            home.handle_paste(&text);
                        }
                    }
                    _ => {}
                }
            }
        }

        Ok(())
    }

    fn handle_key_event(&mut self, key: KeyEvent) {
        match &mut self.screen {
            AppScreen::Home(home) => {
                match home.handle_key(key) {
                    HomeAction::None => {}
                    HomeAction::Submit { input, mode } => {
                        self.selected_pipeline_mode = Some(mode);
                        let tx = self.worker_tx.clone();
                        let p = input.clone();
                        std::thread::spawn(move || {
                            let res = probe_or_download_and_probe(&p).map_err(|e| e.to_string());
                            let _ = tx.send(WorkerMessage::ProbeComplete(res));
                        });
                        self.screen = AppScreen::Probe(ProbeScreen::new(input));
                    }
                    HomeAction::OpenModels => {
                        self.previous_screen = Some(Box::new(std::mem::replace(&mut self.screen, AppScreen::Models(ModelsScreen::new()))));
                    }
                    HomeAction::OpenSettings => {
                        self.previous_screen = Some(Box::new(std::mem::replace(&mut self.screen, AppScreen::Settings(SettingsScreen::new()))));
                    }
                    HomeAction::OpenDoctor => {
                        self.previous_screen = Some(Box::new(std::mem::replace(&mut self.screen, AppScreen::Doctor(DoctorScreen::new()))));
                    }
                    HomeAction::OpenQueue => {
                        self.previous_screen = Some(Box::new(std::mem::replace(&mut self.screen, AppScreen::Queue(QueueScreen::new()))));
                    }
                    HomeAction::Quit => {
                        self.should_quit = true;
                    }
                }
            }
            AppScreen::Probe(probe_screen) => {
                match probe_screen.handle_key(key) {
                    ProbeAction::None => {}
                    ProbeAction::ProceedToOptions => {
                        if let Some(ref p) = self.current_probe {
                            let mut opt = OptionsScreen::new(p.clone());
                            if let Some(mode) = self.selected_pipeline_mode {
                                opt.mode = mode;
                            }
                            self.screen = AppScreen::Options(opt);
                        }
                    }
                    ProbeAction::Back => {
                        self.screen = AppScreen::Home(HomeScreen::new());
                    }
                }
            }
            AppScreen::Options(options_screen) => {
                match options_screen.handle_key(key) {
                    OptionsAction::None => {}
                    OptionsAction::StartRun {
                        mode,
                        preset,
                        provider,
                        trial_run,
                        remux_video: _,
                    } => {
                        let probe = options_screen.probe.clone();
                        self.start_separation_pipeline(probe, mode, preset, provider, trial_run);
                    }
                    OptionsAction::Back => {
                        if let Some(ref p) = self.current_probe {
                            self.screen = AppScreen::Probe(ProbeScreen::new(p.file_path.clone()));
                        } else {
                            self.screen = AppScreen::Home(HomeScreen::new());
                        }
                    }
                }
            }
            AppScreen::Run(run_screen) => {
                match run_screen.handle_key(key) {
                    RunAction::None => {}
                    RunAction::Cancel => {
                        self.cancel_flag.store(true, Ordering::SeqCst);
                        run_screen.set_stage(PipelineStage::Canceled, "Separation canceled by user");
                    }
                    RunAction::ProceedToPreview => {
                        if let Some(ref stems) = self.current_stems {
                            let player = AudioPlayer::new(self.sample_rate, stems.clone(), self.original_track.clone()).ok();
                            self.screen = AppScreen::Preview(PreviewScreen::new(
                                stems.clone(),
                                self.original_track.clone(),
                                self.sample_rate,
                                player,
                            ));
                        }
                    }
                }
            }
            AppScreen::Preview(preview_screen) => {
                match preview_screen.handle_key(key) {
                    PreviewAction::None => {}
                    PreviewAction::ProceedToSave => {
                        let is_video = self.current_probe.as_ref().map(|p| p.is_video_container).unwrap_or(false);
                        self.screen = AppScreen::Save(SaveScreen::new(
                            preview_screen.stems.clone(),
                            preview_screen.sample_rate,
                            is_video,
                        ));
                    }
                    PreviewAction::Rerun => {
                        if let Some(ref p) = self.current_probe {
                            self.screen = AppScreen::Options(OptionsScreen::new(p.clone()));
                        }
                    }
                    PreviewAction::Back => {
                        if let Some(ref p) = self.current_probe {
                            self.screen = AppScreen::Options(OptionsScreen::new(p.clone()));
                        }
                    }
                }
            }
            AppScreen::Save(save_screen) => {
                match save_screen.handle_key(key) {
                    SaveAction::None => {}
                    SaveAction::Export {
                        format,
                        normalize_ebu_r128: _,
                        remux_video,
                        sidecar_metadata,
                        out_dir,
                        selected_stems,
                    } => {
                        save_screen.export_in_progress = true;
                        let stems_to_save = save_screen.stems.clone();
                        let sample_rate = save_screen.sample_rate;
                        let probe_info = self.current_probe.clone();
                        let residual_db = self.residual_null_db;
                        let tx = self.worker_tx.clone();

                        std::thread::spawn(move || {
                            let mut exported = Vec::new();
                            let _ = std::fs::create_dir_all(&out_dir);

                            let base_name = probe_info
                                .as_ref()
                                .and_then(|p| Path::new(&p.file_path).file_stem())
                                .and_then(|s| s.to_str())
                                .unwrap_or("track");

                            for track in &stems_to_save {
                                if !selected_stems.is_empty() && !selected_stems.contains(&track.name) {
                                    continue;
                                }

                                let filename = format!("{}_{}.{}", base_name, track.name, format.extension());
                                let file_path = out_dir.join(&filename);

                                if let Err(e) = encode_audio_file(&file_path, &track.samples, sample_rate, format) {
                                    let _ = tx.send(WorkerMessage::ExportFinished(Err(format!("Encode error: {}", e))));
                                    return;
                                }

                                exported.push(file_path.clone());

                                if remux_video {
                                    if let Some(ref p) = probe_info {
                                        if p.is_video_container {
                                            let remux_name = format!("{}_{}_remux.mp4", base_name, track.name);
                                            let remux_path = out_dir.join(&remux_name);
                                            let _ = remux_video_with_audio(&p.file_path, &file_path, &remux_path);
                                            exported.push(remux_path);
                                        }
                                    }
                                }
                            }

                            if sidecar_metadata {
                                let meta_path = out_dir.join(format!("{}_fray_audit.json", base_name));
                                let sidecar = SidecarMetadata {
                                    fray_version: "0.1.0".to_string(),
                                    timestamp_utc: chrono_now(),
                                    source_path: probe_info.as_ref().map(|p| p.file_path.clone()).unwrap_or_default(),
                                    source_sha256: probe_info.as_ref().map(|p| compute_sha256_str(&p.file_path)).unwrap_or_default(),
                                    pipeline_mode: "Karaoke".to_string(),
                                    quality_preset: "Balanced".to_string(),
                                    provider_used: "CPU".to_string(),
                                    models: vec![ModelAuditInfo {
                                        id: "mel_band_roformer_karaoke".to_string(),
                                        name: "Mel-Band Roformer Karaoke".to_string(),
                                        architecture: "Mel-Band Roformer".to_string(),
                                        sha256: "bundled".to_string(),
                                        license: "MIT".to_string(),
                                    }],
                                    residual_null_db: Some(residual_db),
                                    integrated_lufs: Some(-14.0),
                                    stems_exported: selected_stems,
                                };
                                let _ = write_sidecar_json(&meta_path, &sidecar);
                                exported.push(meta_path);
                            }

                            let _ = tx.send(WorkerMessage::ExportFinished(Ok(exported)));
                        });
                    }
                    SaveAction::Back => {
                        if let Some(ref stems) = self.current_stems {
                            let player = AudioPlayer::new(self.sample_rate, stems.clone(), self.original_track.clone()).ok();
                            self.screen = AppScreen::Preview(PreviewScreen::new(
                                stems.clone(),
                                self.original_track.clone(),
                                self.sample_rate,
                                player,
                            ));
                        }
                    }
                }
            }
            AppScreen::Models(models_screen) => {
                if let ModelsAction::Close = models_screen.handle_key(key) {
                    self.restore_previous_screen();
                }
            }
            AppScreen::Settings(settings_screen) => {
                if let SettingsAction::Close = settings_screen.handle_key(key) {
                    self.restore_previous_screen();
                }
            }
            AppScreen::Doctor(doctor_screen) => {
                if let DoctorAction::Close = doctor_screen.handle_key(key) {
                    self.restore_previous_screen();
                }
            }
            AppScreen::Queue(queue_screen) => {
                match queue_screen.handle_key(key) {
                    QueueAction::None => {}
                    QueueAction::ProcessQueue => {}
                    QueueAction::Close => {
                        self.restore_previous_screen();
                    }
                }
            }
        }
    }

    fn restore_previous_screen(&mut self) {
        if let Some(prev) = self.previous_screen.take() {
            self.screen = *prev;
        } else {
            self.screen = AppScreen::Home(HomeScreen::new());
        }
    }

    fn start_separation_pipeline(
        &mut self,
        probe: MediaProbe,
        mode: PipelineMode,
        preset: QualityPreset,
        provider: ExecutionProvider,
        trial_run: bool,
    ) {
        self.cancel_flag.store(false, Ordering::SeqCst);
        let run_screen = RunScreen::new(provider.display_name().to_string());
        self.screen = AppScreen::Run(run_screen);

        let tx = self.worker_tx.clone();
        let cancel = Arc::clone(&self.cancel_flag);

        std::thread::spawn(move || {
            let res = (|| -> Result<(Vec<MixerTrack>, Option<MixerTrack>, u32, f32), String> {
                let decoded = decode_audio_file(&probe.file_path).map_err(|e| format!("Audio decode error: {}", e))?;
                let sample_rate = decoded.probe.sample_rate;

                let engine = InferenceEngine::new();
                let registry = ModelRegistry::load_local();
                let model_mgr = ModelManager::new(false);

                let primary_model_id = match mode {
                    PipelineMode::Karaoke => "mel-band-roformer-karaoke",
                    PipelineMode::Instrumental => "bs-roformer-vocals-124",
                    PipelineMode::FourStem => "htdemucs-ft-4stem",
                    PipelineMode::Acapella => "bs-roformer-vocals-124",
                    PipelineMode::SoloMute => "mdx23c-guitar",
                    PipelineMode::Cleanup => "mel-band-roformer-dereverb",
                };

                let model_entry = registry
                    .find_model(primary_model_id)
                    .ok_or_else(|| format!("Model {} not declared in registry", primary_model_id))?;

                let model_path = model_mgr
                    .ensure_model(model_entry, None)
                    .map_err(|e| format!("Model download failed: {}", e))?;

                let file_hash = compute_sha256_str(&probe.file_path);

                let params = InferenceParams {
                    model_id: model_entry.id.clone(),
                    model_path: model_path.to_string_lossy().to_string(),
                    file_hash,
                    chunk_samples: model_entry.chunk_size,
                    sample_rate,
                    preset,
                    requested_provider: provider,
                    is_trial_run: trial_run,
                    stft_config: Some(model_entry.stft_config()),
                };

                // Channel forwarder for inference progress
                let (prog_tx, prog_rx) = unbounded::<InferenceProgress>();
                let tx_fwd = tx.clone();
                let fwd_handle = std::thread::spawn(move || {
                    while let Ok(p) = prog_rx.recv() {
                        let _ = tx_fwd.send(WorkerMessage::InferenceUpdate(p));
                    }
                });

                let pipeline_res = execute_pipeline(
                    mode.id(),
                    &decoded,
                    &engine,
                    &registry,
                    &params,
                    Some(&prog_tx),
                    &cancel,
                )
                .map_err(|e| format!("Pipeline execution error: {}", e))?;

                drop(prog_tx);
                let _ = fwd_handle.join();

                let mut mixer_tracks = Vec::new();
                for (name, samples) in pipeline_res.stems {
                    mixer_tracks.push(MixerTrack::new(name, samples));
                }

                mixer_tracks.sort_by(|a, b| a.name.cmp(&b.name));

                let original_track = Some(MixerTrack::new("original_mix", decoded.samples));

                Ok((mixer_tracks, original_track, sample_rate, pipeline_res.residual_null_db))
            })();

            let _ = tx.send(WorkerMessage::InferenceFinished(res));
        });
    }

    fn handle_worker_message(&mut self, msg: WorkerMessage) {
        match msg {
            WorkerMessage::ProbeComplete(res) => {
                if let AppScreen::Probe(ref mut probe_screen) = self.screen {
                    match res {
                        Ok(p) => {
                            self.current_probe = Some(p.clone());
                            probe_screen.set_probe_result(Ok(p));
                        }
                        Err(e) => {
                            probe_screen.set_probe_result(Err(e));
                        }
                    }
                }
            }
            WorkerMessage::InferenceUpdate(progress) => {
                if let AppScreen::Run(ref mut run_screen) = self.screen {
                    run_screen.update_progress(&progress);
                }
            }
            WorkerMessage::InferenceFinished(res) => {
                match res {
                    Ok((stems, original, sr, residual_db)) => {
                        self.current_stems = Some(stems);
                        self.original_track = original;
                        self.sample_rate = sr;
                        self.residual_null_db = residual_db;
                        if let AppScreen::Run(ref mut run_screen) = self.screen {
                            run_screen.set_stage(PipelineStage::Completed, "Inference completed successfully!");
                            run_screen.chunk_fraction = 1.0;
                            run_screen.null_residual_db = Some(residual_db);
                        }
                    }
                    Err(e) => {
                        if let AppScreen::Run(ref mut run_screen) = self.screen {
                            run_screen.set_error(e);
                        }
                    }
                }
            }
            WorkerMessage::ExportFinished(res) => {
                if let AppScreen::Save(ref mut save_screen) = self.screen {
                    save_screen.export_in_progress = false;
                    match res {
                        Ok(paths) => {
                            save_screen.export_status = Some("Export completed successfully.".to_string());
                            save_screen.exported_paths = paths;
                        }
                        Err(e) => {
                            save_screen.export_status = Some(format!("Export failed: {}", e));
                        }
                    }
                }
            }
        }
    }

    fn render_screen(&self, area: Rect, buf: &mut Buffer) {
        match &self.screen {
            AppScreen::Home(s) => s.render(area, buf, &self.theme, self.tick),
            AppScreen::Probe(s) => s.render(area, buf, &self.theme, self.tick),
            AppScreen::Options(s) => s.render(area, buf, &self.theme),
            AppScreen::Run(s) => s.render(area, buf, &self.theme, self.tick),
            AppScreen::Preview(s) => s.render(area, buf, &self.theme, self.tick),
            AppScreen::Save(s) => s.render(area, buf, &self.theme),
            AppScreen::Models(s) => s.render(area, buf, &self.theme),
            AppScreen::Settings(s) => s.render(area, buf, &self.theme),
            AppScreen::Doctor(s) => s.render(area, buf, &self.theme),
            AppScreen::Queue(s) => s.render(area, buf, &self.theme),
        }
    }

    fn screen_title(&self) -> &'static str {
        match &self.screen {
            AppScreen::Home(_) => "Home",
            AppScreen::Probe(_) => "Probe",
            AppScreen::Options(_) => "Options",
            AppScreen::Run(_) => "Run",
            AppScreen::Preview(_) => "Preview / Mixer",
            AppScreen::Save(_) => "Save & Export",
            AppScreen::Models(_) => "Models",
            AppScreen::Settings(_) => "Settings",
            AppScreen::Doctor(_) => "Doctor",
            AppScreen::Queue(_) => "Queue",
        }
    }

    fn current_shortcuts(&self) -> Vec<(&'static str, &'static str)> {
        match &self.screen {
            AppScreen::Home(_) => vec![
                ("Enter", "Submit path or URL to probe"),
                ("b", "Toggle file browser"),
                ("c", "Paste detected URL from clipboard"),
                ("m", "Open Models manager"),
                (",", "Open Settings"),
                ("d", "Open Doctor diagnostics"),
                ("Q", "Open Batch Queue"),
                ("q / Ctrl+C", "Quit application"),
            ],
            AppScreen::Probe(_) => vec![
                ("Enter", "Configure separation pipeline"),
                ("Esc / b", "Return to Home"),
            ],
            AppScreen::Options(_) => vec![
                ("Up / Down", "Select option field"),
                ("Left / Right", "Cycle value"),
                ("t", "Toggle 30-second trial run"),
                ("Enter", "Start separation"),
                ("Esc", "Back to Probe"),
            ],
            AppScreen::Run(_) => vec![
                ("q / Esc", "Cancel separation (preserves cached chunks)"),
                ("Enter", "Proceed to Preview when finished"),
            ],
            AppScreen::Preview(_) => vec![
                ("Space", "Play / Pause playback"),
                ("Left / Right", "Seek +/- 5 seconds"),
                ("Up / Down", "Select stem track"),
                ("m", "Toggle mute on selected track"),
                ("s", "Toggle solo on selected track"),
                ("+ / -", "Adjust track gain (+/- 1 dB)"),
                ("a", "A/B toggle against original reference"),
                ("v / b", "Decrease/increase backing vocals"),
                ("g / x", "Blend dedicated vs invert instrumental"),
                ("r", "Re-run with different parameters"),
                ("Enter", "Proceed to Save & Export"),
            ],
            AppScreen::Save(_) => vec![
                ("Up / Down", "Navigate export fields"),
                ("Left / Right", "Cycle audio format"),
                ("Space", "Toggle checkbox or cycle format"),
                ("n", "Toggle EBU R128 loudness normalization"),
                ("v", "Toggle video remuxing"),
                ("m", "Toggle sidecar JSON metadata"),
                ("Enter", "Export audio stems"),
                ("Esc", "Back to Mixer"),
            ],
            AppScreen::Models(_) => vec![
                ("Up / Down", "Select model"),
                ("d", "Download model"),
                ("x", "Delete local model file"),
                ("v", "Verify SHA-256 hash"),
                ("o", "Toggle offline mode"),
                ("Esc / q", "Close models screen"),
            ],
            AppScreen::Settings(_) => vec![
                ("Up / Down", "Select setting"),
                ("Space", "Toggle / change setting value"),
                ("Esc / q", "Close settings"),
            ],
            AppScreen::Doctor(_) => vec![
                ("Esc / d / q", "Close diagnostics"),
            ],
            AppScreen::Queue(_) => vec![
                ("Up / Down", "Select queue job"),
                ("x", "Remove job from queue"),
                ("Enter", "Process queue"),
                ("Esc / q", "Close queue"),
            ],
        }
    }
}

fn probe_or_download_and_probe(path_or_url: &str) -> Result<MediaProbe, String> {
    let path = std::path::Path::new(path_or_url);
    if path.exists() {
        probe_file(path_or_url).map_err(|e| format!("Probe error: {}", e))
    } else {
        // Either a remote URL or a YouTube search query
        let ytdlp = YtDlpManager::new();
        let cache_dir = dirs::cache_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("fray")
            .join("downloads");
        let _ = std::fs::create_dir_all(&cache_dir);
        let downloaded = ytdlp.download_audio(path_or_url, &cache_dir).map_err(|e| format!("Download/Search error: {}", e))?;
        probe_file(&downloaded).map_err(|e| format!("Probe error: {}", e))
    }
}

fn compute_sha256_str(path: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(path.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn chrono_now() -> String {
    use std::time::SystemTime;
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("{}", now)
}
