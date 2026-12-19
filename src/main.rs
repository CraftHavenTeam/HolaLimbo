mod action_ids;
mod actions;
mod cache;
mod changes;
mod codec;
mod compression;
mod display;
mod formats;
mod inventory;
mod items;
mod java;
mod managed;
mod play;
mod plugins;
mod signs;
mod terrain;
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
    #[serde(default)]
    limbo: plugins::Options,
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
            world_name: "standalone".into(),
            changes: Default::default(),
            cache: Default::default(),
            maps: Default::default(),
            max: 1,
            slots: Semaphore::new(1),
            motd: "Hola".into(),
            key: None,
            welcome: "Hola".into(),
            options: Default::default(),
            plugins: Arc::new(plugins::Plugins::load(&Default::default(), None).unwrap()),
            addresses: Default::default(),
            guard: None,
            terrain: None,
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
    world_name: String,
    changes: Arc<changes::Changes>,
    cache: cache::Cache,
    maps: Arc<items::Maps>,
    options: plugins::Options,
    plugins: Arc<plugins::Plugins>,
    guard: Option<Vec<u8>>,
    terrain: Option<Arc<terrain::Schematic>>,
    addresses: std::sync::Mutex<std::collections::HashMap<std::net::IpAddr, usize>>,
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
    compression::decode(buf).await
}

async fn send(s: &mut (impl AsyncWriteExt + Unpin), id: u8, body: &[u8]) -> io::Result<()> {
    let packet = frame_bytes(id, body)?;
    timeout(Duration::from_secs(5), s.write_all(&packet)).await?
}
fn frame_bytes(id: u8, body: &[u8]) -> io::Result<Vec<u8>> {
    let data = compression::encode([var(id.into()).as_slice(), body].concat())?;
    let mut packet = var(data.len() as u32);
    packet.extend(data);
    Ok(packet)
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

struct Player<'a> {
    _slot: tokio::sync::SemaphorePermit<'a>,
    server: &'a Server,
    ip: std::net::IpAddr,
    name: String,
    id: String,
    v: Version,
    joined: bool,
}
impl Drop for Player<'_> {
    fn drop(&mut self) {
        if self.server.options.per_ip > 0 {
            let mut counts = self.server.addresses.lock().unwrap();
            if let Some(n) = counts.get_mut(&self.ip) {
                *n -= 1;
                if *n == 0 {
                    counts.remove(&self.ip);
                }
            }
        }
        if self.joined {
            self.server.plugins.leave(self);
            self.log("leave");
        }
    }
}
impl Player<'_> {
    fn log(&self, event: &str) {
        if self.server.options.json_logs {
            println!(
                "{}",
                json!({"event":event,"name":self.name,"protocol":self.v.protocol,"online":self.server.max-self.server.slots.available_permits()-usize::from(event=="leave")})
            )
        }
    }
}
async fn login<'a>(s: &mut TcpStream, server: &'a Server) -> io::Result<Option<Player<'a>>> {
    let packet = frame(s).await?;
    let mut r = &packet[..];
    if number(&mut r).await? != 0 {
        return Err(invalid());
    }
    let protocol = number(&mut r).await?;
    let host = read_string(&mut r, 32767).await?;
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
    let username = name
        .strip_prefix(&server.options.floodgate_prefix)
        .unwrap_or(&name);
    if username.is_empty()
        || !username
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(invalid());
    }
    let Some(version) = Version::find(protocol) else {
        reject(s, "Please use Minecraft Java 1.7.2–26.4.").await?;
        return Ok(None);
    };
    let peer = s.peer_addr()?.ip();
    let profile_data = if let Some(key) = &server.key {
        if protocol < 393 {
            reject(
                s,
                "Velocity modern forwarding requires Java Edition 1.13 or later.",
            )
            .await?;
            return Ok(None);
        }
        match velocity::authenticate(s, key, &name).await {
            Ok(id) => id,
            Err(_) => {
                reject(s, "Velocity verification failed.").await?;
                return Ok(None);
            }
        }
    } else if server.options.legacy {
        if !server.options.trusted_proxies.contains(&peer) {
            return Err(invalid());
        }
        velocity::legacy(&host, server.guard.as_deref())?
    } else {
        velocity::Profile {
            id: uuid(&name),
            properties: vec![],
            ip: peer,
        }
    };
    let Ok(slot) = server.slots.try_acquire() else {
        reject(s, "The limbo server is full.").await?;
        return Ok(None);
    };
    let ip = profile_data.ip;
    if server.options.per_ip > 0 {
        let allowed = {
            let mut counts = server.addresses.lock().unwrap();
            let count = counts.entry(ip).or_default();
            if *count >= server.options.per_ip {
                false
            } else {
                *count += 1;
                true
            }
        };
        if !allowed {
            reject(s, "Too many players from this address.").await?;
            return Ok(None);
        }
    }
    let mut player = Player {
        _slot: slot,
        server,
        ip,
        name: name.clone(),
        id: profile_data.id.clone(),
        v: version,
        joined: false,
    };
    let identity = profile_data.id.clone();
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
        profile.extend(profile_data.textures())
    }
    if (766..=767).contains(&protocol) {
        profile.push(0)
    }
    for response in server
        .plugins
        .dispatch("on_login", &player, &player.id)
        .await?
    {
        if let Some(reason) = response.strip_prefix("kick:") {
            reject(s, reason).await?;
            return Ok(None);
        }
    }
    let limit = server.options.compression_threshold;
    if protocol >= 776 {
        let mut session_id = [0; 16];
        getrandom::fill(&mut session_id)
            .map_err(|_| io::Error::other("Session ID generation failed"))?;
        session_id[6] = (session_id[6] & 15) | 64;
        session_id[8] = (session_id[8] & 63) | 128;
        profile.extend(session_id);
    }
    if protocol == 778 {
        profile.push(if limit >= 0 { 2 } else { 0 })
    }
    if protocol >= 47 && limit >= 0 {
        send(s, 3, &var(limit as u32)).await?;
        if protocol < 778 {
            compression::LIMIT.with(|l| l.set(Some(limit as usize)));
        }
    }
    send(s, 2, &profile).await?;
    if protocol >= 764 {
        if frame(s).await? != [3] {
            return Err(invalid());
        }
        // 26.4 enables negotiated options only after Login Acknowledged.
        if protocol == 778 && limit >= 0 {
            compression::LIMIT.with(|l| l.set(Some(limit as usize)))
        }
        for message in server
            .plugins
            .dispatch("on_config", &player, &player.id)
            .await?
        {
            if let Some(raw) = message.strip_prefix("packet:") {
                actions::config(s, raw).await?;
            }
        }
        world::configure(s, protocol, server).await?
    }
    version.spawn(s, server, &name, &profile_data).await?;
    player.joined = true;
    player.log("join");
    Ok(Some(player))
}

