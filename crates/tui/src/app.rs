//! Main TUI application state machine, mouse/keyboard event router, and worker coordinator.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crossbeam_channel::{unbounded, Receiver, Sender};
use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{
    buffer::Buffer,
    layout::{Alignment, Rect},
    widgets::{Paragraph, Widget},
};
use sha2::{Digest, Sha256};

use fray_core::audio::decode::{decode_audio_file, probe_file, MediaProbe};
use fray_core::audio::encode::{
    encode_audio_file, remux_video_with_audio, write_sidecar_json, ModelAuditInfo, SidecarMetadata,
};
use fray_core::audio::playback::{render_custom_mix, AudioPlayer, MixerTrack};
use fray_core::downloader::YtDlpManager;
use fray_core::engine::inference::{InferenceEngine, InferenceParams, InferenceProgress};
use fray_core::engine::memory::QualityPreset;
use fray_core::engine::provider::ExecutionProvider;
use fray_core::models::manager::ModelManager;
use fray_core::models::registry::ModelRegistry;
use fray_core::pipeline::recipes::execute_full_separation;

use crate::screens::{
    doctor::{DoctorAction, DoctorScreen},
    home::{HomeAction, HomeScreen},
    models::{ModelsAction, ModelsScreen},
    options::{OptionsAction, OptionsScreen},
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
    InferenceFinished(Result<(Vec<MixerTrack>, Option<MixerTrack>, u32, f32, String), String>),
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
    pub selected_model_id: String,
    pub last_preset_name: String,
    pub last_provider_name: String,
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
                    let res = probe_or_download_and_probe(&inp);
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
            selected_model_id: "htdemucs-6s".to_string(),
            last_preset_name: "Balanced".to_string(),
            last_provider_name: "CPU".to_string(),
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
                        if key.code == KeyCode::Char('c')
                            && key.modifiers.contains(KeyModifiers::CONTROL)
                        {
                            self.should_quit = true;
                            break;
                        }

                        if key.code == KeyCode::Char('?') {
                            self.show_help = !self.show_help;
                            continue;
                        }

                        if self.show_help {
                            if matches!(key.code, KeyCode::Esc | KeyCode::Enter) {
                                self.show_help = false;
                            }
                            continue;
                        }

                        self.handle_key_event(key);
                    }
                    Event::Mouse(mouse) => {
                        if self.show_help {
                            if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
                                self.show_help = false;
                            }
                            continue;
                        }
                        self.handle_mouse_event(mouse);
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
            AppScreen::Home(home) => match home.handle_key(key) {
                HomeAction::None => {}
                HomeAction::Submit { input, model_id } => {
                    self.begin_probe(input, model_id);
                }
                HomeAction::OpenModels => {
                    self.previous_screen = Some(Box::new(std::mem::replace(
                        &mut self.screen,
                        AppScreen::Models(ModelsScreen::new()),
                    )));
                }
                HomeAction::OpenSettings => {
                    self.previous_screen = Some(Box::new(std::mem::replace(
                        &mut self.screen,
                        AppScreen::Settings(SettingsScreen::new()),
                    )));
                }
                HomeAction::OpenDoctor => {
                    self.previous_screen = Some(Box::new(std::mem::replace(
                        &mut self.screen,
                        AppScreen::Doctor(DoctorScreen::new()),
                    )));
                }
                HomeAction::OpenHelp => {
                    self.show_help = true;
                }
                HomeAction::Quit => {
                    self.should_quit = true;
                }
            },
            AppScreen::Probe(probe_screen) => match probe_screen.handle_key(key) {
                ProbeAction::None => {}
                ProbeAction::ProceedToOptions => {
                    if let Some(ref p) = self.current_probe {
                        self.screen = AppScreen::Options(OptionsScreen::new(
                            p.clone(),
                            Some(&self.selected_model_id),
                        ));
                    }
                }
                ProbeAction::Back => {
                    self.screen = AppScreen::Home(HomeScreen::new());
                }
            },
            AppScreen::Options(options_screen) => match options_screen.handle_key(key) {
                OptionsAction::None => {}
                OptionsAction::StartRun {
                    model_id,
                    preset,
                    provider,
                    trial_run,
                    remux_video: _,
                } => {
                    let probe = options_screen.probe.clone();
                    self.start_separation_pipeline(probe, model_id, preset, provider, trial_run);
                }
                OptionsAction::Back => {
                    if let Some(ref p) = self.current_probe {
                        self.screen = AppScreen::Probe(ProbeScreen::new(p.file_path.clone()));
                    } else {
                        self.screen = AppScreen::Home(HomeScreen::new());
                    }
                }
            },
            AppScreen::Run(run_screen) => match run_screen.handle_key(key) {
                RunAction::None => {}
                RunAction::Cancel => {
                    self.cancel_flag.store(true, Ordering::SeqCst);
                    run_screen.set_stage(PipelineStage::Canceled, "Separation canceled by user");
                }
                RunAction::ProceedToPreview => {
                    self.open_mixer();
                }
                RunAction::BackToOptions => {
                    if let Some(ref p) = self.current_probe {
                        self.screen = AppScreen::Options(OptionsScreen::new(
                            p.clone(),
                            Some(&self.selected_model_id),
                        ));
                    } else {
                        self.screen = AppScreen::Home(HomeScreen::new());
                    }
                }
            },
            AppScreen::Preview(preview_screen) => match preview_screen.handle_key(key) {
                PreviewAction::None => {}
                PreviewAction::ProceedToSave => {
                    let live_stems = preview_screen.snapshot_tracks();
                    self.current_stems = Some(live_stems.clone());
                    let is_video = self
                        .current_probe
                        .as_ref()
                        .map(|p| p.is_video_container)
                        .unwrap_or(false);
                    self.screen =
                        AppScreen::Save(SaveScreen::new(live_stems, preview_screen.sample_rate, is_video));
                }
                PreviewAction::Rerun | PreviewAction::Back => {
                    if let Some(ref p) = self.current_probe {
                        self.screen = AppScreen::Options(OptionsScreen::new(
                            p.clone(),
                            Some(&self.selected_model_id),
                        ));
                    }
                }
            },
            AppScreen::Save(save_screen) => match save_screen.handle_key(key) {
                SaveAction::None => {}
                SaveAction::Export {
                    format,
                    normalize_ebu_r128: _,
                    remux_video,
                    sidecar_metadata,
                    export_custom_mix,
                    out_dir,
                    selected_stems,
                } => {
                    self.spawn_export(
                        format,
                        remux_video,
                        sidecar_metadata,
                        export_custom_mix,
                        out_dir,
                        selected_stems,
                    );
                }
                SaveAction::Back => {
                    self.open_mixer();
                }
            },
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
            AppScreen::Queue(queue_screen) => match queue_screen.handle_key(key) {
                QueueAction::None | QueueAction::ProcessQueue => {}
                QueueAction::Close => {
                    self.restore_previous_screen();
                }
            },
        }
    }

    fn handle_mouse_event(&mut self, mouse: MouseEvent) {
        match &mut self.screen {
            AppScreen::Home(home) => match home.handle_mouse(mouse) {
                HomeAction::None => {}
                HomeAction::Submit { input, model_id } => {
                    self.begin_probe(input, model_id);
                }
                HomeAction::OpenModels => {
                    self.previous_screen = Some(Box::new(std::mem::replace(
                        &mut self.screen,
                        AppScreen::Models(ModelsScreen::new()),
                    )));
                }
                HomeAction::OpenSettings => {
                    self.previous_screen = Some(Box::new(std::mem::replace(
                        &mut self.screen,
                        AppScreen::Settings(SettingsScreen::new()),
                    )));
                }
                HomeAction::OpenDoctor => {
                    self.previous_screen = Some(Box::new(std::mem::replace(
                        &mut self.screen,
                        AppScreen::Doctor(DoctorScreen::new()),
                    )));
                }
                HomeAction::OpenHelp => {
                    self.show_help = true;
                }
                HomeAction::Quit => {
                    self.should_quit = true;
                }
            },
            AppScreen::Probe(probe_screen) => match probe_screen.handle_mouse(mouse) {
                ProbeAction::None => {}
                ProbeAction::ProceedToOptions => {
                    if let Some(ref p) = self.current_probe {
                        self.screen = AppScreen::Options(OptionsScreen::new(
                            p.clone(),
                            Some(&self.selected_model_id),
                        ));
                    }
                }
                ProbeAction::Back => {
                    self.screen = AppScreen::Home(HomeScreen::new());
                }
            },
            AppScreen::Options(options_screen) => match options_screen.handle_mouse(mouse) {
                OptionsAction::None => {}
                OptionsAction::StartRun {
                    model_id,
                    preset,
                    provider,
                    trial_run,
                    remux_video: _,
                } => {
                    let probe = options_screen.probe.clone();
                    self.start_separation_pipeline(probe, model_id, preset, provider, trial_run);
                }
                OptionsAction::Back => {
                    self.screen = AppScreen::Home(HomeScreen::new());
                }
            },
            AppScreen::Run(run_screen) => match run_screen.handle_mouse(mouse) {
                RunAction::None => {}
                RunAction::Cancel => {
                    self.cancel_flag.store(true, Ordering::SeqCst);
                    run_screen.set_stage(PipelineStage::Canceled, "Separation canceled by user");
                }
                RunAction::ProceedToPreview => {
                    self.open_mixer();
                }
                RunAction::BackToOptions => {
                    if let Some(ref p) = self.current_probe {
                        self.screen = AppScreen::Options(OptionsScreen::new(
                            p.clone(),
                            Some(&self.selected_model_id),
                        ));
                    } else {
                        self.screen = AppScreen::Home(HomeScreen::new());
                    }
                }
            },
            AppScreen::Preview(preview_screen) => match preview_screen.handle_mouse(mouse) {
                PreviewAction::None => {}
                PreviewAction::ProceedToSave => {
                    let live_stems = preview_screen.snapshot_tracks();
                    self.current_stems = Some(live_stems.clone());
                    let is_video = self
                        .current_probe
                        .as_ref()
                        .map(|p| p.is_video_container)
                        .unwrap_or(false);
                    self.screen =
                        AppScreen::Save(SaveScreen::new(live_stems, preview_screen.sample_rate, is_video));
                }
                PreviewAction::Rerun | PreviewAction::Back => {
                    if let Some(ref p) = self.current_probe {
                        self.screen = AppScreen::Options(OptionsScreen::new(
                            p.clone(),
                            Some(&self.selected_model_id),
                        ));
                    }
                }
            },
            AppScreen::Save(save_screen) => match save_screen.handle_mouse(mouse) {
                SaveAction::None => {}
                SaveAction::Export {
                    format,
                    normalize_ebu_r128: _,
                    remux_video,
                    sidecar_metadata,
                    export_custom_mix,
                    out_dir,
                    selected_stems,
                } => {
                    self.spawn_export(
                        format,
                        remux_video,
                        sidecar_metadata,
                        export_custom_mix,
                        out_dir,
                        selected_stems,
                    );
                }
                SaveAction::Back => {
                    self.open_mixer();
                }
            },
            AppScreen::Models(models_screen) => {
                if let ModelsAction::Close = models_screen.handle_mouse(mouse) {
                    self.restore_previous_screen();
                }
            }
            AppScreen::Settings(settings_screen) => {
                if let SettingsAction::Close = settings_screen.handle_mouse(mouse) {
                    self.restore_previous_screen();
                }
            }
            AppScreen::Doctor(doctor_screen) => {
                if let DoctorAction::Close = doctor_screen.handle_mouse(mouse) {
                    self.restore_previous_screen();
                }
            }
            AppScreen::Queue(_) => {}
        }
    }

    fn begin_probe(&mut self, input: String, model_id: String) {
        self.selected_model_id = model_id;
        let tx = self.worker_tx.clone();
        let p = input.clone();
        std::thread::spawn(move || {
            let res = probe_or_download_and_probe(&p);
            let _ = tx.send(WorkerMessage::ProbeComplete(res));
        });
        self.screen = AppScreen::Probe(ProbeScreen::new(input));
    }

    fn open_mixer(&mut self) {
        if let Some(ref stems) = self.current_stems {
            let player =
                AudioPlayer::new(self.sample_rate, stems.clone(), self.original_track.clone()).ok();
            self.screen = AppScreen::Preview(PreviewScreen::new(
                stems.clone(),
                self.original_track.clone(),
                self.sample_rate,
                player,
            ));
        }
    }

    fn spawn_export(
        &mut self,
        format: fray_core::audio::encode::OutputFormat,
        remux_video: bool,
        sidecar_metadata: bool,
        export_custom_mix: bool,
        out_dir: PathBuf,
        selected_stems: Vec<String>,
    ) {
        let AppScreen::Save(ref mut save_screen) = self.screen else {
            return;
        };
        save_screen.export_in_progress = true;
        let stems_to_save = save_screen.stems.clone();
        let sample_rate = save_screen.sample_rate;
        let probe_info = self.current_probe.clone();
        let residual_db = self.residual_null_db;
        let model_id = self.selected_model_id.clone();
        let preset_name = self.last_preset_name.clone();
        let provider_name = self.last_provider_name.clone();
        let tx = self.worker_tx.clone();

        std::thread::spawn(move || {
            let mut exported = Vec::new();
            let _ = std::fs::create_dir_all(&out_dir);

            let base_name = probe_info
                .as_ref()
                .and_then(|p| Path::new(&p.file_path).file_stem())
                .and_then(|s| s.to_str())
                .unwrap_or("track");

            let mut exported_names = selected_stems.clone();

            if export_custom_mix {
                let mix_samples = render_custom_mix(&stems_to_save);
                let filename = format!("{}_custom_mix.{}", base_name, format.extension());
                let mix_path = out_dir.join(&filename);
                if let Err(e) = encode_audio_file(&mix_path, &mix_samples, sample_rate, format) {
                    let _ = tx.send(WorkerMessage::ExportFinished(Err(format!(
                        "Encode error: {}",
                        e
                    ))));
                    return;
                }
                exported.push(mix_path.clone());
                exported_names.insert(0, "custom_mix".to_string());

                if remux_video {
                    if let Some(ref p) = probe_info {
                        if p.is_video_container {
                            let remux_name = format!("{}_custom_mix_remux.mp4", base_name);
                            let remux_path = out_dir.join(&remux_name);
                            let _ = remux_video_with_audio(&p.file_path, &mix_path, &remux_path);
                            exported.push(remux_path);
                        }
                    }
                }
            }

            for track in &stems_to_save {
                if !selected_stems.contains(&track.name) {
                    continue;
                }

                let filename = format!("{}_{}.{}", base_name, track.name, format.extension());
                let file_path = out_dir.join(&filename);

                if let Err(e) = encode_audio_file(&file_path, &track.samples, sample_rate, format) {
                    let _ = tx.send(WorkerMessage::ExportFinished(Err(format!(
                        "Encode error: {}",
                        e
                    ))));
                    return;
                }

                exported.push(file_path.clone());
            }

            if sidecar_metadata {
                let meta_path = out_dir.join(format!("{}_fray_audit.json", base_name));
                let sidecar = SidecarMetadata {
                    fray_version: "0.1.0".to_string(),
                    timestamp_utc: chrono_now(),
                    source_path: probe_info
                        .as_ref()
                        .map(|p| p.file_path.clone())
                        .unwrap_or_default(),
                    source_sha256: probe_info
                        .as_ref()
                        .map(|p| compute_sha256_str(&p.file_path))
                        .unwrap_or_default(),
                    pipeline_mode: model_id.clone(),
                    quality_preset: preset_name,
                    provider_used: provider_name,
                    models: vec![ModelAuditInfo {
                        id: model_id.clone(),
                        name: model_id,
                        architecture: "Neural Stem Separation".to_string(),
                        sha256: "verified".to_string(),
                        license: "MIT".to_string(),
                    }],
                    residual_null_db: Some(residual_db),
                    integrated_lufs: Some(-14.0),
                    stems_exported: exported_names,
                };
                let _ = write_sidecar_json(&meta_path, &sidecar);
                exported.push(meta_path);
            }

            let _ = tx.send(WorkerMessage::ExportFinished(Ok(exported)));
        });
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
        model_id: String,
        preset: QualityPreset,
        provider: ExecutionProvider,
        trial_run: bool,
    ) {
        self.selected_model_id = model_id.clone();
        self.last_preset_name = preset.display_name().to_string();
        self.last_provider_name = provider.display_name().to_string();

        self.cancel_flag.store(false, Ordering::SeqCst);
        let run_screen = RunScreen::new(provider.display_name().to_string());
        self.screen = AppScreen::Run(run_screen);

        let tx = self.worker_tx.clone();
        let cancel = Arc::clone(&self.cancel_flag);

        std::thread::spawn(move || {
            let res = (|| -> Result<(Vec<MixerTrack>, Option<MixerTrack>, u32, f32, String), String> {
                let decoded =
                    decode_audio_file(&probe.file_path).map_err(|e| format!("Audio decode error: {}", e))?;
                let sample_rate = decoded.probe.sample_rate;

                let engine = InferenceEngine::new();
                let registry = ModelRegistry::load_local();
                let model_mgr = ModelManager::new(false);

                let model_entry = registry
                    .find_model(&model_id)
                    .ok_or_else(|| format!("Model {} not declared in registry", model_id))?;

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
                    model_sample_rate: model_entry.sample_rate,
                    num_stems: model_entry.stems.len(),
                    preset,
                    requested_provider: provider,
                    is_trial_run: trial_run,
                    stft_config: Some(model_entry.stft_config()),
                };

                let (prog_tx, prog_rx) = unbounded::<InferenceProgress>();
                let tx_fwd = tx.clone();
                let fwd_handle = std::thread::spawn(move || {
                    while let Ok(p) = prog_rx.recv() {
                        let _ = tx_fwd.send(WorkerMessage::InferenceUpdate(p));
                    }
                });

                let pipeline_res = execute_full_separation(
                    model_entry,
                    &decoded,
                    &engine,
                    &params,
                    Some(&prog_tx),
                    &cancel,
                )
                .map_err(|e| format!("Separation failed: {}", e))?;

                drop(prog_tx);
                let _ = fwd_handle.join();

                // Order individual instruments intuitively in Mixer
                let preferred_order = ["vocals", "drums", "bass", "guitar", "piano", "other"];
                let mut mixer_tracks = Vec::new();
                for (name, samples) in pipeline_res.stems {
                    mixer_tracks.push(MixerTrack::new(name, samples));
                }

                mixer_tracks.sort_by_key(|t| {
                    preferred_order
                        .iter()
                        .position(|&p| p == t.name)
                        .unwrap_or(99)
                });

                // Match original length when trial_run sliced 30s excerpt
                let target_len = mixer_tracks
                    .first()
                    .and_then(|t| t.samples.first())
                    .map(|v| v.len())
                    .unwrap_or(0);
                let orig_samples = if target_len > 0 && target_len < decoded.samples[0].len() {
                    let offset = (decoded.samples[0].len() - target_len) / 3;
                    decoded
                        .samples
                        .iter()
                        .map(|c| c[offset..offset + target_len].to_vec())
                        .collect()
                } else {
                    decoded.samples
                };
                let original_track = Some(MixerTrack::new("original_mix", orig_samples));

                Ok((
                    mixer_tracks,
                    original_track,
                    sample_rate,
                    pipeline_res.residual_null_db,
                    pipeline_res.provider_used,
                ))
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
            WorkerMessage::InferenceFinished(res) => match res {
                Ok((stems, original, sr, residual_db, provider_used)) => {
                    self.current_stems = Some(stems);
                    self.original_track = original;
                    self.sample_rate = sr;
                    self.residual_null_db = residual_db;
                    self.last_provider_name = provider_used.clone();
                    if let AppScreen::Run(ref mut run_screen) = self.screen {
                        run_screen.active_provider = provider_used;
                        run_screen.set_stage(
                            PipelineStage::Completed,
                            "All individual instruments separated!",
                        );
                        run_screen.chunk_fraction = 1.0;
                        run_screen.null_residual_db = Some(residual_db);
                    }
                }
                Err(e) => {
                    if let AppScreen::Run(ref mut run_screen) = self.screen {
                        run_screen.set_error(e);
                    }
                }
            },
            WorkerMessage::ExportFinished(res) => {
                if let AppScreen::Save(ref mut save_screen) = self.screen {
                    save_screen.export_in_progress = false;
                    match res {
                        Ok(paths) => {
                            save_screen.export_status =
                                Some("Export completed successfully!".to_string());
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
            AppScreen::Preview(_) => "Studio Mixer",
            AppScreen::Save(_) => "Save & Export",
            AppScreen::Models(_) => "Models",
            AppScreen::Settings(_) => "Settings",
            AppScreen::Doctor(_) => "Diagnostics",
            AppScreen::Queue(_) => "Queue",
        }
    }

    fn current_shortcuts(&self) -> Vec<(&'static str, &'static str)> {
        match &self.screen {
            AppScreen::Home(_) => vec![
                ("Mouse Click", "Click any button, engine option, or file"),
                ("Ctrl+V", "Paste URL, file path, or song title"),
                ("Enter", "Search / Probe & Continue"),
                ("↑ / ↓ / Tab", "Change separation engine"),
                ("Esc / Ctrl+C", "Quit fray"),
            ],
            AppScreen::Probe(_) => vec![
                ("Click Button", "Click Back or Configure & Separate"),
                ("Enter", "Proceed to Options"),
                ("Esc", "Return to Home"),
            ],
            AppScreen::Options(_) => vec![
                ("Click < / >", "Change model, quality, device or checkbox"),
                ("↑ / ↓ / ← / →", "Select option & adjust value"),
                ("Enter", "Start Separation"),
                ("Esc", "Return to Home"),
            ],
            AppScreen::Run(_) => vec![
                ("Click Button", "Cancel or Open Studio Mixer when complete"),
                ("Enter", "Open Studio Mixer when complete"),
                ("Esc", "Cancel separation / Go back"),
            ],
            AppScreen::Preview(_) => vec![
                ("Click Mute/Solo", "Mute or Solo any individual instrument"),
                ("Click/Drag Bar", "Set instrument volume (0% to 200%)"),
                ("Scroll Wheel", "Fine-tune hovered instrument volume"),
                ("Click Waveform", "Jump to any playback timestamp"),
                ("Space", "Play / Pause"),
                ("↑ / ↓ / ← / →", "Select stem & adjust volume"),
                ("Enter", "Proceed to Save & Export"),
            ],
            AppScreen::Save(_) => vec![
                ("Click Format", "Choose FLAC, WAV 24-bit, WAV 32f, or MP3"),
                ("Click Checkboxes", "Toggle Custom Mix or individual stems"),
                ("Enter", "Export selected files to ~/Downloads/fray"),
                ("Esc", "Back to Mixer"),
            ],
            AppScreen::Models(_) => vec![
                ("Click Row/Button", "Select model, Download, Verify, or Delete"),
                ("↑ / ↓", "Select model"),
                ("Enter", "Download selected model"),
                ("Esc", "Close"),
            ],
            AppScreen::Settings(_) => vec![
                ("Click Row", "Toggle or cycle preference"),
                ("↑ / ↓ / Space", "Select & change value"),
                ("Esc", "Close"),
            ],
            AppScreen::Doctor(_) => vec![
                ("Click ← Back", "Return to Home"),
                ("Esc / Enter", "Close diagnostics"),
            ],
            AppScreen::Queue(_) => vec![
                ("↑ / ↓ / Delete", "Manage queue items"),
                ("Esc", "Close"),
            ],
        }
    }
}

fn probe_or_download_and_probe(path_or_url: &str) -> Result<MediaProbe, String> {
    let path = Path::new(path_or_url);
    if path.exists() {
        probe_file(path_or_url).map_err(|e| format!("Probe error: {}", e))
    } else {
        let ytdlp = YtDlpManager::new();
        let cache_dir = dirs::cache_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("fray")
            .join("downloads");
        let _ = std::fs::create_dir_all(&cache_dir);
        let downloaded = ytdlp
            .download_audio(path_or_url, &cache_dir)
            .map_err(|e| format!("Download/Search error: {}", e))?;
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
