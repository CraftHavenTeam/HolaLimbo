mod play;
mod velocity;
mod world;
use play::Version;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    bind: String,
    max_players: usize,
    motd: String,
    welcome: String,
    velocity: Velocity,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Velocity {
    enabled: bool,
    secret_file: std::path::PathBuf,
}
#[cfg(test)]
mod tests {
    use super::*;
    async fn connect(server: Arc<Server>, state: u8) -> TcpStream {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (s, _) = listener.accept().await.unwrap();
        tokio::spawn(session(s, server));
        send(&mut client, 0, &[47, 1, b'a', 99, 221, state])
            .await
            .unwrap();
        client
    }

    #[tokio::test]
    async fn login_capacity_status_and_ping() {
        let server = Arc::new(Server {
            max: 1,
            slots: Semaphore::new(1),
            motd: "Hola".into(),
            key: None,
            welcome: "Hola".into(),
        });
        let mut player = connect(server.clone(), 2).await;
        send(&mut player, 0, &string("Steve")).await.unwrap();
        for id in [2, 1, 0x39, 0x21, 8, 2, 0] {
            let packet = frame(&mut player).await.unwrap();
            assert_eq!(packet[0], id);
            if id == 0 {
                send(&mut player, 0, &packet[1..]).await.unwrap()
            }
        }
        let mut extra = connect(server.clone(), 2).await;
        send(&mut extra, 0, &string("Alex")).await.unwrap();
        assert_eq!(frame(&mut extra).await.unwrap()[0], 0);
        let mut query = connect(server, 1).await;
        send(&mut query, 0, &[]).await.unwrap();
        let response = frame(&mut query).await.unwrap();
        let text = read_string(&mut &response[1..], 4096).await.unwrap();
        let status: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(status["players"]["online"], 1);
        send(&mut query, 1, &[42; 8]).await.unwrap();
        assert_eq!(
            frame(&mut query).await.unwrap(),
            [1, 42, 42, 42, 42, 42, 42, 42, 42]
        );
    }

    #[tokio::test]
    async fn packet_limits() {
        assert!(frame(&mut &var(32769)[..]).await.is_err());
        assert!(number(&mut &[255u8; 5][..]).await.is_err());
        assert_eq!(uuid("Steve"), "5627dd98-e6be-3c21-b8a8-e92344183641");
    }
}

use serde_json::json;
use std::{
    io::{self, ErrorKind},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    time::{timeout, Instant},
};

struct Server {
    slots: Semaphore,
    max: usize,
    motd: String,
    key: Option<Vec<u8>>,
    welcome: String,
}

fn invalid() -> io::Error {
    io::Error::from(ErrorKind::InvalidData)
}

fn var(mut n: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    while n >= 128 {
        bytes.push(n as u8 | 128);
        n >>= 7;
    }
    bytes.push(n as u8);
    bytes
}

async fn number(r: &mut (impl AsyncReadExt + Unpin)) -> io::Result<u32> {
    let mut n = 0;
    for shift in (0..35).step_by(7) {
        let b = r.read_u8().await?;
        if shift == 28 && b > 15 {
            return Err(invalid());
        }
        n |= ((b & 127) as u32) << shift;
        if b < 128 {
            return Ok(n);
        }
    }
    Err(invalid())
}

fn string(s: &str) -> Vec<u8> {
    let mut data = var(s.len() as u32);
    data.extend(s.as_bytes());
    data
}

async fn read_string(r: &mut &[u8], max: usize) -> io::Result<String> {
    let len = number(r).await? as usize;
    if len > max || len > r.len() {
        return Err(invalid());
    }
    let (s, rest) = r.split_at(len);
    *r = rest;
    String::from_utf8(s.to_vec()).map_err(|_| invalid())
}

async fn frame(s: &mut (impl AsyncReadExt + Unpin)) -> io::Result<Vec<u8>> {
    let len = number(s).await?;
    if !(1..=32768).contains(&len) {
        return Err(invalid());
    }
    let mut buf = vec![0; len as usize];
    s.read_exact(&mut buf).await?;
    Ok(buf)
}

async fn send(s: &mut (impl AsyncWriteExt + Unpin), id: u8, body: &[u8]) -> io::Result<()> {
    let mut packet = var(body.len() as u32 + 1);
    packet.push(id);
    packet.extend(body);
    timeout(Duration::from_secs(5), s.write_all(&packet)).await?
}

