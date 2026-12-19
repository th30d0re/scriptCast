//! Joins the rendered chunks of one turn into a single PCM WAV.
//!
//! The desktop player queues a turn's chunks back to back, so a client that
//! loads one URL per turn gets the same audio from the joined file.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

struct Wav {
    fmt: Vec<u8>,
    data: Vec<u8>,
}

fn parse(bytes: &[u8], path: &Path) -> Result<Wav, String> {
    let bad = |why: &str| format!("{}: {why}", path.display());
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad("not a RIFF/WAVE file"));
    }
    let (mut fmt, mut data) = (None, None);
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let body_start = at + 8;
        // A streamed WAV can declare a data size larger than the file.
        let body_end = body_start.saturating_add(size).min(bytes.len());
        match id {
            b"fmt " => fmt = Some(bytes[body_start..body_end].to_vec()),
            b"data" => data = Some(bytes[body_start..body_end].to_vec()),
            _ => {}
        }
        at = body_start.saturating_add(size);
        if size % 2 == 1 {
            at = at.saturating_add(1);
        }
    }
    match (fmt, data) {
        (Some(fmt), Some(data)) => Ok(Wav { fmt, data }),
        _ => Err(bad("missing fmt or data chunk")),
    }
}

/// One WAV holding every file's samples in order. All files must share a format.
pub fn concat(paths: &[PathBuf]) -> Result<Vec<u8>, String> {
    let mut fmt: Option<Vec<u8>> = None;
    let mut data = Vec::new();
    for path in paths {
        let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let wav = parse(&bytes, path)?;
        match &fmt {
            None => fmt = Some(wav.fmt),
            Some(first) if *first != wav.fmt => {
                return Err(format!("{}: format differs from the first chunk", path.display()));
            }
            Some(_) => {}
        }
        data.extend_from_slice(&wav.data);
    }
    let fmt = fmt.ok_or("no chunks to join")?;
    let data_len = u32::try_from(data.len()).map_err(|_| "joined audio exceeds 4 GiB".to_owned())?;
    let pad = data.len() % 2;
    let riff_len = 4 + 8 + fmt.len() + 8 + data.len() + pad;
    let mut out = Vec::with_capacity(riff_len + 8);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_len as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&(fmt.len() as u32).to_le_bytes());
    out.extend_from_slice(&fmt);
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&data);
    if pad == 1 {
        out.push(0);
    }
    Ok(out)
}

/// A cache file for these chunks that changes whenever any chunk does.
pub fn cache_path(paths: &[PathBuf]) -> PathBuf {
    let mut digest = Sha256::new();
    for path in paths {
        digest.update(path.as_os_str().as_encoded_bytes());
        if let Ok(meta) = std::fs::metadata(path) {
            digest.update(meta.len().to_le_bytes());
            if let Ok(modified) = meta.modified()
                && let Ok(since) = modified.duration_since(std::time::UNIX_EPOCH)
            {
                digest.update(since.as_nanos().to_le_bytes());
            }
        }
    }
    let hex: String = digest.finalize().iter().map(|b| format!("{b:02x}")).collect();
    std::env::temp_dir()
        .join("scriptcast-remote-audio")
        .join(format!("{hex}.wav"))
}

/// Write the joined WAV once and return its path.
pub fn joined_file(paths: &[PathBuf]) -> Result<PathBuf, String> {
    let target = cache_path(paths);
    if target.is_file() {
        return Ok(target);
    }
    let bytes = concat(paths)?;
    let dir = target.parent().ok_or("no cache directory")?;
    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let partial = target.with_extension("part");
    std::fs::write(&partial, bytes).map_err(|error| error.to_string())?;
    std::fs::rename(&partial, &target).map_err(|error| error.to_string())?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, samples: &[i16]) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 2).to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&data);
        out
    }

    fn files(name: &str, takes: &[Vec<u8>]) -> Vec<PathBuf> {
        let dir = std::env::temp_dir().join(format!("scriptcast-wav-test-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        takes
            .iter()
            .enumerate()
            .map(|(i, bytes)| {
                let path = dir.join(format!("{i}.wav"));
                std::fs::write(&path, bytes).unwrap();
                path
            })
            .collect()
    }

    #[test]
    fn joins_chunks_in_order_with_one_header() {
        let paths = files("order", &[wav(24000, &[1, 2, 3]), wav(24000, &[4, 5])]);
        let joined = concat(&paths).unwrap();
        let parsed = parse(&joined, Path::new("joined")).unwrap();
        let samples: Vec<i16> = parsed
            .data
            .chunks(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(samples, [1, 2, 3, 4, 5]);
        assert_eq!(
            u32::from_le_bytes(joined[4..8].try_into().unwrap()) as usize,
            joined.len() - 8
        );
    }

    #[test]
    fn refuses_chunks_with_different_formats() {
        let paths = files("format", &[wav(24000, &[1]), wav(48000, &[2])]);
        assert!(concat(&paths).unwrap_err().contains("format differs"));
    }

    #[test]
    fn joined_file_is_cached_and_changes_with_its_inputs() {
        let paths = files("cache", &[wav(24000, &[1]), wav(24000, &[2])]);
        let first = joined_file(&paths).unwrap();
        assert_eq!(first, joined_file(&paths).unwrap());
        std::fs::write(&paths[1], wav(24000, &[9, 9])).unwrap();
        assert_ne!(first, joined_file(&paths).unwrap());
    }
}
