use aes::Aes128;
use base64::Engine;
use ctr::cipher::{KeyIvInit, StreamCipher};
use serde::{Deserialize, Serialize};
use thiserror::Error;

type Aes128Ctr = ctr::Ctr128BE<Aes128>;

#[derive(Debug, Error)]
pub enum DecryptError {
    #[error("spade_a is required for decryption.")]
    MissingSpadeA,
    #[error("Failed to resolve decryption key from spade_a.")]
    InvalidSpadeA,
    #[error("encryptedBuffer must be non-empty.")]
    EmptyInput,
    #[error("Decrypt failed: '{0}' atom not found.")]
    MissingAtom(&'static str),
    #[error("Decrypt failed: sample count {0} does not match iv count {1}.")]
    SampleIvMismatch(usize, usize),
    #[error("Decrypt failed: invalid MP4 structure ({0})")]
    InvalidStructure(&'static str),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecryptedTrackMeta {
    pub is_flac: bool,
    pub sample_count: usize,
    pub chunk_count: u32,
}

#[derive(Debug, Clone)]
pub struct DecryptedTrack {
    pub buffer: Vec<u8>,
    pub extension: &'static str,
    pub file_name: String,
    pub meta: DecryptedTrackMeta,
}

#[derive(Debug, Clone, Copy)]
struct Mp4Box<'a> {
    offset: usize,
    size: usize,
    data: &'a [u8],
}

impl<'a> Mp4Box<'a> {
    fn find(buf: &'a [u8], box_type: &[u8; 4], start: usize, end: usize) -> Option<Self> {
        let limit = end.min(buf.len());
        let mut pos = start;
        while pos + 8 <= limit {
            let size = u32::from_be_bytes(buf[pos..pos + 4].try_into().ok()?) as usize;
            if size < 8 || pos + size > limit {
                break;
            }
            if &buf[pos + 4..pos + 8] == box_type {
                return Some(Self {
                    offset: pos,
                    size,
                    data: &buf[pos + 8..pos + size],
                });
            }
            pos += size;
        }
        None
    }
}

fn decode_base36(ch: u8) -> usize {
    match ch {
        b'0'..=b'9' => (ch - b'0') as usize,
        b'a'..=b'z' => (ch - b'a' + 10) as usize,
        _ => 0xff,
    }
}

fn decrypt_spade_inner(spade_key: &[u8]) -> Vec<u8> {
    let mut working = Vec::with_capacity(spade_key.len() + 2);
    working.push(0xfa);
    working.push(0x55);
    working.extend_from_slice(spade_key);

    let mut result = vec![0u8; spade_key.len()];
    for (idx, &byte) in spade_key.iter().enumerate() {
        let mut value = (byte ^ working[idx]) as i32 - (idx as u32).count_ones() as i32 - 21;
        while value < 0 {
            value += 0xff;
        }
        result[idx] = (value & 0xff) as u8;
    }
    result
}

pub fn decrypt_spade_a(spade_a: &str) -> String {
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(spade_a.trim()) else {
        return String::new();
    };
    if bytes.len() < 3 {
        return String::new();
    }
    let padding_len = ((bytes[0] ^ bytes[1] ^ bytes[2]) as i32) - 48;
    if padding_len < 0 || bytes.len() < (padding_len as usize) + 2 {
        return String::new();
    }
    let inner_end = bytes.len() - padding_len as usize;
    if inner_end <= 1 {
        return String::new();
    }
    let temp = decrypt_spade_inner(&bytes[1..inner_end]);
    if temp.is_empty() {
        return String::new();
    }
    let skip_bytes = decode_base36(temp[0]);
    let decoded_len = bytes.len() - padding_len as usize - 2;
    let end_index = 1 + decoded_len.saturating_sub(skip_bytes);
    if end_index > temp.len() || end_index < 1 || skip_bytes > decoded_len {
        return String::new();
    }
    String::from_utf8_lossy(&temp[1..end_index]).into_owned()
}

fn parse_stsz(data: &[u8]) -> Result<Vec<usize>, DecryptError> {
    if data.len() < 12 {
        return Err(DecryptError::InvalidStructure("stsz too short"));
    }
    let sample_size = u32::from_be_bytes(data[4..8].try_into().unwrap()) as usize;
    let count = u32::from_be_bytes(data[8..12].try_into().unwrap()) as usize;
    if sample_size != 0 {
        return Ok(vec![sample_size; count]);
    }
    if data.len() < 12 + count * 4 {
        return Err(DecryptError::InvalidStructure("stsz truncated"));
    }
    let mut sizes = Vec::with_capacity(count);
    for i in 0..count {
        let base = 12 + i * 4;
        sizes.push(u32::from_be_bytes(data[base..base + 4].try_into().unwrap()) as usize);
    }
    Ok(sizes)
}

fn parse_senc(data: &[u8]) -> Result<Vec<[u8; 16]>, DecryptError> {
    if data.len() < 8 {
        return Err(DecryptError::InvalidStructure("senc too short"));
    }
    let count = u32::from_be_bytes(data[4..8].try_into().unwrap()) as usize;
    if data.len() < 8 + count * 8 {
        return Err(DecryptError::InvalidStructure("senc truncated"));
    }
    let mut ivs = Vec::with_capacity(count);
    for i in 0..count {
        let mut iv = [0u8; 16];
        let base = 8 + i * 8;
        iv[..8].copy_from_slice(&data[base..base + 8]);
        ivs.push(iv);
    }
    Ok(ivs)
}

fn scan_for_flac_metadata(stsd_data: &[u8]) -> &[u8] {
    const MARKER: &[u8; 4] = b"dfLa";
    let Some(idx) = stsd_data.windows(4).position(|w| w == MARKER) else {
        return &[];
    };
    if idx < 4 {
        return &[];
    }
    let box_size = u32::from_be_bytes(stsd_data[idx - 4..idx].try_into().unwrap()) as usize;
    let content_start = idx + 4;
    let content_end = (idx - 4 + box_size).min(stsd_data.len());
    if content_end <= content_start {
        return &[];
    }
    &stsd_data[content_start..content_end]
}

fn replace_enca_with_mp4a(buf: &mut [u8], start: usize, end: usize) {
    let limit = end.min(buf.len());
    if let Some(rel) = buf[start..limit].windows(4).position(|w| w == b"enca") {
        buf[start + rel..start + rel + 4].copy_from_slice(b"mp4a");
    }
}

fn sanitize_filename_part(raw: Option<&str>, fallback: &str) -> String {
    let cleaned: String = raw
        .unwrap_or(fallback)
        .chars()
        .map(|c| {
            if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

#[derive(Debug, Default, Clone)]
pub struct TrackDecryptor;

impl TrackDecryptor {
    pub fn resolve_key(&self, spade_a: &str) -> Result<[u8; 16], DecryptError> {
        let trimmed = spade_a.trim();
        if trimmed.is_empty() {
            return Err(DecryptError::MissingSpadeA);
        }
        let key_hex = if trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
            trimmed.to_string()
        } else {
            decrypt_spade_a(trimmed)
        };
        if key_hex.is_empty() {
            return Err(DecryptError::InvalidSpadeA);
        }
        let raw = hex::decode(key_hex).map_err(|_| DecryptError::InvalidSpadeA)?;
        raw.try_into().map_err(|_| DecryptError::InvalidSpadeA)
    }

    pub fn decrypt(
        &self,
        encrypted: &[u8],
        spade_a: &str,
        title: Option<&str>,
        artist: Option<&str>,
    ) -> Result<DecryptedTrack, DecryptError> {
        if encrypted.is_empty() {
            return Err(DecryptError::EmptyInput);
        }
        let key = self.resolve_key(spade_a)?;
        let moov = Mp4Box::find(encrypted, b"moov", 0, encrypted.len())
            .ok_or(DecryptError::MissingAtom("moov"))?;
        let trak = Mp4Box::find(encrypted, b"trak", moov.offset + 8, moov.offset + moov.size)
            .ok_or(DecryptError::MissingAtom("trak"))?;
        let mdia = Mp4Box::find(encrypted, b"mdia", trak.offset + 8, trak.offset + trak.size)
            .ok_or(DecryptError::MissingAtom("mdia"))?;
        let minf = Mp4Box::find(encrypted, b"minf", mdia.offset + 8, mdia.offset + mdia.size)
            .ok_or(DecryptError::MissingAtom("minf"))?;
        let stbl = Mp4Box::find(encrypted, b"stbl", minf.offset + 8, minf.offset + minf.size)
            .ok_or(DecryptError::MissingAtom("stbl"))?;
        let stsd = Mp4Box::find(encrypted, b"stsd", stbl.offset + 8, stbl.offset + stbl.size)
            .ok_or(DecryptError::MissingAtom("stsd"))?;
        let stsz = Mp4Box::find(encrypted, b"stsz", stbl.offset + 8, stbl.offset + stbl.size)
            .ok_or(DecryptError::MissingAtom("stsz"))?;
        let stco = Mp4Box::find(encrypted, b"stco", stbl.offset + 8, stbl.offset + stbl.size)
            .ok_or(DecryptError::MissingAtom("stco"))?;
        let senc = Mp4Box::find(encrypted, b"senc", moov.offset + 8, moov.offset + moov.size)
            .or_else(|| Mp4Box::find(encrypted, b"senc", stbl.offset + 8, stbl.offset + stbl.size))
            .ok_or(DecryptError::MissingAtom("senc"))?;
        let mdat = Mp4Box::find(encrypted, b"mdat", 0, encrypted.len())
            .ok_or(DecryptError::MissingAtom("mdat"))?;

        let sample_sizes = parse_stsz(stsz.data)?;
        let ivs = parse_senc(senc.data)?;
        if sample_sizes.len() != ivs.len() {
            return Err(DecryptError::SampleIvMismatch(
                sample_sizes.len(),
                ivs.len(),
            ));
        }
        let chunk_count = if stco.data.len() >= 8 {
            u32::from_be_bytes(stco.data[4..8].try_into().unwrap())
        } else {
            0
        };

        let flac_meta = scan_for_flac_metadata(stsd.data);
        let is_flac = !flac_meta.is_empty();
        let mut decrypted_samples = Vec::with_capacity(sample_sizes.len());
        let mut sample_offset = mdat.offset + 8;
        for (size, iv) in sample_sizes.iter().copied().zip(ivs.iter()) {
            if sample_offset + size > encrypted.len() {
                return Err(DecryptError::InvalidStructure("mdat sample out of bounds"));
            }
            let mut block = encrypted[sample_offset..sample_offset + size].to_vec();
            let mut cipher = Aes128Ctr::new(&key.into(), iv.into());
            cipher.apply_keystream(&mut block);
            decrypted_samples.push(block);
            sample_offset += size;
        }

        let buffer = if is_flac {
            let body = if flac_meta.len() > 4 {
                &flac_meta[4..]
            } else {
                flac_meta
            };
            let total_samples: usize = decrypted_samples.iter().map(Vec::len).sum();
            let mut out = Vec::with_capacity(4 + body.len() + total_samples);
            out.extend_from_slice(b"fLaC");
            out.extend_from_slice(body);
            for s in &decrypted_samples {
                out.extend_from_slice(s);
            }
            out
        } else {
            let mut out = encrypted.to_vec();
            let mut wp = mdat.offset + 8;
            for s in &decrypted_samples {
                out[wp..wp + s.len()].copy_from_slice(s);
                wp += s.len();
            }
            replace_enca_with_mp4a(&mut out, stsd.offset, stsd.offset + stsd.size);
            out
        };

        let extension = if is_flac { ".flac" } else { ".m4a" };
        let file_name = format!(
            "{} - {}{}",
            sanitize_filename_part(title, "track"),
            sanitize_filename_part(artist, "unknown"),
            extension
        );

        Ok(DecryptedTrack {
            buffer,
            extension,
            file_name,
            meta: DecryptedTrackMeta {
                is_flac,
                sample_count: sample_sizes.len(),
                chunk_count,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn box_bytes(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + payload.len());
        out.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn decrypts_synthetic_m4a_sample_with_hex_key() {
        let key_hex = "00112233445566778899aabbccddeeff";
        let key: [u8; 16] = hex::decode(key_hex).unwrap().try_into().unwrap();
        let plain = b"hello-mineradio-qishui-audio-frame";
        let iv8 = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let mut iv16 = [0u8; 16];
        iv16[..8].copy_from_slice(&iv8);
        let mut enc = plain.to_vec();
        Aes128Ctr::new(&key.into(), &iv16.into()).apply_keystream(&mut enc);

        let stsd = box_bytes(
            b"stsd",
            b"\x00\x00\x00\x00\x00\x00\x00\x01\x00\x00\x00\x10enca",
        );
        let mut stsz_body = vec![0u8; 12];
        stsz_body[4..8].copy_from_slice(&(enc.len() as u32).to_be_bytes());
        stsz_body[8..12].copy_from_slice(&1u32.to_be_bytes());
        let stsz = box_bytes(b"stsz", &stsz_body);
        let stco = box_bytes(b"stco", &[0, 0, 0, 0, 0, 0, 0, 1]);
        let mut senc_body = vec![0u8; 8];
        senc_body[4..8].copy_from_slice(&1u32.to_be_bytes());
        senc_body.extend_from_slice(&iv8);
        let senc = box_bytes(b"senc", &senc_body);

        let mut stbl_body = Vec::new();
        stbl_body.extend(stsd);
        stbl_body.extend(stsz);
        stbl_body.extend(stco);
        stbl_body.extend(senc);
        let moov = box_bytes(
            b"moov",
            &box_bytes(
                b"trak",
                &box_bytes(
                    b"mdia",
                    &box_bytes(b"minf", &box_bytes(b"stbl", &stbl_body)),
                ),
            ),
        );
        let mdat = box_bytes(b"mdat", &enc);
        let mut file = Vec::new();
        file.extend(moov);
        file.extend(mdat);

        let result = TrackDecryptor
            .decrypt(&file, key_hex, Some("Song"), Some("Artist"))
            .unwrap();
        assert_eq!(result.extension, ".m4a");
        assert!(!result.meta.is_flac);
        assert!(result.buffer.windows(plain.len()).any(|w| w == plain));
        assert!(result.buffer.windows(4).any(|w| w == b"mp4a"));
        assert!(!result.buffer.windows(4).any(|w| w == b"enca"));
    }
}