fn uuid(name: &str) -> String {
    let mut hash = md5::compute(format!("OfflinePlayer:{name}")).0;
    hash[6] = (hash[6] & 15) | 48;
    hash[8] = (hash[8] & 63) | 128;
    format_uuid(u128::from_be_bytes(hash))
}
fn format_uuid(id: u128) -> String {
    let h = format!("{id:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

async fn login<'a>(
    s: &mut TcpStream,
    server: &'a Server,
) -> io::Result<Option<(tokio::sync::SemaphorePermit<'a>, Version)>> {
    let packet = frame(s).await?;
    let mut r = &packet[..];
    if number(&mut r).await? != 0 {
        return Err(invalid());
    }
    let protocol = number(&mut r).await?;
    read_string(&mut r, 1020).await?;
    r.read_u16().await?;
    match number(&mut r).await? {
        1 => {
            if frame(s).await? != [0] {
                return Err(invalid());
            }
            let status = json!({"version":{"name":"Hola Limbo 1.7.2–26.4","protocol":Version::find(protocol).filter(|_|server.key.is_none() || protocol>=393).map_or(-1, |_|protocol as i32)},
                "players":{"max":server.max,"online":server.max-server.slots.available_permits()},
                "description":{"text":server.motd}});
            send(s, 0, &string(&status.to_string())).await?;
            let ping = frame(s).await?;
            if ping.len() != 9 || ping[0] != 1 {
                return Err(invalid());
            }
            send(s, 1, &ping[1..]).await?;
            return Ok(None);
        }
        2 => (),
        _ => return Err(invalid()),
    }

    let request = frame(s).await?;
    let mut r = request.as_slice();
    if number(&mut r).await? != 0 {
        return Err(invalid());
    }
    let name = read_string(&mut r, 16).await?;
    if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
        return Err(invalid());
    }
    let Some(version) = Version::find(protocol) else {
        reject(s, "Please use Minecraft Java 1.7.2–26.4.").await?;
        return Ok(None);
    };
    let identity = if let Some(key) = &server.key {
        if protocol < 393 {
            reject(s, "Velocity modern forwarding requires Java Edition 1.13 or later.").await?;
            return Ok(None);
        }
        match velocity::authenticate(s, key, &name).await {
            Ok(id) => id,
            Err(_) => {
                reject(s, "Velocity verification failed.").await?;
                return Ok(None);
            }
        }
    } else {
        uuid(&name)
    };
    let Ok(slot) = server.slots.try_acquire() else {
        reject(s, "The limbo server is full.").await?;
        return Ok(None);
    };
    let id = if protocol == 4 {
        identity.replace('-', "")
    } else {
        identity
    };
    let mut profile = if protocol >= 735 {
        u128::from_str_radix(&id.replace('-', ""), 16)
            .map_err(|_| invalid())?
            .to_be_bytes()
            .to_vec()
    } else {
        string(&id)
    };
    profile.extend(string(&name));
    if protocol >= 759 {
        profile.push(0)
    }
    if (766..=767).contains(&protocol) {
        profile.push(0)
    }
    send(s, 2, &profile).await?;
    if protocol >= 764 {
        world::configure(s, protocol).await?
    }
    version
        .spawn(s, server.max, &server.welcome.replace("{player}", &name))
        .await?;
    Ok(Some((slot, version)))
}

async fn reject(s: &mut TcpStream, message: &str) -> io::Result<()> {
    send(s, 0, &string(&json!({"text":message}).to_string())).await
}

async fn session(mut s: TcpStream, server: Arc<Server>) -> io::Result<()> {
    let Some((_slot, v)) = timeout(Duration::from_secs(10), login(&mut s, &server)).await?? else {
        return Ok(());
    };
    let mut id = 0u32;
    let mut answered = true;
    let mut deadline = Instant::now();
    let (mut reader, mut writer) = s.split();
    loop {
        let pending = frame(&mut reader);
        tokio::pin!(pending);
        loop {
            tokio::select! {
                biased;
                _=tokio::time::sleep_until(deadline)=>{
                    if !answered {return Err(ErrorKind::TimedOut.into())}
                    id=id.wrapping_add(1);
                    send(&mut writer,v.ping,&v.challenge(id)).await?;
                    answered=false;
                    deadline=Instant::now()+Duration::from_secs(if v.protocol<47 {2}else{10});
                }
                result=&mut pending=>{
                    let packet=result?;
                    if packet[0]==v.reply && packet[1..]==v.challenge(id){answered=true}
                    break
                }
            }
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::path::Path::new("config.toml");
    if !path.try_exists()? {
        std::fs::write(path, include_str!("../config.example.toml"))?
    }
    let cfg: Config = toml::from_str(&std::fs::read_to_string(path)?)?;
    let max = cfg.max_players;
    if cfg.welcome.len() > 4096 || cfg.motd.len() > 4096 {
        return Err("welcome and motd must each fit in 4096 bytes".into());
    }
    if !(1..=100000).contains(&max) {
        return Err("max_players must be between 1 and 100000".into());
    }
    let key = if cfg.velocity.enabled {
        let raw = std::fs::read_to_string(cfg.velocity.secret_file)?;
        let key = raw.trim_end_matches(['\r', '\n']);
        if key.trim().is_empty() || key.contains(['\r', '\n']) {
            return Err("Invalid Velocity secret".into());
        }
        Some(key.as_bytes().to_vec())
    } else {
        None
    };
    let server = Arc::new(Server {
        max,
        slots: Semaphore::new(max),
        motd: cfg.motd,
        key,
        welcome: cfg.welcome,
    });
    let listener = TcpListener::bind(&cfg.bind).await?;
    println!(
        "Hola Limbo | {} | Velocity Modern = {}",
        listener.local_addr()?,
        cfg.velocity.enabled
    );
    let connections = Arc::new(Semaphore::new(max + 64));
    loop {
        let (s, _) = listener.accept().await?;
        let Ok(permit) = connections.clone().try_acquire_owned() else {
            continue;
        };
        let server = server.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let _ = session(s, server).await;
        });
    }
}
