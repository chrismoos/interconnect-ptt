use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::MAX_MEDIA_PAYLOAD_BYTES;
use crate::proto::AudioCodec;

const RTP_VERSION_EXTENSION: u8 = 0x90;
const RTP_HEADER_BYTES: usize = 12;
const EXTENSION_HEADER_BYTES: usize = 4;
const EXTENSION_PROFILE: u16 = 0x1B75;
const ID_BYTES: usize = 16;
const TAG_BYTES: usize = 32;
const EXTENSION_BYTES: usize = ID_BYTES * 2 + TAG_BYTES;
const EXTENSION_WORDS: u16 = (EXTENSION_BYTES / 4) as u16;
const CONNECTION_OFFSET: usize = RTP_HEADER_BYTES + EXTENSION_HEADER_BYTES;
const GRANT_OFFSET: usize = CONNECTION_OFFSET + ID_BYTES;
const TAG_OFFSET: usize = GRANT_OFFSET + ID_BYTES;
pub const HEADER_BYTES: usize = TAG_OFFSET + TAG_BYTES;
pub const MAX_PACKET_BYTES: usize = HEADER_BYTES + MAX_MEDIA_PAYLOAD_BYTES;
const PAYLOAD_VSELP_8000: u8 = 96;
const PAYLOAD_VSELP_4200: u8 = 97;
const PAYLOAD_PCM: u8 = 98;
const PAYLOAD_MASK: u8 = 0x7F;
const HALF_SEQUENCE_SPACE: u16 = 1 << (u16::BITS - 1);

#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    #[error("unsupported PTT media format")]
    Format,
    #[error("PTT media authentication failed")]
    Authentication,
}

pub struct Packet<'a> {
    pub connection: [u8; ID_BYTES],
    pub grant: [u8; ID_BYTES],
    pub sequence: u16,
    pub timestamp: u32,
    pub codec: AudioCodec,
    pub payload: &'a [u8],
}

fn payload_type(codec: AudioCodec) -> Result<u8, MediaError> {
    match codec {
        AudioCodec::Vselp8000 => Ok(PAYLOAD_VSELP_8000),
        AudioCodec::Vselp4200 => Ok(PAYLOAD_VSELP_4200),
        AudioCodec::PcmS16le => Ok(PAYLOAD_PCM),
        AudioCodec::Unspecified => Err(MediaError::Format),
    }
}

fn codec(payload_type: u8) -> Result<AudioCodec, MediaError> {
    match payload_type {
        PAYLOAD_VSELP_8000 => Ok(AudioCodec::Vselp8000),
        PAYLOAD_VSELP_4200 => Ok(AudioCodec::Vselp4200),
        PAYLOAD_PCM => Ok(AudioCodec::PcmS16le),
        _ => Err(MediaError::Format),
    }
}

pub fn connection_id(bytes: &[u8]) -> Result<[u8; ID_BYTES], MediaError> {
    if bytes.len() < HEADER_BYTES || bytes[0] != RTP_VERSION_EXTENSION {
        return Err(MediaError::Format);
    }
    bytes[CONNECTION_OFFSET..GRANT_OFFSET]
        .try_into()
        .map_err(|_| MediaError::Format)
}

