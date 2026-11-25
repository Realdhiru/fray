//! Audio decoding, encoding, format probing, and playback mixer.

pub mod decode;
pub mod encode;
pub mod playback;

pub use decode::{decode_audio_file, probe_file, DecodedAudio, MediaProbe};
pub use encode::{encode_audio_file, remux_video_with_audio, write_sidecar_json, OutputFormat, SidecarMetadata};
pub use playback::{AudioPlayer, MixerState, MixerTrack};
