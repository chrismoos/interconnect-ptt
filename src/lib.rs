pub mod media;

pub mod proto {
    tonic::include_proto!("interconnect.ptt.v1");
}

pub const CONTROL_PORT: u16 = 7443;
pub const MEDIA_PORT: u16 = 7444;
pub const HEARTBEAT_INTERVAL_MS: u32 = 1000;
pub const FLOOR_LEASE_MS: u32 = 3500;
pub const CONNECTION_TIMEOUT_MS: u64 = 5000;
pub const RECEIVER_PREPARATION_MS: u64 = 2000;
pub const CONTROL_QUEUE_CAPACITY: usize = 128;
pub const MAX_SUBSCRIPTIONS: usize = 64;
pub const PCM_SAMPLE_RATE_HZ: u32 = 8000;
pub const PCM_BYTES_PER_SAMPLE: usize = size_of::<i16>();
pub const PCM_CHUNK_SAMPLES: usize = 480;
pub const MAX_MEDIA_PAYLOAD_BYTES: usize = PCM_CHUNK_SAMPLES * PCM_BYTES_PER_SAMPLE;
