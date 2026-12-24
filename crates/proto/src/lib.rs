use bincode::Options;
use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u16 = 1;
pub const TICK_RATE: u32 = 64;
pub const SNAPSHOT_RATE: u32 = 20;
pub const MAX_PACKET: usize = 1200;
pub const MAX_INPUTS_PER_PACKET: usize = 4;
pub const MOVE_SPEED: f32 = 5.0;
pub const MAP_HALF_EXTENT: f32 = 50.0;

pub type PlayerId = u32;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct InputCmd {
    pub seq: u32,
    pub move_x: f32,
    pub move_y: f32,
    pub yaw: f32,
    pub fire: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PlayerState {
    pub id: PlayerId,
    pub pos: Vec2,
    pub yaw: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClientPacket {
    Connect { version: u16, name: String },
    Input(Vec<InputCmd>),
    Disconnect,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ServerPacket {
    Welcome { id: PlayerId, tick_rate: u32 },
    Snapshot { tick: u64, ack_seq: u32, players: Vec<PlayerState> },
    Rejected { reason: String },
}

fn codec() -> impl Options {
    bincode::DefaultOptions::new()
        .with_limit(MAX_PACKET as u64)
        .reject_trailing_bytes()
}

pub fn encode<T: Serialize>(value: &T) -> Vec<u8> {
    codec().serialize(value).expect("packet serialization failed")
}

pub fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Option<T> {
    if bytes.len() > MAX_PACKET {
        return None;
    }
    codec().deserialize(bytes).ok()
}

fn sanitize_axis(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Shared by the server and (later) client prediction so both simulate identically.
/// Input is untrusted: axes are sanitized and diagonal movement is not faster.
pub fn apply_input(pos: Vec2, input: &InputCmd) -> Vec2 {
    let mut mx = sanitize_axis(input.move_x);
    let mut my = sanitize_axis(input.move_y);
    let len = (mx * mx + my * my).sqrt();
    if len > 1.0 {
        mx /= len;
        my /= len;
    }
    let dt = 1.0 / TICK_RATE as f32;
    Vec2 {
        x: (pos.x + mx * MOVE_SPEED * dt).clamp(-MAP_HALF_EXTENT, MAP_HALF_EXTENT),
        y: (pos.y + my * MOVE_SPEED * dt).clamp(-MAP_HALF_EXTENT, MAP_HALF_EXTENT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(x: f32, y: f32) -> InputCmd {
        InputCmd { seq: 1, move_x: x, move_y: y, yaw: 0.0, fire: false }
    }

    #[test]
    fn movement_speed_is_capped() {
        let p = apply_input(Vec2::default(), &input(1000.0, 1000.0));
        let dist = (p.x * p.x + p.y * p.y).sqrt();
        assert!(dist <= MOVE_SPEED / TICK_RATE as f32 + 1e-4);
    }

    #[test]
    fn non_finite_input_is_ignored() {
        let p = apply_input(Vec2::default(), &input(f32::NAN, f32::INFINITY));
        assert_eq!(p, Vec2::default());
    }

    #[test]
    fn roundtrip() {
        let bytes = encode(&ClientPacket::Disconnect);
        assert!(matches!(decode::<ClientPacket>(&bytes), Some(ClientPacket::Disconnect)));
    }

    #[test]
    fn garbage_is_rejected() {
        assert!(decode::<ClientPacket>(&[0xff; 64]).is_none());
        assert!(decode::<ClientPacket>(&vec![0u8; MAX_PACKET + 1]).is_none());
    }
}
