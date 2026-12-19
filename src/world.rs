use super::*;

// Minimal big-endian NBT writer for a single empty overworld.
#[derive(Default)]
struct Compound(Vec<u8>);
fn text(s: &str) -> Vec<u8> {
    let mut out = (s.len() as u16).to_be_bytes().to_vec();
    out.extend(s.as_bytes());
    out
}
impl Compound {
    fn field(&mut self, kind: u8, key: &str, value: impl IntoIterator<Item = u8>) {
        self.0.push(kind);
        self.0.extend(text(key));
        self.0.extend(value);
    }
    fn int(&mut self, key: &str, n: i32) {
        self.field(3, key, n.to_be_bytes())
    }
    fn string(&mut self, key: &str, val: &str) {
        self.field(8, key, text(val))
    }
    fn float(&mut self, key: &str, n: f32) {
        self.field(5, key, n.to_be_bytes())
    }
    fn end(mut self) -> Vec<u8> {
        self.0.push(0);
        self.0
    }
    fn list(&mut self, key: &str, items: Vec<Compound>) {
        let mut body = vec![10];
        body.extend((items.len() as i32).to_be_bytes());
        for item in items {
            body.extend(item.end())
        }
        self.field(9, key, body)
    }
    fn registry(&mut self, key: &str, items: Vec<(&str, Compound)>) {
        let id = format!("minecraft:{key}");
        let mut group = Compound::default();
        group.string("type", &id);
        group.list(
            "value",
            items
                .into_iter()
                .enumerate()
                .map(|(i, (name, entry))| {
                    let mut row = Compound::default();
                    row.int("id", i as i32);
                    row.string("name", &format!("minecraft:{name}"));
                    row.field(10, "element", entry.end());
                    row
                })
                .collect(),
        );
        self.field(10, &id, group.end())
    }
}

fn dimension(p: u32, kind: &str) -> Compound {
    let mut d = Compound::default();
    for k in [
        "piglin_safe",
        "ultrawarm",
        "has_ceiling",
        "respawn_anchor_works",
        "shrunk",
    ] {
        d.field(1, k, [(kind == "the_nether") as u8])
    }
    for k in ["natural", "has_skylight", "bed_works", "has_raids"] {
        d.field(1, k, [(kind == "overworld") as u8])
    }
    d.field(6, "coordinate_scale", 1f64.to_be_bytes());
    d.float("ambient_light", 1.);
    d.int("logical_height", 256);
    d.int("height", 256);
    d.int("min_y", 0);
    d.int("monster_spawn_block_light_limit", 0);
    d.int("monster_spawn_light_level", 0);
    d.string("effects", &format!("minecraft:{kind}"));
    d.string(
        "infiniburn",
        if p >= 758 {
            "#minecraft:infiniburn_overworld"
        } else {
            "minecraft:infiniburn_overworld"
        },
    );
    d
}
// The embedded records contain length-prefixed NBT groups for each protocol.
fn full_data(p: u32) -> &'static [Vec<u8>] {
    use std::{io::Read, sync::OnceLock};
    static CACHE: [OnceLock<Vec<Vec<u8>>>; 25] = [const { OnceLock::new() }; 25];
    CACHE[(p - 751) as usize].get_or_init(|| {
        let mut input = &include_bytes!("registry-data.bin")[..];
        loop {
            let id = u16::from_be_bytes(input[..2].try_into().unwrap()) as u32;
            let len = u32::from_be_bytes(input[2..6].try_into().unwrap()) as usize;
            let payload = &input[6..6 + len];
            input = &input[6 + len..];
            if id != p {
                continue;
            }
            let mut raw = Vec::new();
            flate2::read::GzDecoder::new(payload)
                .read_to_end(&mut raw)
                .unwrap();
            let mut records = vec![];
            let mut rest = &raw[..];
            while !rest.is_empty() {
                let n = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
                records.push(rest[4..4 + n].to_vec());
                rest = &rest[4 + n..];
            }
            return records;
        }
    })
}
fn codec(p: u32, kind: &str) -> Vec<u8> {
    let mut root = Compound::default();
    if p < 751 {
        let mut d = dimension(p, kind);
        d.string("name", &format!("minecraft:{kind}"));
        root.list("dimension", vec![d]);
    } else {
        root.registry("dimension_type", vec![(kind, dimension(p, kind))]);
        root.0.extend(&full_data(p)[0]);
    }
    let mut out = vec![10];
    if p < 764 {
        out.extend([0, 0])
    }
    out.extend(root.end());
    out
}

