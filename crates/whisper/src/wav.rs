//! The WAV files the measurements speak into (`sinephile_voice::sapi::speak_to_file`): 16 kHz, 16-bit, mono PCM, read
//! as samples in -1..1. Anything else is refused rather than misheard.

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum WavError {
    #[error("not a WAV file")]
    NotWav,
    #[error("a WAV of {0}: only 16 kHz, 16-bit mono PCM is read")]
    Format(String),
}

pub fn samples(bytes: &[u8]) -> Result<Vec<f32>, WavError> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(WavError::NotWav);
    }
    let u16_at = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
    let u32_at =
        |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let mut at = 12;
    let mut format = None;
    while at + 8 <= bytes.len() {
        let (id, len) = (&bytes[at..at + 4], u32_at(at + 4) as usize);
        let body = at + 8;
        let end = (body + len).min(bytes.len());
        if id == b"fmt " && len >= 16 {
            format = Some((
                u16_at(body),
                u16_at(body + 2),
                u32_at(body + 4),
                u16_at(body + 14),
            ));
        } else if id == b"data" {
            match format {
                Some((1, 1, 16_000, 16)) => {}
                Some((tag, channels, rate, bits)) => {
                    return Err(WavError::Format(format!(
                        "format {tag}, {channels} channels, {rate} Hz, {bits} bits"
                    )))
                }
                None => return Err(WavError::NotWav),
            }
            return Ok(bytes[body..end]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
                .collect());
        }
        at = body + len + (len & 1);
    }
    Err(WavError::NotWav)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, channels: u16, data: &[i16]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data.len() as u32 * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&channels.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2 * u32::from(channels)).to_le_bytes());
        b.extend_from_slice(&(2 * channels).to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(data.len() as u32 * 2).to_le_bytes());
        for s in data {
            b.extend_from_slice(&s.to_le_bytes());
        }
        b
    }

    #[test]
    fn sixteen_kilohertz_mono_is_read_as_samples() {
        assert_eq!(
            samples(&wav(16_000, 1, &[0, 16384, -32768])).unwrap(),
            vec![0.0, 0.5, -1.0]
        );
    }

    #[test]
    fn anything_else_is_refused() {
        assert!(matches!(
            samples(&wav(44_100, 1, &[0])),
            Err(WavError::Format(_))
        ));
        assert!(matches!(
            samples(&wav(16_000, 2, &[0, 0])),
            Err(WavError::Format(_))
        ));
        assert_eq!(samples(b"not a wav"), Err(WavError::NotWav));
    }
}
