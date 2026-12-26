//! The remote console protocol: sends commands and returns what they print.

use anyhow::{Result, bail};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const LOGIN: i32 = 3;
const COMMAND: i32 = 2;
/// Not a real packet type. The server answers it with an error, which marks the end of a long reply.
const MARKER: i32 = 99;
/// The server splits longer replies into packets of this many characters.
const SPLIT: usize = 4096;

pub struct Rcon(TcpStream);

impl Rcon {
    pub fn connect(port: u16, password: &str) -> Result<Self> {
        let stream = TcpStream::connect(("127.0.0.1", port))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_secs(120)))?;
        let mut rcon = Self(stream);
        rcon.send(1, LOGIN, password)?;
        if rcon.receive()?.0 != 1 {
            bail!("the test server refused the remote console login");
        }
        Ok(rcon)
    }

    fn send(&mut self, id: i32, kind: i32, body: &str) -> Result<()> {
        let mut packet = vec![];
        packet.extend((body.len() as i32 + 10).to_le_bytes());
        packet.extend(id.to_le_bytes());
        packet.extend(kind.to_le_bytes());
        packet.extend(body.as_bytes());
        packet.extend([0, 0]);
        Ok(self.0.write_all(&packet)?)
    }

    fn receive(&mut self) -> Result<(i32, String)> {
        let mut size = [0; 4];
        self.0.read_exact(&mut size)?;
        let mut body = vec![0; i32::from_le_bytes(size) as usize];
        self.0.read_exact(&mut body)?;
        let id = i32::from_le_bytes([body[0], body[1], body[2], body[3]]);
        Ok((id, String::from_utf8_lossy(&body[8..body.len() - 2]).into_owned()))
    }

    /// Runs a command. Commands the server can't understand are errors.
    pub fn run(&mut self, command: &str) -> Result<String> {
        self.send(2, COMMAND, command)?;
        let mut reply = self.receive()?.1;
        if reply.chars().count() >= SPLIT {
            self.send(3, MARKER, "")?;
            loop {
                let (id, more) = self.receive()?;
                if id == 3 {
                    break;
                }
                reply += &more;
            }
        }
        if reply.contains("<--[HERE]") {
            bail!("the server rejected \"{command}\": {reply}");
        }
        Ok(reply)
    }
}
