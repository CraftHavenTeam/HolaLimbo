use super::*;
use action_ids::ids;

fn parse<T: std::str::FromStr>(s: &str) -> io::Result<T> {
    s.parse().map_err(|_| invalid())
}
fn hex(value: &str) -> io::Result<Vec<u8>> {
    if !value.is_ascii() || !value.len().is_multiple_of(2) {
        return Err(invalid());
    }
    (0..value.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&value[i..i + 2], 16).map_err(|_| invalid()))
        .collect()
}
fn encode_hex(data: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(2 * data.len());
    for b in data {
        write!(&mut text, "{b:02x}").unwrap()
    }
    text
}
pub fn slot(p: u32, index: i16, item: u32, count: u8, extra: Option<&&str>) -> io::Result<Vec<u8>> {
    if !(0..=45).contains(&index) || count > 127 || item > 32767 {
        return Err(invalid());
    }
    let mut b = vec![0];
    if p >= 756 {
        b.push(0)
    }
    b.extend(index.to_be_bytes());
    let present = count > 0;
    if p >= 766 {
        b.push(count);
        if present {
            b.extend(var(item));
            if let Some(s) = extra {
                b.extend(hex(s)?)
            } else {
                b.extend([0, 0])
            }
        }
    } else {
        if p >= 404 {
            b.push(present as u8);
            if present {
                b.extend(var(item))
            }
        } else {
            b.extend(if present { item as i16 } else { -1 }.to_be_bytes())
        }
        if present {
            b.push(count);
            if p < 393 {
                b.extend([0, 0])
            }
            if let Some(s) = extra {
                b.extend(hex(s)?)
            } else if p < 47 {
                b.extend([255, 255])
            } else {
                b.push(0)
            }
        }
    }
    Ok(b)
}
fn packed(x: i32, y: i32, z: i32, p: u32) -> [u8; 8] {
    let x = x as u64 & 0x3ffffff;
    let y = y as u64 & 0xfff;
    let z = z as u64 & 0x3ffffff;
    ((x << 38)
        | if p < 477 {
            (y << 26) | z
        } else {
            (z << 12) | y
        })
    .to_be_bytes()
}
fn packet(v: Version, mode: &str, value: &str, seq: u32) -> io::Result<Option<(u8, Vec<u8>)>> {
    let p = v.protocol;
    let [event, xp, time, payload, block, inventory, _, kick, transfer, ..] = ids(p);
    let mut b = vec![];
    let args = value.split_whitespace().collect::<Vec<_>>();
    let a = args.as_slice();
    let id = match mode {
        "xp" => {
            let [bar, level, total] = a else {
                return Err(invalid());
            };
            let bar: f32 = parse(bar)?;
            if !(0.0..=1.0).contains(&bar) {
                return Err(invalid());
            }
            b.extend(bar.to_be_bytes());
            for n in [level, total] {
                let n: u32 = parse(n)?;
                if p < 47 {
                    b.extend(n.min(32767).to_be_bytes()[2..].iter())
                } else {
                    b.extend(var(n))
                }
            }
            xp
        }
        "time" => {
            let ticks: u32 = parse(value)?;
            b.extend(0i64.to_be_bytes());
            if p >= 775 {
                b.extend([1, 0]);
                b.extend(var(ticks));
                b.extend([0; 8])
            } else {
                let t = i64::from(ticks);
                b.extend(if p >= 768 { t } else { -t.max(1) }.to_be_bytes());
                if p >= 768 {
                    b.push(0)
                }
            }
            time
        }
        "weather" | "gamemode" | "event" => {
            let (kind, n) = match mode {
                "weather" => match value {
                    "rain" => (1, 0.),
                    "clear" => (2, 0.),
                    _ => return Err(invalid()),
                },
                "gamemode" => {
                    let n: u8 = parse(value)?;
                    if n > 3 {
                        return Err(invalid());
                    }
                    (3, n as f32)
                }
                _ => {
                    let [kind, n] = a else { return Err(invalid()) };
                    (parse(kind)?, parse(n)?)
                }
            };
            if !n.is_finite() {
                return Err(invalid());
            }
            b.push(kind);
            b.extend(n.to_be_bytes());
            event
        }
        "abilities" => {
            let [flags, fly, walk] = a else {
                return Err(invalid());
            };
            let flags: u8 = parse(flags)?;
            if flags > 15 {
                return Err(invalid());
            }
            b.push(flags);
            for n in [fly, walk] {
                let speed: f32 = parse(n)?;
                if !(0.0..=1.0).contains(&speed) {
                    return Err(invalid());
                }
                b.extend(speed.to_be_bytes())
            }
            v.abilities
        }
        "teleport" => {
            let [x, y, z, yaw, pitch] = a else {
                return Err(invalid());
            };
            let xyz: [f64; 3] = [parse(x)?, parse(y)?, parse(z)?];
            let angles: [f32; 2] = [parse(yaw)?, parse(pitch)?];
            if xyz.iter().any(|v| !v.is_finite() || v.abs() > 30_000_000.)
                || angles.iter().any(|v| !v.is_finite())
            {
                return Err(invalid());
            }
            b = v.position_data(xyz, angles, seq);
            v.position
        }
        "block" => {
            let [x, y, z, id] = a else {
                return Err(invalid());
            };
            let (x, y, z, id): (i32, i32, i32, u32) =
                (parse(x)?, parse(y)?, parse(z)?, items::lookup(p, id, true)?);
            if p < 47 {
                b.extend(x.to_be_bytes());
                b.push(y as u8);
                b.extend(z.to_be_bytes());
                b.extend(var(id >> 4));
                b.push((id & 15) as u8)
            } else {
                b.extend(packed(x, y, z, p));
                b.extend(var(id))
            }
            block
        }
        "slot" => {
            let [index, item, count, ..] = a else {
                return Err(invalid());
            };
            b = slot(
                p,
                parse(index)?,
                items::lookup(p, item, false)?,
                parse(count)?,
                a.get(3),
            )?;
            inventory
        }
        "plugin" => {
            let (channel, data) = value.split_once(' ').ok_or_else(invalid)?;
            b.extend(string(channel));
            let bytes = hex(data)?;
            if p < 47 {
                b.extend((bytes.len() as i16).to_be_bytes())
            }
            b.extend(bytes);
            payload
        }
        "connect" => {
            b.extend(string(if p >= 393 {
                "bungeecord:main"
            } else {
                "BungeeCord"
            }));
            let mut data = vec![0, 7];
            data.extend(b"Connect");
            data.extend((value.len() as u16).to_be_bytes());
            data.extend(value.as_bytes());
            if p < 47 {
                b.extend((data.len() as i16).to_be_bytes())
            }
            b.extend(data);
            payload
        }
        "transfer" => {
            let [host, port] = a else {
                return Err(invalid());
            };
            b.extend(string(host));
            b.extend(var(u32::from(parse::<u16>(port)?)));
            transfer
        }
        "kick" => {
            b = display::component(p, value);
            kick
        }
        "packet" => {
            let (id, data) = value.split_once(' ').unwrap_or((value, ""));
            b = hex(data)?;
            parse(id)?
        }
        _ => return Ok(None),
    };
    Ok(Some((id, b)))
}

