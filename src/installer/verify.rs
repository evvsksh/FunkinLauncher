use anyhow::Result;
use md5::{Digest, Md5};
use std::{
    fs,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// Returns the MD5 hash of a file
pub(super) fn md5_of(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Md5::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Reads the last part of a file
pub fn tail(path: &Path, max: u64) -> String {
    let read = || -> std::io::Result<Vec<u8>> {
        let mut file = File::open(path)?;
        let start = file.metadata()?.len().saturating_sub(max);
        file.seek(SeekFrom::Start(start))?;
        let mut bytes = Vec::new();
        file.take(max).read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    read()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

/// Type of executable file
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Elf { machine: u16 },
    Pe,
    MachO,
    Script,
}

impl Kind {
    /// Returns a display name for the executable type
    pub fn label(self) -> &'static str {
        match self {
            Kind::Elf { .. } => "Linux program",
            Kind::Pe if cfg!(windows) => "Windows program",
            Kind::Pe => "Windows program via Wine",
            Kind::MachO => "macOS program",
            Kind::Script => "Shell script",
        }
    }

    fn runs_here(self) -> bool {
        match self {
            Kind::Pe => true,
            Kind::Elf { machine } => {
                cfg!(target_os = "linux")
                    && machine
                        == if cfg!(target_arch = "aarch64") {
                            183
                        } else {
                            62
                        }
            }
            Kind::MachO => cfg!(target_os = "macos"),
            Kind::Script => cfg!(unix),
        }
    }
}

/// Detects the executable type of a file
pub fn kind_of(path: &Path) -> Option<Kind> {
    let mut file = File::open(path).ok()?;
    let mut head = [0; 20];
    let _ = (&mut file).take(20).read(&mut head).ok()?;
    let mut at = |offset: u64, buffer: &mut [u8]| {
        file.seek(SeekFrom::Start(offset)).ok()?;
        file.read_exact(buffer).ok()
    };
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();

    // Check Linux ELF executables and skip shared libraries
    if head.starts_with(b"\x7fELF") {
        let big = head[5] == 2;
        let word = |i: usize| {
            let b = [head[i], head[i + 1]];
            if big {
                u16::from_be_bytes(b)
            } else {
                u16::from_le_bytes(b)
            }
        };
        let library = name.ends_with(".so")
            || name.contains(".so.")
            || [".ndll", ".hdll", ".dso"].iter().any(|e| name.ends_with(e));
        return (matches!(word(16), 2 | 3) && !library).then(|| Kind::Elf { machine: word(18) });
    }
    // Check Windows PE executables
    if head.starts_with(b"MZ") {
        let mut pointer = [0; 4];
        at(0x3c, &mut pointer)?;
        let mut pe = [0; 24];
        at(u32::from_le_bytes(pointer) as u64, &mut pe)?;
        let flags = u16::from_le_bytes([pe[22], pe[23]]);
        let program = pe.starts_with(b"PE\0\0") && flags & 0x0002 != 0 && flags & 0x2000 == 0;
        return program.then_some(Kind::Pe);
    }
    // Check macOS Mach-O executables, including universal binaries
    let thin = |h: &[u8]| {
        let filetype: [u8; 4] = h[12..16].try_into().ok()?;
        match h[..4] {
            [0xcf | 0xce, 0xfa, 0xed, 0xfe] => Some(u32::from_le_bytes(filetype) == 2),
            [0xfe, 0xed, 0xfa, 0xcf | 0xce] => Some(u32::from_be_bytes(filetype) == 2),
            _ => None,
        }
    };
    if let Some(program) = thin(&head) {
        return program.then_some(Kind::MachO);
    }
    if head.starts_with(&[0xca, 0xfe, 0xba, 0xbe]) {
        let count = u32::from_be_bytes(head[4..8].try_into().ok()?);
        if (1..20).contains(&count) {
            let offset = u32::from_be_bytes(head[16..20].try_into().ok()?);
            let mut first = [0; 16];
            at(offset as u64, &mut first)?;
            return thin(&first)?.then_some(Kind::MachO);
        }
        return None;
    }
    let script = head.starts_with(b"#!") && (name.ends_with(".sh") || !name.contains('.'));
    script.then_some(Kind::Script)
}

/// An executable candidate found in an installed mod
#[derive(Clone, Debug)]
pub struct Program {
    pub path: PathBuf,
    pub kind: Kind,
}

/// Finds executable files in a directory
pub fn find_programs(dir: &Path) -> Vec<Program> {
    let mut found = Vec::new();
    let mut folders = vec![(dir.to_path_buf(), 0_i64)];

    while let Some((folder, depth)) = folders.pop() {
        let Ok(entries) = fs::read_dir(folder) else {
            continue;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                if depth < 8 {
                    folders.push((path, depth + 1));
                }
                continue;
            }

            let Some(kind) = kind_of(&path).filter(|kind| kind.runs_here()) else {
                continue;
            };
            found.push(Program {
                path: path.strip_prefix(dir).unwrap_or(&path).to_owned(),
                kind,
            });
        }
    }

    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}
