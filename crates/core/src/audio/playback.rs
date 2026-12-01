//! Real-time in-memory audio playback and multitrack mixer using `cpal`.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Stream, StreamConfig};
use parking_lot::RwLock;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlaybackError {
    #[error("No audio output device found: {0}")]
    DeviceNotFound(String),
    #[error("Device configuration error: {0}")]
    ConfigError(String),
    #[error("Playback stream build error: {0}")]
    StreamBuildError(String),
    #[error("Audio playback error: {0}")]
    Playback(String),
}

/// Track configuration for each stem in the mixer.
#[derive(Debug, Clone)]
pub struct MixerTrack {
    pub name: String,
    pub samples: Vec<Vec<f32>>, // [channels][samples]
    pub gain: f32,
    pub muted: bool,
    pub solo: bool,
    pub current_peak: f32,
}

impl MixerTrack {
    pub fn new(name: impl Into<String>, samples: Vec<Vec<f32>>) -> Self {
        Self {
            name: name.into(),
            samples,
            gain: 1.0,
            muted: false,
            solo: false,
            current_peak: 0.0,
        }
    }
}

/// Internal shared mixer state across audio callback and UI thread.
pub struct MixerState {
    pub tracks: Vec<MixerTrack>,
    pub original_track: Option<MixerTrack>,
    pub is_playing: bool,
    pub a_b_listen_original: bool,
    pub playhead_frame: usize,
    pub total_frames: usize,
    pub sample_rate: u32,
    pub loop_enabled: bool,
    pub loop_start_frame: usize,
    pub loop_end_frame: usize,
    pub master_gain: f32,
    pub master_peak: f32,
}

/// Audio player engine managing the cpal output stream.
pub struct AudioPlayer {
    state: Arc<RwLock<MixerState>>,
    _stream: Option<Stream>,
    _is_active: Arc<AtomicBool>,
}

impl AudioPlayer {
    pub fn new(
        sample_rate: u32,
        tracks: Vec<MixerTrack>,
        original_track: Option<MixerTrack>,
    ) -> Result<Self, PlaybackError> {
        let total_frames = tracks
            .iter()
            .map(|t| if !t.samples.is_empty() { t.samples[0].len() } else { 0 })
            .max()
            .unwrap_or(0);

        let state = Arc::new(RwLock::new(MixerState {
            tracks,
            original_track,
            is_playing: false,
            a_b_listen_original: false,
            playhead_frame: 0,
            total_frames,
            sample_rate,
            loop_enabled: false,
            loop_start_frame: 0,
            loop_end_frame: total_frames,
            master_gain: 1.0,
            master_peak: 0.0,
        }));

        let is_active = Arc::new(AtomicBool::new(true));

        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| PlaybackError::DeviceNotFound("No default output device".to_string()))?;

        let config: StreamConfig = StreamConfig {
            channels: 2,
            sample_rate,
            buffer_size: cpal::BufferSize::Default,
        };

        let state_clone = Arc::clone(&state);
        let stream = device
            .build_output_stream(
                config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    write_audio_data(data, &state_clone);
                },
                |err| {
                    tracing::error!("CPAL audio stream error: {}", err);
                },
                None,
            )
            .map_err(|e| PlaybackError::StreamBuildError(e.to_string()))?;

        stream.play().map_err(|e| PlaybackError::Playback(e.to_string()))?;

        Ok(Self {
            state,
            _stream: Some(stream),
            _is_active: is_active,
        })
    }

    pub fn state(&self) -> Arc<RwLock<MixerState>> {
        Arc::clone(&self.state)
    }

    pub fn play(&self) {
        let mut st = self.state.write();
        st.is_playing = true;
    }

    pub fn pause(&self) {
        let mut st = self.state.write();
        st.is_playing = false;
    }

    pub fn toggle_play(&self) -> bool {
        let mut st = self.state.write();
        st.is_playing = !st.is_playing;
        st.is_playing
    }

    pub fn seek_to_seconds(&self, seconds: f64) {
        let mut st = self.state.write();
        let target_frame = ((seconds * (st.sample_rate as f64)).round() as usize).min(st.total_frames);
        st.playhead_frame = target_frame;
    }

    pub fn seek_to_ratio(&self, ratio: f64) {
        let mut st = self.state.write();
        let target_frame = ((ratio.clamp(0.0, 1.0) * (st.total_frames as f64)).round() as usize).min(st.total_frames);
        st.playhead_frame = target_frame;
    }

    pub fn toggle_ab(&self) -> bool {
        let mut st = self.state.write();
        st.a_b_listen_original = !st.a_b_listen_original;
        st.a_b_listen_original
    }

    pub fn set_stem_gain(&self, stem_idx: usize, gain: f32) {
        let mut st = self.state.write();
        if stem_idx < st.tracks.len() {
            st.tracks[stem_idx].gain = gain.clamp(0.0, 2.0);
        }
    }

    pub fn toggle_stem_mute(&self, stem_idx: usize) {
        let mut st = self.state.write();
        if stem_idx < st.tracks.len() {
            st.tracks[stem_idx].muted = !st.tracks[stem_idx].muted;
        }
    }

    pub fn toggle_stem_solo(&self, stem_idx: usize) {
        let mut st = self.state.write();
        if stem_idx < st.tracks.len() {
            st.tracks[stem_idx].solo = !st.tracks[stem_idx].solo;
        }
    }

    pub fn reset_all_tracks(&self) {
        let mut st = self.state.write();
        for track in &mut st.tracks {
            track.gain = 1.0;
            track.muted = false;
            track.solo = false;
        }
        st.a_b_listen_original = false;
    }
}