pub struct Session {
    sequence: u32,
    ping: u128,
    sent: Instant,
}
impl Session {
    pub fn new() -> Self {
        Self {
            sequence: 1,
            ping: 0,
            sent: Instant::now(),
        }
    }
    pub fn challenge(&mut self) {
        self.sent = Instant::now()
    }
    pub fn pong(&mut self) {
        self.ping = self.sent.elapsed().as_millis()
    }
    pub async fn emit(
        &mut self,
        s: &mut (impl AsyncWriteExt + Unpin),
        player: &Player<'_>,
        response: &str,
    ) -> io::Result<()> {
        let v = player.v;
        let text = response
            .replace("{player}", &player.name)
            .replace("{ping}", &self.ping.to_string())
            .replace(
                "{online}",
                &(player.server.max - player.server.slots.available_permits()).to_string(),
            )
            .replace("{protocol}", &v.protocol.to_string());
        let Some((mode, value)) = text.split_once(':') else {
            return v.output(s, &text).await;
        };
        if matches!(
            mode,
            "set_block" | "set_light" | "set_biome" | "reset_chunk"
        ) {
            if player.server.changes.edit(mode, value).is_err() {
                eprintln!("Rejected world edit: {mode}")
            }
            return Ok(());
        }
        if mode == "preview" {
            return inventory::preview(s, player, value).await;
        }
        if mode == "give" {
            return inventory::give(s, player, value).await;
        }
        if mode == "encode" {
            if let Some((id, fields)) = value.split_once(' ') {
                if let (Ok(id), Ok(values)) = (
                    id.parse::<u8>(),
                    serde_json::from_str::<Vec<serde_json::Value>>(fields),
                ) {
                    if let Some(schema) = codec::layout(&player.server.options, v.protocol, id) {
                        if let Ok(body) = codec::encode(schema, &values) {
                            send(s, id, &body).await?
                        }
                    }
                }
            }
            return Ok(());
        }
        if mode == "map" {
            return items::send_map(s, player, value).await;
        }
        if mode == "teleport" {
            self.sequence = self.sequence.wrapping_add(1)
        }
        match packet(v, mode, value, self.sequence) {
            Ok(Some((255, _))) => Ok(()),
            Ok(Some((id, body))) => {
                send(s, id, &body).await?;
                if mode == "kick" {
                    return Err(ErrorKind::ConnectionAborted.into());
                }
                Ok(())
            }
            Ok(None) => v.output(s, &text).await,
            Err(_) => {
                eprintln!("Invalid action: {mode}");
                Ok(())
            }
        }
    }
    pub async fn hook(
        &mut self,
        s: &mut (impl AsyncWriteExt + Unpin),
        player: &Player<'_>,
        event: &str,
        input: &str,
    ) -> io::Result<()> {
        for response in player
            .server
            .plugins
            .call(event, &player.name, player.v.protocol, input)
        {
            self.emit(s, player, &response).await?
        }
        Ok(())
    }
    pub async fn incoming(
        &mut self,
        s: &mut (impl AsyncWriteExt + Unpin),
        player: &Player<'_>,
        data: &[u8],
    ) -> io::Result<()> {
        let plugins = &player.server.plugins;
        let p = player.v.protocol;
        let [_, _, _, _, _, _, _, _, _, chat, payload, confirm, look, ground, click] = ids(p);
        let id = data[0];
        let mut r = &data[1..];
        if id == 255 {
            return Ok(());
        }
        if plugins.has("on_decode") {
            if let Some(schema) = codec::layout(&player.server.options, p, id) {
                if let Ok(values) = codec::decode(schema, r).await {
                    self.hook(s, player, "on_decode", &format!("{} {}", id, json!(values)))
                        .await?
                }
            }
        }
        if plugins.has("on_packet") && data.len() <= 2048 {
            self.hook(s, player, "on_packet", &encode_hex(data)).await?
        }
        if id == chat && plugins.has("on_chat") {
            let message = read_string(&mut r, 1024).await?;
            if p >= 759 || !message.starts_with('/') {
                self.hook(s, player, "on_chat", &message).await?
            }
        } else if id == confirm && plugins.has("on_teleport") {
            let n = number(&mut r).await?;
            self.hook(s, player, "on_teleport", &n.to_string()).await?
        } else if id == payload && plugins.has("on_plugin_message") && r.len() <= 2048 {
            let channel = read_string(&mut r, 256).await?;
            if p < 47 {
                r.read_u16().await?;
            }
            self.hook(
                s,
                player,
                "on_plugin_message",
                &format!("{} {}", channel, encode_hex(r)),
            )
            .await?
        } else if id == click && plugins.has("on_click") {
            self.hook(s, player, "on_click", &encode_hex(&r[..r.len().min(2048)]))
                .await?
        } else {
            let (pos, both, _) = terrain::movement(p);
            if id == pos || id == both || id == look || id == ground {
                if id == pos || id == both {
                    let x = r.read_f64().await?;
                    let y = r.read_f64().await?;
                    if p < 47 {
                        r.read_f64().await?;
                    }
                    let z = r.read_f64().await?;
                    if plugins.has("on_move") {
                        self.hook(s, player, "on_move", &format!("{x} {y} {z}"))
                            .await?
                    }
                }
                if id == look || id == both {
                    let yaw = r.read_f32().await?;
                    let pitch = r.read_f32().await?;
                    if plugins.has("on_rotate") {
                        self.hook(s, player, "on_rotate", &format!("{yaw} {pitch}"))
                            .await?
                    }
                }
                if plugins.has("on_ground") {
                    let f = r.read_u8().await?;
                    self.hook(
                        s,
                        player,
                        "on_ground",
                        if f & 1 == 1 { "true" } else { "false" },
                    )
                    .await?
                }
            }
        }
        Ok(())
    }
}

pub async fn config(s: &mut TcpStream, value: &str) -> io::Result<()> {
    let (id, bytes) = value.split_once(' ').unwrap_or((value, ""));
    send(s, parse(id)?, &hex(bytes)?).await
}
