#!/usr/bin/env python3
"""
Fray Maintainer Tool: Numerical Parity Verification.

Validates that Rust STFT + ONNX Runtime output achieves > 60 dB SNR
relative to native PyTorch reference separation outputs.
"""

import argparse
import sys
from pathlib import Path

import numpy as np


def compute_snr_db(reference: np.ndarray, estimated: np.ndarray) -> float:
    """
    Computes Signal-to-Noise Ratio (SNR) in decibels.
    SNR = 10 * log10( ||ref||^2 / ||ref - est||^2 )
    """
    signal_power = np.sum(reference ** 2)
    noise_power = np.sum((reference - estimated) ** 2)
    if noise_power == 0:
        return 120.0
    if signal_power == 0:
        return 0.0
    return float(10.0 * np.log10(signal_power / noise_power))


def verify_parity(ref_path: Path, rust_path: Path, threshold_db: float = 60.0):
    print(f"[*] Comparing PyTorch reference: {ref_path}")
    print(f"[*] Against Rust STFT + ONNX:    {rust_path}")
    
    # Load audio waveforms (supports .npy or .wav)
    if ref_path.suffix == ".npy":
        ref = np.load(str(ref_path))
        est = np.load(str(rust_path))
    else:
        import soundfile as sf
        ref, _ = sf.read(str(ref_path))
        est, _ = sf.read(str(rust_path))
        
    min_len = min(len(ref), len(est))
    ref = ref[:min_len]
    est = est[:min_len]
    
    snr = compute_snr_db(ref, est)
    max_diff = float(np.max(np.abs(ref - est)))
    rms_diff = float(np.sqrt(np.mean((ref - est) ** 2)))
    
    print("\n--- Numerical Parity Report ---")
    print(f"  Signal-to-Noise Ratio (SNR): {snr:6.2f} dB  (Threshold: > {threshold_db:.1f} dB)")
    print(f"  Max Absolute Difference:     {max_diff:10.6f}")
    print(f"  Root Mean Square (RMS) Diff: {rms_diff:10.6f}")
    
    if snr >= threshold_db:
        print("\n[+] PASS: Numerical parity verified within studio tolerance.")
        sys.exit(0)
    else:
        print(f"\n[-] FAIL: Parity SNR ({snr:.2f} dB) fell below required threshold ({threshold_db:.1f} dB).")
        sys.exit(1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Verify parity between PyTorch and Rust audio outputs")
    parser.add_argument("--reference", type=Path, required=True, help="Path to PyTorch reference audio")
    parser.add_argument("--rust-output", type=Path, required=True, help="Path to Rust fray output audio")
    parser.add_argument("--threshold-db", type=float, default=60.0, help="Required SNR threshold in dB")
    args = parser.parse_args()
    
    verify_parity(args.reference, args.rust_output, args.threshold_db)