impl Packet<'_> {
    pub fn encode(&self, key: &[u8]) -> Result<Vec<u8>, MediaError> {
        validate_payload(self.codec, self.payload)?;
        let mut bytes = vec![0; HEADER_BYTES];
        bytes[0] = RTP_VERSION_EXTENSION;
        bytes[1] = payload_type(self.codec)?;
        bytes[2..4].copy_from_slice(&self.sequence.to_be_bytes());
        bytes[4..8].copy_from_slice(&self.timestamp.to_be_bytes());
        bytes[8..RTP_HEADER_BYTES].copy_from_slice(&self.grant[..4]);
        bytes[RTP_HEADER_BYTES..RTP_HEADER_BYTES + 2]
            .copy_from_slice(&EXTENSION_PROFILE.to_be_bytes());
        bytes[RTP_HEADER_BYTES + 2..CONNECTION_OFFSET]
            .copy_from_slice(&EXTENSION_WORDS.to_be_bytes());
        bytes[CONNECTION_OFFSET..GRANT_OFFSET].copy_from_slice(&self.connection);
        bytes[GRANT_OFFSET..TAG_OFFSET].copy_from_slice(&self.grant);
        bytes.extend_from_slice(self.payload);
        let mut mac =
            Hmac::<Sha256>::new_from_slice(key).map_err(|_| MediaError::Authentication)?;
        mac.update(&bytes[..TAG_OFFSET]);
        mac.update(&bytes[HEADER_BYTES..]);
        bytes[TAG_OFFSET..HEADER_BYTES].copy_from_slice(&mac.finalize().into_bytes());
        Ok(bytes)
    }

    pub fn decode<'a>(bytes: &'a [u8], key: &[u8]) -> Result<Packet<'a>, MediaError> {
        let connection = connection_id(bytes)?;
        if bytes.len() > MAX_PACKET_BYTES
            || bytes[1] & !PAYLOAD_MASK != 0
            || bytes[RTP_HEADER_BYTES..RTP_HEADER_BYTES + 2] != EXTENSION_PROFILE.to_be_bytes()
            || bytes[RTP_HEADER_BYTES + 2..CONNECTION_OFFSET] != EXTENSION_WORDS.to_be_bytes()
        {
            return Err(MediaError::Format);
        }
        let mut mac =
            Hmac::<Sha256>::new_from_slice(key).map_err(|_| MediaError::Authentication)?;
        mac.update(&bytes[..TAG_OFFSET]);
        mac.update(&bytes[HEADER_BYTES..]);
        mac.verify_slice(&bytes[TAG_OFFSET..HEADER_BYTES])
            .map_err(|_| MediaError::Authentication)?;
        let codec = codec(bytes[1])?;
        validate_payload(codec, &bytes[HEADER_BYTES..])?;
        Ok(Packet {
            connection,
            grant: bytes[GRANT_OFFSET..TAG_OFFSET]
                .try_into()
                .map_err(|_| MediaError::Format)?,
            sequence: u16::from_be_bytes(bytes[2..4].try_into().map_err(|_| MediaError::Format)?),
            timestamp: u32::from_be_bytes(bytes[4..8].try_into().map_err(|_| MediaError::Format)?),
            codec,
            payload: &bytes[HEADER_BYTES..],
        })
    }
}

fn validate_payload(codec: AudioCodec, payload: &[u8]) -> Result<(), MediaError> {
    if payload.is_empty()
        || payload.len() > MAX_MEDIA_PAYLOAD_BYTES
        || codec == AudioCodec::Unspecified
        || (codec == AudioCodec::PcmS16le && !payload.len().is_multiple_of(size_of::<i16>()))
    {
        return Err(MediaError::Format);
    }
    Ok(())
}

pub fn sequence_is_newer(sequence: u16, previous: u16) -> bool {
    let distance = sequence.wrapping_sub(previous);
    distance != 0 && distance < HALF_SEQUENCE_SPACE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_authenticate_headers_and_payload_and_reject_truncation() {
        let packet = Packet {
            connection: [1; ID_BYTES],
            grant: [2; ID_BYTES],
            sequence: 3,
            timestamp: 4,
            codec: AudioCodec::PcmS16le,
            payload: &[0, 1, 2, 3],
        };
        let encoded = packet.encode(b"test connection key").unwrap();
        let decoded = Packet::decode(&encoded, b"test connection key").unwrap();
        assert_eq!(
            (
                decoded.connection,
                decoded.grant,
                decoded.sequence,
                decoded.timestamp,
                decoded.payload
            ),
            (
                packet.connection,
                packet.grant,
                packet.sequence,
                packet.timestamp,
                packet.payload
            )
        );
        for at in 0..encoded.len() {
            let mut corrupt = encoded.clone();
            corrupt[at] ^= 1;
            assert!(
                Packet::decode(&corrupt, b"test connection key").is_err(),
                "byte {at}"
            );
        }
        for length in 0..HEADER_BYTES {
            assert!(Packet::decode(&encoded[..length], b"test connection key").is_err());
        }
        assert!(Packet::decode(&encoded, b"wrong key").is_err());
    }

    #[test]
    fn sequence_numbers_reject_replay_and_accept_wraparound() {
        assert!(sequence_is_newer(0, u16::MAX));
        assert!(!sequence_is_newer(1, 1));
        assert!(!sequence_is_newer(u16::MAX, 0));
    }

    #[test]
    fn maximum_authenticated_media_packet_fits_a_minimum_tunnel_mtu() {
        const TUNNEL_MTU_BYTES: usize = 1280;
        const IPV6_UDP_HEADER_BYTES: usize = 48;
        let payload = vec![0; crate::MAX_MEDIA_PAYLOAD_BYTES];
        let packet = Packet {
            connection: [0; ID_BYTES],
            grant: [0; ID_BYTES],
            sequence: 0,
            timestamp: 0,
            codec: AudioCodec::PcmS16le,
            payload: &payload,
        }
        .encode(b"test-key")
        .unwrap();
        assert!(packet.len() + IPV6_UDP_HEADER_BYTES <= TUNNEL_MTU_BYTES);
    }
}
