# interconnect-ptt

[![CI](https://github.com/chrismoos/interconnect-ptt/actions/workflows/ci.yml/badge.svg)](https://github.com/chrismoos/interconnect-ptt/actions/workflows/ci.yml)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange.svg)](Cargo.toml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

`interconnect-ptt` is a Rust library that defines the protocol for linking push-to-talk talkgroups between sites through a hub. The hub and the sites both use it. The library does not include a hub or a radio.

One speaker at a time can talk in a group. The permission to talk is called the floor. A site requests the floor over gRPC, and it sends speech over UDP after the hub grants the request.

## Installation

Add the library as a Git dependency, and replace `<commit>` with the revision to use:

```toml
[dependencies]
interconnect-ptt = { git = "https://github.com/chrismoos/interconnect-ptt.git", rev = "<commit>" }
```

The build requires Rust 1.88 or later and `protoc`.

## Control

`proto/ptt.proto` defines the `interconnect.ptt.v1.Ptt` gRPC service. The generated client and server are in the `proto` module.

`ListGroups` returns the groups that are available to the caller. `Session` is a stream in both directions. The caller uses it to join and leave groups, to request and release the floor, and to send keepalives.

The first event in a session is `EVENT_KIND_WELCOME`. It contains the connection ID, the media key and the media address, which are needed to send speech. When the hub grants the floor, the `EVENT_KIND_FLOOR_GRANTED` event contains the grant ID.

## Media

Speech is sent in UDP packets. `media::Packet` encodes and decodes them with the media key.

The connection ID and the grant ID are UUIDs. Events contain them as text, and packets contain them as 16 bytes.

`Packet::decode` returns an error when the format or the authentication tag is invalid. It does not detect repeated packets. The receiver must use `media::sequence_is_newer` to compare each sequence number with the previous one for the same grant and codec, and drop the packet when the result is `false`.

Packets are authenticated but not encrypted. When the network between a site and the hub is not trusted, the application must send them through an encrypted tunnel.

## Packet format

Each packet is an RTP packet with a header extension. The table lists its fields in order:

| Bytes | Field |
|---|---|
| 0 to 11 | RTP header, with the first four bytes of the grant ID as the SSRC |
| 12 to 15 | Extension header, with the profile `0x1B75` |
| 16 to 31 | Connection ID |
| 32 to 47 | Grant ID |
| 48 to 79 | HMAC-SHA256 tag |
| 80 and later | Payload, at most 960 bytes |

The tag is calculated over bytes 0 to 47 and the payload.

The RTP payload type identifies the codec:

| Payload type | Codec |
|---|---|
| 96 | VSELP at 8 kb/s |
| 97 | VSELP at 4.2 kb/s |
| 98 | PCM at 8 kHz, as signed 16-bit little-endian samples |

## License

The library is licensed under the Apache License 2.0. See [LICENSE](LICENSE).
