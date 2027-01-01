//! Zero-dependency cross-OS binary header inspection (ELF, PE, Mach-O, WebAssembly, Shebang).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vorqex_core::{CpuArch, OsFamily};
use vorqex_security::sha256_hex;

use crate::error::{NativeExecError, Result};

/// Executable binary format detected from file magic bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BinaryFormat {
    /// ELF executable or PIE binary (Linux, BSD, Android).
    ElfExecutable,
    /// ELF shared library (`ET_DYN` non-PIE or `.so`).
    ElfSharedObject,
    /// Windows PE/COFF executable (`.exe`).
    PeExecutable,
    /// macOS Mach-O or Universal Fat binary.
    MachO,
    /// Executable script starting with `#!`.
    ShebangScript,
    /// WebAssembly binary module (`\0asm`) — should route to WASM engine.
    WasmModule,
    /// Unrecognized binary format.
    Unknown,
}

/// Inspected metadata for a binary on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BinaryMetadata {
    /// Path to the inspected binary.
    pub path: PathBuf,
    /// File size in bytes.
    pub size_bytes: u64,
    /// Detected executable format.
    pub format: BinaryFormat,
    /// Detected target CPU architecture if encoded in the binary header.
    pub detected_arch: Option<CpuArch>,
    /// Lowercase hex SHA-256 digest of the binary contents.
    pub sha256: String,
    /// Whether the file has executable permission bits set (always `true` on non-Unix).
    pub is_executable: bool,
}

impl BinaryMetadata {
    /// Checks whether this binary format and detected architecture are compatible with `(os, arch)`.
    #[must_use]
    pub fn is_compatible_with(&self, os: &OsFamily, arch: &CpuArch) -> bool {
        let format_ok = matches!(
            (&self.format, os),
            (
                BinaryFormat::ElfExecutable | BinaryFormat::ElfSharedObject,
                OsFamily::Linux
                    | OsFamily::FreeBsd
                    | OsFamily::OpenBsd
                    | OsFamily::NetBsd
                    | OsFamily::Android,
            ) | (BinaryFormat::PeExecutable, OsFamily::Windows)
                | (BinaryFormat::MachO, OsFamily::MacOs)
                | (BinaryFormat::ShebangScript, _)
        );

        if !format_ok {
            return false;
        }

        if let Some(ref bin_arch) = self.detected_arch {
            return bin_arch == arch;
        }
        true
    }
}

/// Inspects a binary file's magic header, architecture, executable bit, and SHA-256 digest.
pub fn inspect_binary(path: &Path) -> Result<BinaryMetadata> {
    let bytes = fs::read(path).map_err(|e| NativeExecError::io(path, e))?;
    let meta = fs::metadata(path).map_err(|e| NativeExecError::io(path, e))?;
    let (format, detected_arch) = detect_format_and_arch(&bytes);
    let sha256 = sha256_hex(&bytes);
    let is_executable = check_executable_bit(&meta);

    Ok(BinaryMetadata {
        path: path.to_path_buf(),
        size_bytes: meta.len(),
        format,
        detected_arch,
        sha256,
        is_executable,
    })
}

/// Detects [`BinaryFormat`] and optional [`CpuArch`] directly from raw header bytes.
#[must_use]
pub fn detect_format_and_arch(bytes: &[u8]) -> (BinaryFormat, Option<CpuArch>) {
    // WebAssembly: \0asm
    if bytes.starts_with(b"\0asm") {
        return (BinaryFormat::WasmModule, None);
    }

    // Shebang script: #!
    if bytes.starts_with(b"#!") {
        return (BinaryFormat::ShebangScript, None);
    }

    // ELF: \x7FELF
    if bytes.len() >= 20 && bytes.starts_with(b"\x7fELF") {
        let is_little_endian = bytes[5] == 1;
        let e_type = read_u16(bytes, 16, is_little_endian);
        let e_machine = read_u16(bytes, 18, is_little_endian);

        let arch = match e_machine {
            62 => Some(CpuArch::X86_64),  // EM_X86_64
            183 => Some(CpuArch::AArch64), // EM_AARCH64
            40 => Some(CpuArch::Arm),     // EM_ARM
            _ => None,
        };
        let format = match e_type {
            3 => BinaryFormat::ElfSharedObject, // ET_DYN (also modern PIE executables)
            _ => BinaryFormat::ElfExecutable,
        };
        return (format, arch);
    }

    // Windows PE: "MZ"
    if bytes.len() >= 64 && bytes.starts_with(b"MZ") {
        let pe_offset = u32::from_le_bytes([bytes[60], bytes[61], bytes[62], bytes[63]]) as usize;
        if bytes.len() >= pe_offset + 6 && &bytes[pe_offset..pe_offset + 4] == b"PE\0\0" {
            let machine = u16::from_le_bytes([bytes[pe_offset + 4], bytes[pe_offset + 5]]);
            let arch = match machine {
                0x8664 => Some(CpuArch::X86_64),
                0xAA64 => Some(CpuArch::AArch64),
                0x01C0 | 0x01C4 => Some(CpuArch::Arm),
                _ => None,
            };
            return (BinaryFormat::PeExecutable, arch);
        }
        return (BinaryFormat::PeExecutable, None);
    }

    // macOS Mach-O / Universal Fat magic numbers
    if bytes.len() >= 4 {
        let magic = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if matches!(
            magic,
            0xFEED_FACE | 0xFEED_FACF | 0xCEFA_EDFE | 0xCFFA_EDFE | 0xCAFE_BABE
        ) {
            return (BinaryFormat::MachO, None);
        }
    }

    (BinaryFormat::Unknown, None)
}

const fn read_u16(bytes: &[u8], offset: usize, little_endian: bool) -> u16 {
    if little_endian {
        u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
    } else {
        u16::from_be_bytes([bytes[offset], bytes[offset + 1]])
    }
}

fn check_executable_bit(meta: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        (meta.permissions().mode() & 0o111) != 0
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_elf_pe_macho_wasm_and_shebang_headers() {
        // ELF x86_64 executable
        let mut elf = [0_u8; 24];
        elf[0..4].copy_from_slice(b"\x7fELF");
        elf[5] = 1; // little endian
        elf[16..18].copy_from_slice(&2_u16.to_le_bytes()); // ET_EXEC
        elf[18..20].copy_from_slice(&62_u16.to_le_bytes()); // EM_X86_64
        assert_eq!(
            detect_format_and_arch(&elf),
            (BinaryFormat::ElfExecutable, Some(CpuArch::X86_64))
        );

        // WebAssembly module
        assert_eq!(
            detect_format_and_arch(b"\0asm\x01\x00\x00\x00"),
            (BinaryFormat::WasmModule, None)
        );

        // Shebang script
        assert_eq!(
            detect_format_and_arch(b"#!/bin/sh\necho hi\n"),
            (BinaryFormat::ShebangScript, None)
        );

        // Mach-O 64-bit little-endian
        assert_eq!(
            detect_format_and_arch(&[0xCF, 0xFA, 0xED, 0xFE, 0, 0, 0, 0]),
            (BinaryFormat::MachO, None)
        );

        // Windows PE x86_64
        let mut pe = vec![0_u8; 128];
        pe[0..2].copy_from_slice(b"MZ");
        pe[60..64].copy_from_slice(&64_u32.to_le_bytes());
        pe[64..68].copy_from_slice(b"PE\0\0");
        pe[68..70].copy_from_slice(&0x8664_u16.to_le_bytes());
        assert_eq!(
            detect_format_and_arch(&pe),
            (BinaryFormat::PeExecutable, Some(CpuArch::X86_64))
        );
    }
}
