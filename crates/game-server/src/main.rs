use std::collections::{HashMap, VecDeque};
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};
use std::thread;
use std::time::{Duration, Instant};

use larp_proto::{
    apply_input, decode, encode, ClientPacket, InputCmd, PlayerId, PlayerState, ServerPacket,
    Vec2, MAX_INPUTS_PER_PACKET, MAX_PACKET, PROTOCOL_VERSION, SNAPSHOT_RATE, TICK_RATE,
};

const MAX_PLAYERS: usize = 10;
const MAX_QUEUED_INPUTS: usize = 8;
const MAX_NAME_LEN: usize = 24;
const CLIENT_TIMEOUT: Duration = Duration::from_secs(5);

struct Client {
    id: PlayerId,
    name: String,
    pos: Vec2,
    yaw: f32,
    pending: VecDeque<InputCmd>,
    last_seq: u32,
    last_seen: Instant,
}

struct Server {
    socket: UdpSocket,
    clients: HashMap<SocketAddr, Client>,
    next_id: PlayerId,
    tick: u64,
}

impl Server {
    fn bind(addr: &str) -> std::io::Result<Self> {
        let socket = UdpSocket::bind(addr)?;
        socket.set_nonblocking(true)?;
        Ok(Self { socket, clients: HashMap::new(), next_id: 1, tick: 0 })
    }

    fn send(&self, addr: SocketAddr, packet: &ServerPacket) {
        let _ = self.socket.send_to(&encode(packet), addr);
    }

    fn receive(&mut self) {
        let mut buf = [0u8; MAX_PACKET + 1];
        loop {
            match self.socket.recv_from(&mut buf) {
                Ok((len, addr)) => {
                    if let Some(packet) = decode::<ClientPacket>(&buf[..len]) {
                        self.handle(addr, packet);
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                // Windows reports ICMP port-unreachable from earlier sends as a recv error.
                Err(e) if e.kind() == ErrorKind::ConnectionReset => continue,
                Err(e) => {
                    eprintln!("recv error: {e}");
                    break;
                }
            }
        }
    }

    fn handle(&mut self, addr: SocketAddr, packet: ClientPacket) {
        match packet {
            ClientPacket::Connect { version, name } => self.connect(addr, version, name),
            ClientPacket::Input(inputs) => {
                let Some(client) = self.clients.get_mut(&addr) else { return };
                client.last_seen = Instant::now();
                for input in inputs.into_iter().take(MAX_INPUTS_PER_PACKET) {
                    // Redundant resends and replays arrive with an old seq; drop them.
                    if input.seq <= client.last_seq {
                        continue;
                    }
                    if client.pending.len() >= MAX_QUEUED_INPUTS {
                        break;
                    }
                    client.last_seq = input.seq;
                    client.pending.push_back(input);
                }
            }
            ClientPacket::Disconnect => {
                if let Some(c) = self.clients.remove(&addr) {
                    println!("{} ({}) disconnected", c.name, c.id);
                }
            }
        }
    }

    fn connect(&mut self, addr: SocketAddr, version: u16, name: String) {
        if let Some(existing) = self.clients.get_mut(&addr) {
            existing.last_seen = Instant::now();
            let id = existing.id;
            self.send(addr, &ServerPacket::Welcome { id, tick_rate: TICK_RATE });
            return;
        }
        if version != PROTOCOL_VERSION {
            self.send(addr, &ServerPacket::Rejected { reason: "protocol version mismatch".into() });
            return;
        }
        if self.clients.len() >= MAX_PLAYERS {
            self.send(addr, &ServerPacket::Rejected { reason: "server full".into() });
            return;
        }
        let name: String = name.chars().filter(|c| !c.is_control()).take(MAX_NAME_LEN).collect();
        let id = self.next_id;
        self.next_id += 1;
        println!("{name} ({id}) connected from {addr}");
        self.clients.insert(
            addr,
            Client {
                id,
                name,
                pos: Vec2::default(),
                yaw: 0.0,
                pending: VecDeque::new(),
                last_seq: 0,
                last_seen: Instant::now(),
            },
        );
        self.send(addr, &ServerPacket::Welcome { id, tick_rate: TICK_RATE });
    }

    /// One input per client per tick, so spamming packets cannot speed a player up.
    fn simulate(&mut self) {
        for client in self.clients.values_mut() {
            if let Some(input) = client.pending.pop_front() {
                client.pos = apply_input(client.pos, &input);
                if input.yaw.is_finite() {
                    client.yaw = input.yaw;
                }
            }
        }
    }

    fn broadcast_snapshot(&self) {
        let players: Vec<PlayerState> = self
            .clients
            .values()
            .map(|c| PlayerState { id: c.id, pos: c.pos, yaw: c.yaw })
            .collect();
        for (&addr, client) in &self.clients {
            self.send(
                addr,
                &ServerPacket::Snapshot {
                    tick: self.tick,
                    ack_seq: client.last_seq,
                    players: players.clone(),
                },
            );
        }
    }

    fn drop_timed_out(&mut self) {
        self.clients.retain(|_, c| {
            let alive = c.last_seen.elapsed() < CLIENT_TIMEOUT;
            if !alive {
                println!("{} ({}) timed out", c.name, c.id);
            }
            alive
        });
    }

    fn run(&mut self) {
        let tick_dt = Duration::from_secs_f64(1.0 / TICK_RATE as f64);
        let snapshot_every = (TICK_RATE / SNAPSHOT_RATE) as u64;
        let mut next_tick = Instant::now();
        loop {
            self.receive();
            self.simulate();
            if self.tick % snapshot_every == 0 {
                self.broadcast_snapshot();
            }
            if self.tick % TICK_RATE as u64 == 0 {
                self.drop_timed_out();
            }
            self.tick += 1;

            next_tick += tick_dt;
            let now = Instant::now();
            if next_tick > now {
                thread::sleep(next_tick - now);
            } else {
                next_tick = now;
            }
        }
    }
}

fn main() -> std::io::Result<()> {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "0.0.0.0:7777".to_string());
    let mut server = Server::bind(&addr)?;
    println!("game-server listening on {addr} at {TICK_RATE} Hz");
    server.run();
    Ok(())
}
