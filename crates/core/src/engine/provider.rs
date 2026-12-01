//! Execution provider hardware detection and dynamic ONNX Runtime initialization.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use sysinfo::System;

/// Supported ONNX Runtime Execution Providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExecutionProvider {
    Cpu,
    OpenVino,
    Cuda,
    Migraphx,
    CoreMl,
    DirectMl,
}

impl ExecutionProvider {
    pub fn id(&self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::OpenVino => "openvino",
            Self::Cuda => "cuda",
            Self::Migraphx => "migraphx",
            Self::CoreMl => "coreml",
            Self::DirectMl => "directml",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Cpu => "CPU (Default Fallback)",
            Self::OpenVino => "Intel OpenVINO (CPU/iGPU/NPU)",
            Self::Cuda => "NVIDIA CUDA (Tensor Cores)",
            Self::Migraphx => "AMD MIGraphX (ROCm)",
            Self::CoreMl => "Apple Silicon Neural Engine (CoreML)",
            Self::DirectMl => "DirectML (Windows DirectX 12)",
        }
    }

    pub fn is_accelerator(&self) -> bool {
        !matches!(self, Self::Cpu)
    }
}

/// Hardware diagnosis result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub cpu_brand: String,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub total_memory_mb: u64,
    pub available_memory_mb: u64,
    pub has_intel_gpu: bool,
    pub has_nvidia_gpu: bool,
    pub has_amd_gpu: bool,
    pub has_apple_silicon: bool,
    pub recommended_provider: ExecutionProvider,
    pub recommended_reason: String,
}

/// Detect host hardware and determine optimal Execution Provider.
pub fn detect_hardware() -> HardwareProfile {
    let mut sys = System::new_all();
    sys.refresh_all();

    let cpus = sys.cpus();
    let cpu_brand = if !cpus.is_empty() {
        cpus[0].brand().to_string()
    } else {
        "Unknown CPU".to_string()
    };

    let physical_cores = sys.physical_core_count().unwrap_or(2).max(1);
    let logical_cores = cpus.len().max(physical_cores);
    let total_memory_mb = sys.total_memory() / (1024 * 1024);
    let available_memory_mb = sys.available_memory() / (1024 * 1024);

    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;

    let has_apple_silicon = os == "macos" && arch == "aarch64";

    // Detect GPUs via sysfs / lspci / PATH heuristics
    let (has_nvidia, has_intel, has_amd) = probe_gpus();

    let (recommended_provider, recommended_reason) = if has_apple_silicon {
        (
            ExecutionProvider::CoreMl,
            "Apple Silicon Neural Engine detected via CoreML".to_string(),
        )
    } else if has_nvidia {
        (
            ExecutionProvider::Cuda,
            "NVIDIA CUDA GPU detected".to_string(),
        )
    } else if has_intel && (cpu_brand.to_lowercase().contains("intel") || has_intel) {
        (
            ExecutionProvider::OpenVino,
            "Intel processor/iGPU detected; OpenVINO provides accelerated SIMD/GPU inference".to_string(),
        )
    } else if has_amd {
        (
            ExecutionProvider::Migraphx,
            "AMD GPU detected with ROCm MIGraphX support".to_string(),
        )
    } else if os == "windows" {
        (
            ExecutionProvider::DirectMl,
            "Windows DirectX 12 hardware acceleration via DirectML".to_string(),
        )
    } else {
        (
            ExecutionProvider::Cpu,
            "Standard multi-threaded CPU inference".to_string(),
        )
    };

    HardwareProfile {
        cpu_brand,
        physical_cores,
        logical_cores,
        total_memory_mb,
        available_memory_mb,
        has_intel_gpu: has_intel,
        has_nvidia_gpu: has_nvidia,
        has_amd_gpu: has_amd,
        has_apple_silicon,
        recommended_provider,
        recommended_reason,
    }
}

fn probe_gpus() -> (bool, bool, bool) {
    let mut nvidia = false;
    let mut intel = false;
    let mut amd = false;

    // Check /sys/bus/pci/devices on Linux
    if let Ok(entries) = std::fs::read_dir("/sys/bus/pci/devices") {
        for entry in entries.flatten() {
            let vendor_path = entry.path().join("vendor");
            if let Ok(vendor_hex) = std::fs::read_to_string(vendor_path) {
                let v = vendor_hex.trim().to_lowercase();
                if v.contains("0x10de") {
                    nvidia = true;
                } else if v.contains("0x8086") {
                    intel = true;
                } else if v.contains("0x1002") {
                    amd = true;
                }
            }
        }
    }

    // Check nvidia-smi in PATH cleanly across Unix & Windows
    if !nvidia {
        let smi = if cfg!(target_os = "windows") { "nvidia-smi.exe" } else { "nvidia-smi" };
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                if dir.join(smi).is_file() {
                    nvidia = true;
                    break;
                }
            }
        }
    }

    (nvidia, intel, amd)
}

/// Locate or prepare the ONNX Runtime dynamic library for the requested provider.
pub fn get_ort_dylib_path(provider: ExecutionProvider) -> Option<PathBuf> {
    let data_dir = dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("fray").join("runtimes");
    let ext = if cfg!(target_os = "windows") {
        "dll"
    } else if cfg!(target_os = "macos") {
        "dylib"
    } else {
        "so"
    };

    let provider_name = provider.id();
    let specific_path = data_dir.join(format!("libonnxruntime_{}.{}", provider_name, ext));
    if specific_path.exists() {
        return Some(specific_path);
    }

    let default_path = data_dir.join(format!("libonnxruntime.{}", ext));
    if default_path.exists() {
        return Some(default_path);
    }

    None
}