async fn reject(s: &mut TcpStream, message: &str) -> io::Result<()> {
    send(s, 0, &string(&json!({"text":message}).to_string())).await
}

async fn session(s: TcpStream, server: Arc<Server>) -> io::Result<()> {
    compression::LIMIT
        .scope(std::cell::Cell::new(None), connected(s, server))
        .await
}
async fn connected(mut s: TcpStream, server: Arc<Server>) -> io::Result<()> {
    let mut updates = server.changes.updates.subscribe();
    let Some(player) = timeout(
        Duration::from_secs(server.options.login_timeout),
        login(&mut s, &server),
    )
    .await??
    else {
        return Ok(());
    };
    let v = player.v;
    let mut view = terrain::View::new(&server);
    let mut tick = tokio::time::interval(Duration::from_micros(
        1_000_000 / u64::from(server.options.chunks_per_second),
    ));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut api = actions::Session::new();
    inventory::restore(&mut s, &player).await?;
    for action in &server.options.on_spawn {
        api.emit(&mut s, &player, action).await?;
    }
    for event in ["on_spawn", "on_join"] {
        api.hook(&mut s, &player, event, &player.id).await?
    }
    let has_tick = server.plugins.has("on_tick");
    let has_input = [
        "on_move",
        "on_rotate",
        "on_ground",
        "on_teleport",
        "on_chat",
        "on_packet",
        "on_decode",
        "on_plugin_message",
        "on_click",
    ]
    .iter()
    .any(|h| server.plugins.has(h));
    let mut timer = tokio::time::interval(Duration::from_millis(server.options.tick_ms));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    timer.reset();
    let started = Instant::now();
    let mut budget = 64;
    let mut window = started;
    let mut input_bytes = 0usize;
    let mut last_command = None;
    let mut id = 1u32;
    send(&mut s, v.ping, &v.challenge(id)).await?;
    api.challenge();
    let mut answered = false;
    let mut deadline = Instant::now() + Duration::from_secs(if v.protocol < 47 { 2 } else { 10 });
    let (mut reader, mut writer) = s.split();
    loop {
        let pending = frame(&mut reader);
        tokio::pin!(pending);
        loop {
            tokio::select! {
                _=tokio::time::sleep_until(deadline)=>{
                    if !answered {return Err(ErrorKind::TimedOut.into())}
                    id=id.wrapping_add(1);
                    send(&mut writer,v.ping,&v.challenge(id)).await?;
                    answered=false;
                    api.challenge();
                    deadline=Instant::now()+Duration::from_secs(if v.protocol<47 {2}else{10});
                }
                _=tick.tick(), if view.pending()=>{
                    timeout(Duration::from_secs(5),view.step(&mut writer,v.protocol,&server)).await??;
                }
                _=timer.tick(), if has_tick=>{
                    api.hook(&mut writer,&player,"on_tick",&started.elapsed().as_millis().to_string()).await?;
                }
                change=updates.recv()=>{
                    match change {
                        Ok(c)=>view.refresh(c,&server),
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_))=>view.resync(&server),
                        Err(_)=>return Err(invalid()),
                    }
                }
                result=&mut pending=>{
                    let packet=result?;
                    if window.elapsed()>=Duration::from_secs(1){
                        budget=64;
                        window=Instant::now();
                        input_bytes=0;
                    }
                    input_bytes+=packet.len();
                    if packet.len()>server.options.max_play_packet||input_bytes>server.options.max_input_per_second{return Err(invalid())}
                    if packet[0]==action_ids::ids(v.protocol)[9]&&server.options.max_chat_bytes<1024{
                        read_string(&mut &packet[1..],server.options.max_chat_bytes).await?;
                    }
                    if server.terrain.is_some()||server.changes.active(){view.observe(v.protocol,&packet)}
                    if packet[0]==v.reply && !answered && packet[1..]==v.challenge(id){
                        answered=true;
                        api.pong()
                    }
                    if has_input{
                        if budget>0{
                            budget-=1;
                            api.incoming(&mut writer,&player,&packet).await?
                        }
                    }
                    if let Some(command)=v.command(&packet).await?{
                        if last_command.is_none_or(|t:Instant|t.elapsed()>=Duration::from_millis(200)){
                            last_command=Some(Instant::now());
                            let key=command.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
                            if let Some(message)=server.options.commands.get(&key){
                                api.emit(&mut writer,&player,message).await?;
                            }
                            api.hook(&mut writer,&player,"on_command",&command).await?;
                        }
                    }
                    break
                }
            }
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::path::Path::new("config.toml");
    let managed = std::env::args_os().nth(1).is_some_and(|x| x == "--worlds");
    if (managed || std::env::args_os().len() == 1) && !path.try_exists()? {
        std::fs::write(path, include_str!("../config.example.toml"))?
    }
    let mut paths = std::env::args_os()
        .skip(if managed { 3 } else { 1 })
        .map(std::path::PathBuf::from)
        .collect::<Vec<_>>();
    if paths.is_empty() {
        paths.push(path.to_path_buf())
    }
    let mut listeners = Vec::new();
    for path in paths {
        let mut cfg: Config = toml::from_str(&std::fs::read_to_string(path)?)?;
        if managed {
            cfg.velocity.enabled = true;
            cfg.velocity.secret_file = std::env::args_os()
                .nth(2)
                .ok_or("Expected forwarding secret path")?
                .into();
        }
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
        cfg.limbo.validate(cfg.velocity.enabled)?;
        let guard = if cfg.limbo.bungeeguard_file.is_empty() {
            None
        } else {
            let token = std::fs::read_to_string(&cfg.limbo.bungeeguard_file)?
                .trim()
                .as_bytes()
                .to_vec();
            if token.is_empty() {
                return Err("Empty BungeeGuard token".into());
            }
            Some(token)
        };
        let changes = Arc::new(changes::Changes::default());
        if !cfg.limbo.inventory_directory.is_empty() {
            std::fs::create_dir_all(&cfg.limbo.inventory_directory)?;
        }
        let terrain = terrain::load(&cfg.limbo)?.map(Arc::new);
        let server = Arc::new(Server {
            world_name: "standalone".into(),
            cache: Default::default(),
            guard,
            changes: changes.clone(),
            addresses: Default::default(),
            plugins: Arc::new(plugins::Plugins::with_world(
                &cfg.limbo,
                terrain.clone(),
                changes,
                java::Host::start(&cfg.limbo.java_host, &cfg.limbo.plugin_directory)?.map(Arc::new),
            )?),
            terrain,
            maps: Arc::new(items::load(&cfg.limbo)?),
            options: cfg.limbo,
            max,
            slots: Semaphore::new(max),
            motd: cfg.motd,
            key,
            welcome: cfg.welcome,
        });
        if managed {
            managed::run(server).await?;
            return Ok(());
        }
        let listener = TcpListener::bind(&cfg.bind).await?;
        if server.options.json_logs {
            println!(
                "{}",
                json!({"event":"ready","address":listener.local_addr()?.to_string(),"velocity":cfg.velocity.enabled})
            )
        } else {
            println!(
                "Hola Limbo | {} | Velocity Modern = {}",
                listener.local_addr()?,
                cfg.velocity.enabled
            );
        }
        listeners.push((listener, server));
    }
    let mut tasks = tokio::task::JoinSet::new();
    for (listener, server) in listeners {
        tasks.spawn(serve(listener, server));
    }
    tasks.join_next().await.unwrap()??;
    Ok(())
}
async fn serve(listener: TcpListener, server: Arc<Server>) -> io::Result<()> {
    let connections = Arc::new(Semaphore::new(server.max + 64));
    if server.options.metrics_seconds > 0 {
        let owner = Arc::downgrade(&server);
        let seconds = server.options.metrics_seconds;
        let address = listener.local_addr()?.to_string();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(seconds)).await;
                let Some(server) = owner.upgrade() else { break };
                println!(
                    "{}",
                    json!({"event":"metrics","address":address,"online":server.max-server.slots.available_permits(),"cache":server.cache.stats()})
                );
            }
        });
    }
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
