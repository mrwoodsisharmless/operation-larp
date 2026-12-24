use std::net::UdpSocket;
use std::thread;
use std::time::{Duration, Instant};

use larp_proto::{
    decode, encode, ClientPacket, InputCmd, ServerPacket, MAX_PACKET, PROTOCOL_VERSION, TICK_RATE,
};

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let server = args.next().unwrap_or_else(|| "127.0.0.1:7777".to_string());
    let name = args.next().unwrap_or_else(|| "bot".to_string());

    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.connect(&server)?;
    socket.set_nonblocking(true)?;
    socket.send(&encode(&ClientPacket::Connect { version: PROTOCOL_VERSION, name }))?;

    let tick_dt = Duration::from_secs_f64(1.0 / TICK_RATE as f64);
    let start = Instant::now();
    let mut next_tick = start;
    let mut seq = 0u32;
    let mut buf = [0u8; MAX_PACKET + 1];

    loop {
        while let Ok(len) = socket.recv(&mut buf) {
            match decode::<ServerPacket>(&buf[..len]) {
                Some(ServerPacket::Welcome { id, tick_rate }) => {
                    println!("joined as player {id} ({tick_rate} Hz)")
                }
                Some(ServerPacket::Rejected { reason }) => {
                    eprintln!("rejected: {reason}");
                    return Ok(());
                }
                Some(ServerPacket::Snapshot { tick, ack_seq, players }) if tick % 64 == 0 => {
                    println!("tick {tick} ack {ack_seq}: {players:?}")
                }
                _ => {}
            }
        }

        seq += 1;
        let t = start.elapsed().as_secs_f32();
        let input = InputCmd { seq, move_x: t.cos(), move_y: t.sin(), yaw: t, fire: false };
        let _ = socket.send(&encode(&ClientPacket::Input(vec![input])));

        next_tick += tick_dt;
        let now = Instant::now();
        if next_tick > now {
            thread::sleep(next_tick - now);
        }
    }
}
