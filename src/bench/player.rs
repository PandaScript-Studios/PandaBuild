//! A stand-in player. Crops only grow and mobs only spawn around one.

use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};

const NAME: &str = "PandaBuild";

/// Disconnects when dropped.
pub struct Player(TcpStream);

impl Drop for Player {
    fn drop(&mut self) {
        // The server may have closed the connection already.
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

/// `packets` is the packet list the server's own data generator writes, so ids match its version.
///
/// Around Minecraft 26, accepting a teleport started to include the position. `echo_position` picks that form.
pub fn join(port: u16, packets: Value, echo_position: bool) -> Result<Player> {
    let stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_nodelay(true)?;
    let player = Player(stream.try_clone()?);
    let mut session = Session {
        stream,
        packets,
        phase: "handshake",
        echo_position,
    };
    let mut hello = varint(session.packets["protocol"].as_i64().context("no protocol version")? as i32);
    hello.extend(string("localhost"));
    hello.extend(port.to_be_bytes());
    hello.extend(varint(2));
    session.send("intention", &hello)?;
    session.phase = "login";
    let mut login = string(NAME);
    login.extend([7; 16]);
    session.send("hello", &login)?;
    // Ends by itself when the connection closes.
    std::thread::spawn(move || while session.step().is_ok() {});
    Ok(player)
}

struct Session {
    stream: TcpStream,
    packets: Value,
    phase: &'static str,
    echo_position: bool,
}

impl Session {
    fn send(&mut self, name: &str, body: &[u8]) -> Result<()> {
        let id = self.packets[self.phase]["serverbound"][format!("minecraft:{name}")]["protocol_id"]
            .as_i64()
            .with_context(|| format!("this server has no {name} packet"))?;
        let mut packet = varint(id as i32);
        packet.extend(body);
        let mut framed = varint(packet.len() as i32);
        framed.extend(packet);
        Ok(self.stream.write_all(&framed)?)
    }

    /// Reads one packet and gives the replies the server insists on.
    fn step(&mut self) -> Result<()> {
        let size = read_varint(&mut self.stream)? as usize;
        let mut packet = vec![0; size];
        self.stream.read_exact(&mut packet)?;
        let mut body = &packet[..];
        let id = read_varint(&mut body)?;
        let known = self.packets[self.phase]["clientbound"]
            .as_object()
            .context("no packet list")?;
        let name = known
            .iter()
            .find(|(_, v)| v["protocol_id"] == id)
            .map(|(k, _)| k.trim_start_matches("minecraft:").to_string())
            .with_context(|| format!("unknown packet {id}"))?;
        match (self.phase, name.as_str()) {
            ("login", "login_finished" | "game_profile") => {
                self.send("login_acknowledged", &[])?;
                self.phase = "configuration";
                // Locale, view distance, chat, colours, skin parts, main hand, filtering, listing, particles.
                let mut settings = string("en_us");
                settings.extend([32, 0, 1, 127, 1, 0, 1, 0]);
                self.send("client_information", &settings)?;
            }
            (_, "disconnect" | "login_disconnect") => bail!("disconnected"),
            // Claiming to know every data pack the server offers skips downloading them.
            (_, "select_known_packs") => self.send("select_known_packs", body)?,
            (_, "keep_alive") => self.send("keep_alive", body)?,
            (_, "ping") => self.send("pong", body)?,
            ("configuration", "finish_configuration") => {
                self.send("finish_configuration", &[])?;
                self.phase = "play";
            }
            ("play", "player_position") => {
                let teleport = read_varint(&mut body)?;
                let mut reply = varint(teleport);
                if self.echo_position {
                    // Position, then speed, which the reply leaves out, then rotation.
                    reply.extend(body.get(..24).context("short packet")?);
                    reply.extend(body.get(48..56).context("short packet")?);
                }
                self.send("accept_teleportation", &reply)?;
                if !self.packets["play"]["serverbound"]["minecraft:player_loaded"].is_null() {
                    self.send("player_loaded", &[])?;
                }
            }
            ("play", "chunk_batch_finished") => self.send("chunk_batch_received", &64f32.to_be_bytes())?,
            _ => {}
        }
        Ok(())
    }
}

fn varint(value: i32) -> Vec<u8> {
    let mut rest = value as u32;
    let mut out = vec![];
    while rest >= 128 {
        out.push(rest as u8 | 128);
        rest >>= 7;
    }
    out.push(rest as u8);
    out
}

fn read_varint(from: &mut impl Read) -> Result<i32> {
    let mut value = 0u32;
    for shift in (0..35).step_by(7) {
        let mut byte = [0];
        from.read_exact(&mut byte)?;
        value |= ((byte[0] & 127) as u32) << shift;
        if byte[0] < 128 {
            return Ok(value as i32);
        }
    }
    bail!("number too long")
}

fn string(s: &str) -> Vec<u8> {
    let mut out = varint(s.len() as i32);
    out.extend(s.as_bytes());
    out
}