pub fn join(p: u32, max: usize, opts: &plugins::Options) -> Vec<u8> {
    let world = format!("minecraft:{}", opts.dimension);
    let distance = opts.view_distance;
    let mut b = 1i32.to_be_bytes().to_vec();
    if p >= 751 {
        b.push(0)
    }
    if p < 764 {
        b.extend([opts.game_mode, 255])
    }
    b.push(1);
    b.extend(string(&world));
    if p < 764 {
        b.extend(codec(p, &opts.dimension))
    } else {
        b.extend(var(max as u32));
        b.extend([
            distance,
            opts.simulation_distance,
            opts.reduced_debug as u8,
            0,
            0,
        ])
    }
    if p >= 766 {
        b.push(match opts.dimension.as_str() {
            "the_nether" => 3,
            "the_end" => 2,
            _ => 0,
        })
    } else if (751..759).contains(&p) {
        b.extend([10, 0, 0]);
        b.extend(dimension(p, &opts.dimension).end())
    } else {
        b.extend(string(&world))
    }
    b.extend(string(&world));
    if p < 778 {
        b.extend([0; 8]);
    }
    if p < 764 {
        if p < 751 {
            b.push(max.min(255) as u8)
        } else {
            b.extend(var(max as u32))
        }
        b.push(distance);
        if p >= 757 {
            b.push(opts.simulation_distance)
        }
        b.extend([opts.reduced_debug as u8, 0]);
    } else {
        b.extend([opts.game_mode, 255])
    }
    if p < 778 {
        b.push(0)
    }
    b.push(1);
    if p >= 759 {
        b.push(0)
    }
    if p >= 763 {
        b.push(0)
    }
    if p >= 768 {
        b.push(63)
    }
    if p >= 766 {
        b.push(0)
    }
    if p >= 776 {
        b.push(0)
    }
    b
}

pub async fn configure(s: &mut TcpStream, p: u32, server: &Server) -> io::Result<()> {
    let finish = if p < 766 {
        server
            .prepared(s, cache::Key::Registry(p, true, 0), 5, || {
                Ok(codec(p, &server.options.dimension))
            })
            .await?;
        2
    } else {
        known_packs(s, p, server).await?;
        3
    };
    send(s, finish, &[]).await?;
    for _ in 0..32 {
        if frame(s).await? == [finish] {
            return Ok(());
        }
    }
    Err(invalid())
}

async fn known_packs(s: &mut TcpStream, p: u32, server: &Server) -> io::Result<()> {
    let releases = match p {
        766 => "1.20.5 1.20.6",
        767 => "1.21 1.21.1",
        768 => "1.21.2 1.21.3",
        769 => "1.21.4",
        770 => "1.21.5",
        771 => "1.21.6",
        772 => "1.21.7 1.21.8",
        773 => "1.21.9 1.21.10",
        774 => "1.21.11",
        775 => "26.1 26.1.1 26.1.2",
        776 => "26.2",
        777 => "26.3",
        778 => "26.4",
        _ => return Err(invalid()),
    };
    let mut query = var(releases.split_whitespace().count() as u32);
    for v in releases.split_whitespace() {
        query.extend(string("minecraft"));
        query.extend(string("core"));
        query.extend(string(v))
    }
    send(s, if p >= 777 { 15 } else { 14 }, &query).await?;
    let mut accepted = false;
    for _ in 0..32 {
        let answer = frame(s).await?;
        if answer[0] != 7 {
            continue;
        }
        let mut r = &answer[1..];
        let count = number(&mut r).await?;
        if count == 0 && r.is_empty() && p <= 775 {
            for (i, group) in full_data(p).iter().enumerate() {
                server
                    .prepared(s, cache::Key::Registry(p, true, i), 7, || Ok(group.clone()))
                    .await?;
            }
            return Ok(());
        }
        if count != 1
            || read_string(&mut r, 32).await? != "minecraft"
            || read_string(&mut r, 32).await? != "core"
        {
            return Err(invalid());
        }
        let version = read_string(&mut r, 32).await?;
        accepted = releases.split_whitespace().any(|v| v == version);
        break;
    }
    if !accepted {
        return Err(invalid());
    }
    // Omit entry contents only after the client confirmed its built-in pack.
    for (i, data) in registries(p).iter().enumerate() {
        server
            .prepared(s, cache::Key::Registry(p, false, i), 7, || Ok(data.clone()))
            .await?;
    }
    Ok(())
}

// Vanilla clients resolve these identifiers from the negotiated built-in pack.
// Encode once per protocol and share the immutable packets across connections.
fn registries(p: u32) -> &'static [Vec<u8>] {
    use std::sync::OnceLock;
    static CACHE: [OnceLock<Vec<Vec<u8>>>; 13] = [const { OnceLock::new() }; 13];
    CACHE[(p - 766) as usize].get_or_init(|| {
        include_str!("registries.txt")
            .lines()
            .filter_map(|line| {
                let mut fields = line.split_ascii_whitespace();
                let min = fields.next()?.parse::<u32>().ok()?;
                let max = fields.next()?.parse::<u32>().ok()?;
                if !(min..=max).contains(&p) {
                    return None;
                }
                let registry = fields.next()?;
                let mut data = string(&format!("minecraft:{registry}"));
                data.extend(var(fields.clone().count() as u32));
                for id in fields {
                    data.extend(string(&format!("minecraft:{id}")));
                    data.push(0);
                }
                Some(data)
            })
            .collect()
    })
}

#[test]
fn every_core_pack_has_a_world() {
    for p in 766..=778 {
        let groups = registries(p);
        assert!(groups.len() >= 8);
        assert!(groups[0].starts_with(&string("minecraft:dimension_type")));
        assert!(groups
            .iter()
            .any(|g| g.starts_with(&string("minecraft:worldgen/biome"))));
        assert!(groups.iter().all(|g| g.len() < 32768));
    }
}
