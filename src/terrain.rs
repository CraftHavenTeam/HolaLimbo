use super::*;
use fastnbt::ByteArray;
use flate2::read::GzDecoder;
use std::{collections::HashMap, io::Read};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Volume {
    width: u16,
    height: u16,
    length: u16,
    #[serde(default)]
    palette: HashMap<String, u32>,
    #[serde(default)]
    block_entities: Vec<HashMap<String, fastnbt::Value>>,
    block_data: Option<ByteArray>,
    blocks: Option<Blocks>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Blocks {
    palette: HashMap<String, u32>,
    #[serde(default)]
    block_entities: Vec<HashMap<String, fastnbt::Value>>,
    data: ByteArray,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Root {
    Wrapped {
        #[serde(rename = "Schematic")]
        schematic: Volume,
    },
    Direct(Volume),
}

type Props = Vec<(String, Vec<String>)>;
type Modern = HashMap<String, (u32, u32, Props)>;
type Legacy = HashMap<String, Vec<(u32, Vec<(String, String)>)>>;
struct State<'a> {
    name: &'a str,
    fields: HashMap<&'a str, &'a str>,
}
impl<'a> State<'a> {
    fn parse(s: &'a str) -> io::Result<Self> {
        let s = s.strip_prefix("minecraft:").unwrap_or(s);
        let mut fields = HashMap::new();
        let name = if let Some((name, values)) = s.split_once('[') {
            for pair in values.strip_suffix(']').ok_or_else(invalid)?.split(',') {
                let (k, v) = pair.split_once('=').ok_or_else(invalid)?;
                if fields.insert(k, v).is_some() {
                    return Err(invalid());
                }
            }
            name
        } else {
            s
        };
        Ok(Self { name, fields })
    }
    fn alias(&self) -> &str {
        match self.name {
            "sign" => "oak_sign",
            "wall_sign" => "oak_wall_sign",
            n if n.ends_with("_wall_sign") => "wall_sign",
            n if n.ends_with("_sign") && !n.ends_with("hanging_sign") => "sign",
            "short_grass" => "grass",
            "grass" => "short_grass",
            "dirt_path" => "grass_path",
            "grass_path" => "dirt_path",
            "water_cauldron" => "cauldron",
            _ => self.name,
        }
    }
    fn modern(&self, m: &Modern) -> Option<u32> {
        let &(base, default, ref props) = m.get(self.name).or_else(|| m.get(self.alias()))?;
        let mut id = base;
        let mut stride = 1;
        for (name, values) in props.iter().rev() {
            let n = values.len() as u32;
            let index = self
                .fields
                .get(name.as_str())
                .and_then(|v| values.iter().position(|s| s == v))
                .map_or((default - base) / stride % n, |i| i as u32);
            id += index * stride;
            stride *= n;
        }
        Some(id)
    }
    fn legacy(&self, m: &Legacy) -> Option<u32> {
        let items = m.get(self.name).or_else(|| m.get(self.alias()))?;
        items
            .iter()
            .min_by_key(|(_, fields)| {
                fields
                    .iter()
                    .filter(|(k, v)| self.fields.get(k.as_str()).is_some_and(|&x| x != v))
                    .count()
            })
            .map(|v| v.0)
    }
}

struct Palette {
    bits: u8,
    ids: Vec<u32>,
    air: Vec<u32>,
    fluids: Vec<bool>,
}
fn resolve(
    states: &[State],
    fallback: &str,
) -> io::Result<std::collections::BTreeMap<u32, Palette>> {
    let mut tables = std::collections::BTreeMap::new();
    let mut bytes = &include_bytes!("blocks.bin")[..];
    let fallback = State::parse(fallback)?;
    while !bytes.is_empty() {
        let p = u16::from_be_bytes(bytes[..2].try_into().unwrap()) as u32;
        let len = u32::from_be_bytes(bytes[2..6].try_into().unwrap()) as usize;
        let decoder = GzDecoder::new(&bytes[6..6 + len]);
        bytes = &bytes[6 + len..];
        let missing = || {
            io::Error::new(
                ErrorKind::InvalidInput,
                format!("missing_block is unavailable for protocol {p}"),
            )
        };
        let mut fluids = Vec::new();
        let (bits, ids, air) = if p < 393 {
            let (bits, m): (u8, Legacy) = serde_json::from_reader(decoder)?;
            let default = fallback.legacy(&m).ok_or_else(missing)?;
            (
                bits,
                states
                    .iter()
                    .map(|s| s.legacy(&m).unwrap_or(default))
                    .collect(),
                vec![0],
            )
        } else {
            let (bits, m): (u8, Modern) = serde_json::from_reader(decoder)?;
            let default = fallback.modern(&m).ok_or_else(missing)?;
            if p >= 775 {
                fluids.resize(1 << bits, false);
                for (name, (base, _, props)) in &m {
                    let wet = matches!(
                        name.as_str(),
                        "water"
                            | "lava"
                            | "bubble_column"
                            | "kelp"
                            | "kelp_plant"
                            | "seagrass"
                            | "tall_seagrass"
                    );
                    let mut stride = 1;
                    let mut waterlogged = None;
                    for (k, values) in props.iter().rev() {
                        if k == "waterlogged" {
                            waterlogged = Some((stride, values))
                        }
                        stride *= values.len()
                    }
                    for i in 0..stride {
                        fluids[*base as usize + i] = wet
                            || waterlogged.is_some_and(|(step, values)| {
                                values[i / step % values.len()] == "true"
                            });
                    }
                }
            }
            let mut air = vec![0];
            for name in ["cave_air", "void_air"] {
                if let Some(row) = m.get(name) {
                    air.push(row.1)
                }
            }
            (
                bits,
                states
                    .iter()
                    .map(|s| s.modern(&m).unwrap_or(default))
                    .collect(),
                air,
            )
        };
        tables.insert(
            p,
            Palette {
                bits,
                ids,
                air,
                fluids,
            },
        );
    }
    Ok(tables)
}

pub struct Schematic {
    pub containers: inventory::Containers,
    palette: Vec<String>,
    signs: signs::Index,
    origin: [i32; 3],
    size: [usize; 3],
    cells: Vec<u16>,
    tables: std::collections::BTreeMap<u32, Palette>,
}
fn next_key(data: &mut std::slice::Iter<i8>) -> io::Result<u32> {
    let mut value = 0;
    for shift in (0..=28).step_by(7) {
        let b = *data.next().ok_or_else(invalid)? as u8;
        if shift == 28 && b > 7 {
            return Err(invalid());
        }
        value |= u32::from(b & 127) << shift;
        if b < 128 {
            return Ok(value);
        }
    }
    Err(invalid())
}
pub fn load(opts: &plugins::Options) -> io::Result<Option<Schematic>> {
    let path = &opts.schematic;
    if path.is_empty() {
        return Ok(None);
    }
    let limit = u64::from(opts.schematic_limit_mib) << 20;
    let mut raw = Vec::new();
    GzDecoder::new(std::fs::File::open(path)?)
        .take(limit + 1)
        .read_to_end(&mut raw)?;
    if raw.len() as u64 > limit {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "Increase schematic_limit_mib to load this map",
        ));
    }
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let formats::Map {
        size,
        palette,
        cells,
        entities,
    } = match ext.as_str() {
        "nbt" => formats::structure(&raw, limit as usize)?,
        "schematic" => formats::classic(&raw, limit as usize)?,
        _ => sponge(&raw)?,
    };
    drop(raw);
    let total = cells.len();
    let [x, _, z] = opts.spawn;
    let origin =
        opts.schematic_origin
            .unwrap_or([(x.floor() as i32) & !15, 0, (z.floor() as i32) & !15]);
    if total == 0
        || origin.iter().any(|x| x.unsigned_abs() > 30_000_000)
        || origin[1] < -64
        || origin[1] + size[1] as i32 > 320
    {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "Invalid map dimensions or Y outside -64..319",
        ));
    }
    let states = palette
        .iter()
        .map(|s| State::parse(s))
        .collect::<io::Result<Vec<_>>>()?;
    let names = states.iter().map(|s| s.name).collect::<Vec<_>>();
    let containers = inventory::containers(&entities, origin, size)?;
    let signs = signs::index(entities, origin, size, &cells, &names)?;
    Ok(Some(Schematic {
        containers,
        signs,
        origin,
        size,
        cells,
        tables: resolve(&states, &opts.missing_block)?,
        palette,
    }))
}
impl Schematic {
    pub fn at(&self, point: [i64; 3]) -> &str {
        let mut local = [0usize; 3];
        for i in 0..3 {
            let Some(offset) = point[i].checked_sub(self.origin[i] as i64) else {
                return "minecraft:air";
            };
            if offset < 0 || offset as usize >= self.size[i] {
                return "minecraft:air";
            }
            local[i] = offset as usize
        }
        let [x, y, z] = local;
        &self.palette[self.cells[(y * self.size[2] + z) * self.size[0] + x] as usize]
    }
    fn intersects(&self, x: i32, z: i32) -> bool {
        [(x, 0), (z, 2)].iter().all(|&(c, i)| {
            c * 16 + 15 >= self.origin[i] && c * 16 < self.origin[i] + self.size[i] as i32
        })
    }
    fn fill(&self, cx: i32, cy: i32, cz: i32, pal: &Palette, row: &mut [u32]) {
        let [ox, oy, oz] = self.origin;
        let [w, h, l] = self.size;
        let left = cx * 16 - ox;
        let a = (-left).clamp(0, 16) as usize;
        let b = (w as i32 - left).clamp(0, 16) as usize;
        if a >= b {
            return;
        }
        for y in 0..16 {
            let sy = (cy * 16 + y as i32 - oy) as usize;
            if sy >= h {
                continue;
            }
            for z in 0..16 {
                let sz = (cz * 16 + z as i32 - oz) as usize;
                if sz >= l {
                    continue;
                }
                let start = (sy * l + sz) * w + (left + a as i32) as usize;
                let dest = (y * 16 + z) * 16 + a;
                for (slot, &index) in row[dest..dest + b - a].iter_mut().zip(&self.cells[start..]) {
                    *slot = pal.ids[index as usize];
                }
            }
        }
    }
}
fn section(p: u32, cells: &[u32], pal: &Palette, buf: &mut Vec<u8>) {
    let count = cells.iter().filter(|b| !pal.air.contains(b)).count() as u16;
    if p >= 477 {
        buf.extend(count.to_be_bytes())
    }
    if p >= 775 {
        let count = cells
            .iter()
            .filter(|&&id| pal.fluids.get(id as usize) == Some(&true))
            .count() as u16;
        buf.extend(count.to_be_bytes());
    }
    let mut values = Vec::new();
    let mut indices = HashMap::new();
    for &id in cells {
        indices.entry(id).or_insert_with(|| {
            values.push(id);
            values.len() - 1
        });
        if values.len() > 256 {
            break;
        }
    }
    if p >= 757 && values.len() == 1 {
        buf.push(0);
        buf.extend(var(values[0]));
        if p < 770 {
            buf.push(0)
        }
    } else {
        let direct = values.len() > 256;
        let bits = if direct {
            pal.bits as usize
        } else {
            (usize::BITS - (values.len() - 1).leading_zeros()).max(4) as usize
        };
        buf.push(bits as u8);
        if !direct {
            buf.extend(var(values.len() as u32));
            for id in values {
                buf.extend(var(id))
            }
        } else if p < 393 {
            buf.push(0)
        }
        let padded = p >= 735;
        let per = 64 / bits;
        let len = if padded {
            4096usize.div_ceil(per)
        } else {
            64 * bits
        };
        let mut words = vec![0u64; len];
        for (i, &id) in cells.iter().enumerate() {
            let value = if direct {
                id as u64
            } else {
                indices[&id] as u64
            };
            let (word, off) = if padded {
                (i / per, i % per * bits)
            } else {
                (i * bits / 64, i * bits % 64)
            };
            words[word] |= value << off;
            if off + bits > 64 {
                words[word + 1] |= value >> (64 - off)
            }
        }
        if p < 770 {
            buf.extend(var(len as u32))
        }
        for word in words {
            buf.extend(word.to_be_bytes())
        }
    }
}
pub async fn send_chunk(s: &mut TcpStream, p: u32, server: &Server) -> io::Result<()> {
    let [x, _, z] = server.options.spawn;
    let (cx, cz) = ((x.floor() as i32) >> 4, (z.floor() as i32) >> 4);
    let [_, _, _, _, _, _, _, packet, center, _] = display::ids(p);
    if packet == 255 {
        return Ok(());
    }
    if center != 255 {
        send(s, center, &[var(cx as u32), var(cz as u32)].concat()).await?
    }
    chunk(s, p, server, cx, cz, packet).await
}
async fn chunk<W: tokio::io::AsyncWrite + Unpin>(
    s: &mut W,
    p: u32,
    server: &Server,
    cx: i32,
    cz: i32,
    packet: u8,
) -> io::Result<()> {
    let signs = server
        .terrain
        .as_ref()
        .and_then(|t| t.signs.get(&(cx, cz)))
        .map(Vec::as_slice)
        .unwrap_or_default();
    let change = server.changes.snapshot((cx, cz));
    let blank = changes::Patch::default();
    let patch = change.as_deref().unwrap_or(&blank);
    let filtered;
    let signs = if !patch.blocks.is_empty() && !signs.is_empty() {
        filtered = signs
            .iter()
            .filter(|s| !patch.blocks.contains_key(&s.pos))
            .cloned()
            .collect::<Vec<_>>();
        &filtered[..]
    } else {
        signs
    };
    server
        .prepared(
            s,
            cache::Key::Chunk(p, cx, cz, patch.version),
            packet,
            || {
                let mut b = cx.to_be_bytes().to_vec();
                b.extend(cz.to_be_bytes());
                let mut data = vec![];
                let opts = &server.options;
                let overworld = opts.dimension == "overworld";
                let biome = opts.biome.unwrap_or(if p < 751 { 1 } else { 0 });
                let (start, end) = if p >= 766 && overworld {
                    (-4, 20)
                } else {
                    (0, 16)
                };
                let empty = Palette {
                    bits: if p >= 777 {
                        16
                    } else if p >= 735 {
                        15
                    } else if p >= 393 {
                        14
                    } else {
                        13
                    },
                    ids: vec![],
                    air: vec![0],
                    fluids: vec![],
                };
                let mut rows = vec![0u32; 4096 * ((end - start) as usize)];
                let mut mask = 1u32;
                let mut pal = &empty;
                if let Some(t) = &server.terrain {
                    pal = t.tables.range(..=p).next_back().unwrap().1;
                    for (i, row) in rows.chunks_exact_mut(4096).enumerate() {
                        t.fill(cx, start + i as i32, cz, pal, row);
                        if row.iter().any(|&v| v != 0) {
                            mask |= 1 << i
                        }
                    }
                }
                patch.apply(p, start, &mut rows, &mut mask, opts);
                let cells = |i: usize| &rows[i * 4096..(i + 1) * 4096];
                let mut columns = [biome; 256];
                if p < 573 {
                    for (i, v) in columns.iter_mut().enumerate() {
                        *v = patch.biome(cx * 16 + i as i32 % 16, 0, cz * 16 + i as i32 / 16, biome)
                    }
                }
                if p < 755 {
                    b.push(1)
                }
                if p == 735 || p == 736 {
                    b.push(1)
                }
                if p < 107 {
                    b.extend((mask as u16).to_be_bytes())
                } else if p < 755 {
                    b.extend(var(mask))
                } else if p < 757 {
                    b.push(1);
                    b.extend((mask as u64).to_be_bytes())
                }
                if p < 47 {
                    use std::io::Write;
                    b.extend([0, 0]);
                    let mut encoder =
                        flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
                    for i in 0..16 {
                        if mask & (1 << i) != 0 {
                            encoder.write_all(
                                &cells(i).iter().map(|&c| (c >> 4) as u8).collect::<Vec<_>>(),
                            )?
                        }
                    }
                    for i in 0..16 {
                        if mask & (1 << i) != 0 {
                            let meta: Vec<u8> = cells(i)
                                .chunks_exact(2)
                                .map(|v| ((v[0] & 15) | ((v[1] & 15) << 4)) as u8)
                                .collect();
                            encoder.write_all(&meta)?
                        }
                    }
                    let mut light = vec![];
                    for channel in 0..=usize::from(overworld) {
                        for i in 0..16 {
                            if mask & (1 << i) != 0 {
                                patch.layer(
                                    i,
                                    1 - channel,
                                    if channel == 0 {
                                        opts.block_light
                                    } else {
                                        opts.sky_light
                                    },
                                    &mut light,
                                )
                            }
                        }
                    }
                    encoder.write_all(&light)?;
                    encoder.write_all(&columns)?;
                    let compressed = encoder.finish()?;
                    b.extend((compressed.len() as i32).to_be_bytes());
                    b.extend(compressed);
                    return Ok(b);
                }
                if p >= 770 {
                    b.push(0)
                } else if p >= 764 {
                    b.extend([10, 0])
                } else if p >= 477 {
                    b.extend([10, 0, 0, 0])
                }
                if (573..757).contains(&p) {
                    if p >= 751 {
                        b.extend(var(1024));
                    }
                    for i in 0..1024 {
                        let id = patch.biome(
                            cx * 16 + 4 * (i % 4),
                            4 * (i / 16),
                            cz * 16 + 4 * ((i / 4) % 4),
                            biome,
                        );
                        if p < 751 {
                            b.extend(i32::from(id).to_be_bytes())
                        } else {
                            b.push(id)
                        }
                    }
                }
                if p == 47 {
                    for i in 0..16 {
                        if mask & (1 << i) != 0 {
                            for &c in cells(i) {
                                data.extend((c as u16).to_le_bytes())
                            }
                        }
                    }
                    for channel in 0..=usize::from(overworld) {
                        for i in 0..16 {
                            if mask & (1 << i) != 0 {
                                patch.layer(
                                    i,
                                    1 - channel,
                                    if channel == 0 {
                                        opts.block_light
                                    } else {
                                        opts.sky_light
                                    },
                                    &mut data,
                                )
                            }
                        }
                    }
                } else {
                    for i in 0..(end - start) as usize {
                        if p < 757 && mask & (1 << i) == 0 {
                            continue;
                        }
                        let sy = start + i as i32;
                        if p >= 757 && mask & (1 << i) == 0 {
                            data.extend([0, 0]);
                            if p >= 775 {
                                data.extend([0, 0])
                            }
                            data.extend([0, 0]);
                            if p < 770 {
                                data.push(0)
                            }
                        } else {
                            section(p, cells(i), pal, &mut data)
                        }
                        if p >= 757 {
                            patch.biomes(p, sy, (cx, cz), biome, &mut data)
                        }
                        if p < 477 {
                            patch.layer(sy, 1, opts.block_light, &mut data);
                            if overworld {
                                patch.layer(sy, 0, opts.sky_light, &mut data)
                            }
                        }
                    }
                }
                if p < 393 {
                    data.extend(columns)
                } else if p < 573 {
                    for id in columns {
                        data.extend(i32::from(id).to_be_bytes())
                    }
                }
                b.extend(var(data.len() as u32));
                b.extend(data);
                if p >= 110 {
                    signs::append(&mut b, p, signs)?;
                }
                if p >= 757 {
                    patch.lighting(p, start, end, opts, &mut b);
                }
                Ok(b)
            },
        )
        .await?;
    if (477..757).contains(&p)
        && (server.terrain.is_some()
            || patch.version != 0
            || server.options.block_light != 0
            || server.options.sky_light != 15
            || server
                .changes
                .edited
                .load(std::sync::atomic::Ordering::Relaxed))
    {
        let light = match p {
            477..=498 | 735 | 736 => 36,
            751..=754 => 35,
            _ => 37,
        };
        server
            .prepared(
                s,
                cache::Key::Light(p, cx, cz, patch.version),
                light,
                || {
                    let mut out = var(cx as u32);
                    out.extend(var(cz as u32));
                    patch.lighting(p, 0, 16, &server.options, &mut out);
                    Ok(out)
                },
            )
            .await?;
    }
    signs::legacy(s, p, signs).await
}