/// Render current live mixer state (gains, mutes, solos) into stereo planar samples `[2][total_frames]`.
pub fn render_custom_mix(tracks: &[MixerTrack]) -> Vec<Vec<f32>> {
    let total_frames = tracks
        .iter()
        .map(|t| t.samples.first().map(|c| c.len()).unwrap_or(0))
        .max()
        .unwrap_or(0);

    let mut out_l = vec![0.0f32; total_frames];
    let mut out_r = vec![0.0f32; total_frames];
    let any_solo = tracks.iter().any(|t| t.solo);

    for track in tracks {
        if track.muted || (any_solo && !track.solo) {
            continue;
        }
        let ch0 = match track.samples.first() {
            Some(c) => c,
            None => continue,
        };
        let ch1 = track.samples.get(1).unwrap_or(ch0);
        let gain = track.gain;

        for i in 0..total_frames {
            let l = ch0.get(i).copied().unwrap_or(0.0) * gain;
            let r = ch1.get(i).copied().unwrap_or(0.0) * gain;
            out_l[i] += l;
            out_r[i] += r;
        }
    }

    for i in 0..total_frames {
        out_l[i] = out_l[i].clamp(-1.0, 1.0);
        out_r[i] = out_r[i].clamp(-1.0, 1.0);
    }

    vec![out_l, out_r]
}

fn write_audio_data(data: &mut [f32], state_lock: &Arc<RwLock<MixerState>>) {
    let mut st = state_lock.write();
    if !st.is_playing || st.total_frames == 0 {
        data.fill(0.0);
        st.master_peak = 0.0;
        return;
    }

    let frames_to_write = data.len() / 2;
    let any_solo = st.tracks.iter().any(|t| t.solo);
    let mut master_max_abs: f32 = 0.0;

    for i in 0..frames_to_write {
        let frame_pos = st.playhead_frame;

        if frame_pos >= st.total_frames
            || (st.loop_enabled && frame_pos >= st.loop_end_frame)
        {
            if st.loop_enabled {
                st.playhead_frame = st.loop_start_frame;
            } else {
                st.is_playing = false;
                // zero fill remainder
                for j in (i * 2)..data.len() {
                    data[j] = 0.0;
                }
                break;
            }
        }

        let curr_pos = st.playhead_frame;

        let (left_sample, right_sample) = if st.a_b_listen_original {
            if let Some(ref orig) = st.original_track {
                let l = if curr_pos < orig.samples[0].len() { orig.samples[0][curr_pos] } else { 0.0 };
                let r = if orig.samples.len() > 1 && curr_pos < orig.samples[1].len() { orig.samples[1][curr_pos] } else { l };
                (l * orig.gain, r * orig.gain)
            } else {
                (0.0, 0.0)
            }
        } else {
            let mut l_sum = 0.0f32;
            let mut r_sum = 0.0f32;

            for track in st.tracks.iter_mut() {
                if track.muted || (any_solo && !track.solo) {
                    continue;
                }
                let l = if curr_pos < track.samples[0].len() { track.samples[0][curr_pos] } else { 0.0 };
                let r = if track.samples.len() > 1 && curr_pos < track.samples[1].len() { track.samples[1][curr_pos] } else { l };

                let track_l = l * track.gain;
                let track_r = r * track.gain;

                let peak = track_l.abs().max(track_r.abs());
                track.current_peak = track.current_peak * 0.8 + peak * 0.2;

                l_sum += track_l;
                r_sum += track_r;
            }

            (l_sum, r_sum)
        };

        let master_gain = st.master_gain;
        let out_l = (left_sample * master_gain).clamp(-1.0, 1.0);
        let out_r = (right_sample * master_gain).clamp(-1.0, 1.0);

        let peak = out_l.abs().max(out_r.abs());
        if peak > master_max_abs {
            master_max_abs = peak;
        }

        data[i * 2] = out_l;
        data[i * 2 + 1] = out_r;

        st.playhead_frame += 1;
    }

    st.master_peak = st.master_peak * 0.7 + master_max_abs * 0.3;
}