// Movement, movement with rotation and forget-chunk packet IDs.
pub fn movement(p: u32) -> (u8, u8, u8) {
    let (pos, forget) = match p {
        ..=47 => return (4, 6, 255),
        48..=316 => (12, 29),
        335 => (14, 29),
        317..=340 => (13, 29),
        341..=404 => (16, 31),
        405..=498 => (17, 29),
        499..=578 => (17, 30),
        579..=736 => (18, 29),
        737..=754 => (18, 28),
        755..=758 => (17, 29),
        759 => (19, 26),
        760 => (20, 28),
        761 => (19, 27),
        762..=763 => (20, 30),
        764 => (22, 31),
        765 => (23, 31),
        766..=767 => (26, 33),
        768..=769 => (28, 34),
        770 => (28, 33),
        771..=772 => (29, 33),
        773..=774 => (29, 37),
        775..=776 => (30, 37),
        777 => (30, 38),
        _ => (30, 39),
    };
    (pos, pos + 1, forget)
}
type Coord = (i32, i32);
pub struct View {
    center: Coord,
    target: Coord,
    loaded: std::collections::HashSet<Coord>,
    queue: Vec<Coord>,
}
impl View {
    pub fn new(server: &Server) -> Self {
        let [x, _, z] = server.options.spawn;
        let center = ((x.floor() as i32) >> 4, (z.floor() as i32) >> 4);
        let mut v = Self {
            center,
            target: center,
            loaded: [center].into(),
            queue: vec![],
        };
        v.plan(server);
        v
    }
    fn plan(&mut self, server: &Server) {
        if server.terrain.is_none() && !server.changes.active() {
            self.queue.clear();
            return;
        }
        self.queue.clear();
        let (x, z) = self.center;
        let r = i32::from(server.options.view_distance);
        for a in x - r..=x + r {
            for b in z - r..=z + r {
                if !self.loaded.contains(&(a, b))
                    && (server
                        .terrain
                        .as_ref()
                        .is_some_and(|map| map.intersects(a, b))
                        || server.changes.intersects((a, b)))
                {
                    self.queue.push((a, b))
                }
            }
        }
        self.queue
            .sort_unstable_by_key(|&(a, b)| -((a - x).pow(2) + (b - z).pow(2)));
    }
    pub fn refresh(&mut self, c: Coord, server: &Server) {
        let r = i32::from(server.options.view_distance);
        if (c.0 - self.center.0).abs() <= r
            && (c.1 - self.center.1).abs() <= r
            && !self.queue.contains(&c)
        {
            self.queue.push(c)
        }
    }
    pub fn resync(&mut self, server: &Server) {
        self.plan(server);
        self.queue.extend(self.loaded.iter().copied())
    }
    pub fn observe(&mut self, p: u32, packet: &[u8]) {
        let (a, b, _) = movement(p);
        if packet[0] != a && packet[0] != b {
            return;
        }
        let offset = if p < 47 { 25 } else { 17 };
        if packet.len() < offset + 8 {
            return;
        }
        let axis = |i: usize| f64::from_be_bytes(packet[i..i + 8].try_into().unwrap());
        let (x, z) = (axis(1), axis(offset));
        if x.abs() <= 30_000_000. && z.abs() <= 30_000_000. {
            self.target = ((x.floor() as i32) >> 4, (z.floor() as i32) >> 4)
        }
    }
    pub fn pending(&self) -> bool {
        self.target != self.center || !self.queue.is_empty()
    }
    pub async fn step(
        &mut self,
        s: &mut (impl AsyncWriteExt + Unpin),
        p: u32,
        server: &Server,
    ) -> io::Result<()> {
        let [_, _, _, _, _, _, _, packet, center, _] = display::ids(p);
        if self.target != self.center {
            self.center = self.target;
            let (x, z) = self.center;
            if center != 255 {
                send(s, center, &[var(x as u32), var(z as u32)].concat()).await?
            }
            let r = server.options.view_distance as i32;
            let old: Vec<_> = self
                .loaded
                .iter()
                .copied()
                .filter(|&(a, b)| (a - x).abs() > r || (b - z).abs() > r)
                .collect();
            for (a, b) in old {
                self.loaded.remove(&(a, b));
                let mut body = if p >= 764 {
                    [b.to_be_bytes(), a.to_be_bytes()].concat()
                } else {
                    [a.to_be_bytes(), b.to_be_bytes()].concat()
                };
                if p < 47 {
                    body.extend([1, 0, 0, 0, 0, 0, 0, 0, 8, 120, 156, 3, 0, 0, 0, 0, 1]);
                    send(s, packet, &body).await?
                } else if p == 47 {
                    body.extend([1, 0, 0, 0]);
                    send(s, packet, &body).await?
                } else {
                    send(s, movement(p).2, &body).await?
                }
            }
            let pending = std::mem::take(&mut self.queue);
            self.plan(server);
            for c in pending {
                if self.loaded.contains(&c) {
                    self.refresh(c, server)
                }
            }
        }
        if let Some((x, z)) = self.queue.pop() {
            chunk(s, p, server, x, z, packet).await?;
            self.loaded.insert((x, z));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn states_across_releases() {
        let states = [
            "minecraft:oak_log[axis=x]",
            "oak_log",
            "oak_log[axis=z]",
            "minecraft:diamond_block",
            "minecraft:unknown",
        ]
        .map(|s| State::parse(s).unwrap());
        let tables = resolve(&states, "stone").unwrap();
        assert_eq!(tables[&47].ids, [276, 272, 280, 912, 16]);
        assert_eq!(&tables[&393].ids[..3], &[72, 73, 74]);
        assert_eq!(&tables[&778].ids[..3], &[139, 140, 141]);
        assert_eq!(tables[&778].bits, 16);
        assert!(next_key(&mut [-128].iter()).is_err());
        assert!(next_key(&mut [-1, -1, -1, -1, 8].iter()).is_err());
        assert_eq!(next_key(&mut [-127, -128, 1].iter()).unwrap(), 16385);
    }
    #[test]
    fn section_round_trip() {
        for (p, bits) in [(340, 13), (393, 14), (735, 15), (766, 15), (778, 16)] {
            for n in [17, 128, 256, 257, 4096] {
                let cells: Vec<_> = (0..4096).map(|i| i % n).collect();
                let pal = Palette {
                    bits,
                    ids: vec![],
                    air: vec![0],
                    fluids: vec![],
                };
                let mut data = vec![];
                section(p, &cells, &pal, &mut data);
                let mut bytes = data.into_iter().skip(if p >= 775 {
                    4
                } else if p >= 477 {
                    2
                } else {
                    0
                });
                let width = bytes.next().unwrap() as usize;
                fn read(it: &mut impl Iterator<Item = u8>) -> usize {
                    let mut v = 0;
                    for i in 0..5 {
                        let b = it.next().unwrap();
                        v |= ((b & 127) as usize) << (7 * i);
                        if b < 128 {
                            break;
                        }
                    }
                    v
                }
                if n <= 256 {
                    assert_eq!(read(&mut bytes), n as usize);
                    for i in 0..n {
                        assert_eq!(read(&mut bytes), i as usize)
                    }
                } else if p < 393 {
                    assert_eq!(read(&mut bytes), 0)
                }
                if p < 770 {
                    read(&mut bytes);
                }
                let mut acc = 0u128;
                let mut left = 0;
                for cell in cells {
                    if left < width {
                        if p >= 735 {
                            left = 0;
                            acc = 0
                        }
                        let word =
                            u64::from_be_bytes(std::array::from_fn(|_| bytes.next().unwrap()));
                        acc |= (word as u128) << left;
                        left += 64;
                    }
                    assert_eq!(acc & ((1 << width) - 1), cell as u128);
                    left -= width;
                    acc >>= width;
                }
            }
        }
    }
}

fn sponge(raw: &[u8]) -> io::Result<formats::Map> {
    let root: Root =
        fastnbt::from_bytes(raw).map_err(|e| io::Error::new(ErrorKind::InvalidData, e))?;

    let v = match root {
        Root::Wrapped { schematic } => schematic,
        Root::Direct(v) => v,
    };
    let size = [v.width as usize, v.height as usize, v.length as usize];
    let total = size
        .iter()
        .try_fold(1usize, |n, x| n.checked_mul(*x))
        .ok_or_else(invalid)?;
    let blocks = match v.blocks {
        Some(b) => b,
        None => Blocks {
            palette: v.palette,
            block_entities: v.block_entities,
            data: v.block_data.ok_or_else(invalid)?,
        },
    };
    if total > blocks.data.len() {
        return Err(invalid());
    }
    let mut keys = HashMap::new();
    let mut states = Vec::new();
    for (name, key) in blocks.palette {
        let i = u16::try_from(states.len()).map_err(|_| invalid())?;
        if keys.insert(key, i).is_some() {
            return Err(invalid());
        }
        states.push(name);
    }
    let mut data = blocks.data.iter();
    let mut cells = Vec::with_capacity(total);
    for _ in 0..total {
        cells.push(*keys.get(&next_key(&mut data)?).ok_or_else(invalid)?)
    }
    if data.next().is_some() {
        return Err(invalid());
    }
    drop(blocks.data);
    Ok(formats::Map {
        size,
        cells,
        palette: states,
        entities: blocks.block_entities,
    })
}
