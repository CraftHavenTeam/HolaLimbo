use super::*;
use std::{collections::HashMap, sync::RwLock};
use tokio::sync::broadcast;
type Coord = (i32, i32);
type Point = [i32; 3];
#[derive(Default, Clone)]
pub struct Patch {
    pub version: u64,
    pub blocks: HashMap<Point, String>,
    light: HashMap<Point, [u8; 2]>,
    biomes: HashMap<Point, u8>,
}
#[derive(Default)]
struct State {
    chunks: HashMap<Coord, Arc<Patch>>,
    count: usize,
    seq: u64,
}
pub struct Changes {
    pub edited: std::sync::atomic::AtomicBool,
    state: RwLock<State>,
    pub updates: broadcast::Sender<Coord>,
}
impl Default for Changes {
    fn default() -> Self {
        Self {
            state: Default::default(),
            edited: Default::default(),
            updates: broadcast::channel(256).0,
        }
    }
}
pub fn coord([x, _, z]: Point) -> Coord {
    (x >> 4, z >> 4)
}
impl Changes {
    pub fn snapshot(&self, c: Coord) -> Option<Arc<Patch>> {
        self.state.read().unwrap().chunks.get(&c).cloned()
    }
    pub fn intersects(&self, c: Coord) -> bool {
        self.state.read().unwrap().chunks.contains_key(&c)
    }
    pub fn active(&self) -> bool {
        self.edited.load(std::sync::atomic::Ordering::Relaxed)
            && self.state.read().unwrap().count != 0
    }
    pub fn edit(&self, kind: &str, text: &str) -> io::Result<()> {
        let mut fields = text.split_whitespace();
        let mut number = || {
            fields
                .next()
                .and_then(|v| v.parse::<i32>().ok())
                .ok_or_else(invalid)
        };
        let mut point = [number()?, number()?, number()?];
        if point[0].unsigned_abs() > 30_000_000
            || point[2].unsigned_abs() > 30_000_000
            || !(-64..320).contains(&point[1])
        {
            return Err(invalid());
        }
        let c = coord(point);
        let args = fields.collect::<Vec<_>>();
        let mut state = self.state.write().unwrap();
        // Updates are visible to future joins even when there are no receivers.
        if kind == "reset_chunk" {
            if let Some(old) = state.chunks.remove(&c) {
                state.count -= old.blocks.len() + old.light.len() + old.biomes.len();
                drop(state);
                let _ = self.updates.send(c);
            }
            return Ok(());
        }
        let mut block = None;
        let mut light = None;
        let mut biome = None;
        match (kind, args.as_slice()) {
            ("set_block", [name])
                if name.len() <= 96 && name.bytes().any(|b| b.is_ascii_alphabetic()) =>
            {
                block = Some(name.to_string())
            }
            ("set_light", [sky, emitted]) => {
                let pair = [
                    sky.parse::<u8>().map_err(|_| invalid())?,
                    emitted.parse::<u8>().map_err(|_| invalid())?,
                ];
                if pair.iter().any(|&n| n > 15) {
                    return Err(invalid());
                }
                light = Some(pair)
            }
            ("set_biome", [id]) => {
                let id = id.parse::<u8>().map_err(|_| invalid())?;
                if id > 63 {
                    return Err(invalid());
                }
                point = point.map(|v| v & !3);
                biome = Some(id)
            }
            _ => return Err(invalid()),
        }
        let existing = state.chunks.get(&c);
        let (same, new) = if let Some(p) = existing {
            if let Some(b) = &block {
                (
                    p.blocks.get(&point) == Some(b),
                    !p.blocks.contains_key(&point),
                )
            } else if let Some(l) = &light {
                (
                    p.light.get(&point) == Some(l),
                    !p.light.contains_key(&point),
                )
            } else {
                (
                    p.biomes.get(&point) == biome.as_ref(),
                    !p.biomes.contains_key(&point),
                )
            }
        } else {
            (false, true)
        };
        if same {
            return Ok(());
        }
        if new && (state.count >= 65536 || (existing.is_none() && state.chunks.len() >= 4096)) {
            return Err(invalid());
        }
        self.edited
            .store(true, std::sync::atomic::Ordering::Relaxed);
        state.count += usize::from(new);
        state.seq += 1;
        let seq = state.seq;
        let p = Arc::make_mut(state.chunks.entry(c).or_default());
        p.version = seq;
        if let Some(b) = block {
            p.blocks.insert(point, b);
        }
        if let Some(l) = light {
            p.light.insert(point, l);
        }
        if let Some(id) = biome {
            p.biomes.insert(point, id);
        }
        drop(state);
        let _ = self.updates.send(c);
        Ok(())
    }
}
impl Patch {
    pub fn apply(
        &self,
        p: u32,
        start: i32,
        rows: &mut [u32],
        mask: &mut u32,
        opts: &plugins::Options,
    ) {
        for (&[x, y, z], name) in &self.blocks {
            let i = (y >> 4) - start;
            if i < 0 || i as usize >= rows.len() / 4096 {
                continue;
            }
            let idx = ((y - start * 16) * 256 + (z & 15) * 16 + (x & 15)) as usize;
            rows[idx] = items::lookup(p, name, true)
                .or_else(|_| items::lookup(p, &opts.missing_block, true))
                .unwrap_or(0);
            *mask |= 1 << i;
        }
        for &[_, y, _] in self.light.keys() {
            if (0..256).contains(&y) {
                *mask |= 1 << (y >> 4)
            }
        }
    }
    pub fn biome(&self, x: i32, y: i32, z: i32, base: u8) -> u8 {
        self.biomes
            .get(&[x & !3, y & !3, z & !3])
            .copied()
            .unwrap_or(base)
    }
    pub fn biomes(&self, p: u32, sy: i32, c: Coord, base: u8, out: &mut Vec<u8>) {
        let mut vals = [base; 64];
        if !self.biomes.is_empty() {
            for (i, v) in vals.iter_mut().enumerate() {
                let i = i as i32;
                *v = self.biome(
                    c.0 * 16 + 4 * (i & 3),
                    sy * 16 + 4 * (i >> 4),
                    c.1 * 16 + 4 * ((i >> 2) & 3),
                    base,
                )
            }
        }
        let mut palette = Vec::new();
        let indices = vals.map(|id| {
            if let Some(i) = palette.iter().position(|&v| v == id) {
                i
            } else {
                palette.push(id);
                palette.len() - 1
            }
        });
        if palette.len() == 1 {
            out.extend([0, palette[0]]);
            if p < 770 {
                out.push(0)
            }
            return;
        }
        let direct = palette.len() > 8;
        let bits = if direct {
            if p >= 759 {
                7
            } else {
                6
            }
        } else {
            (usize::BITS - (palette.len() - 1).leading_zeros()) as usize
        };
        out.push(bits as u8);
        if !direct {
            out.push(palette.len() as u8);
            out.extend(palette)
        }
        let per = 64 / bits;
        if p < 770 {
            out.push(64usize.div_ceil(per) as u8)
        }
        for i in (0..64).step_by(per) {
            let mut word = 0u64;
            for j in i..(i + per).min(64) {
                let id = if direct { vals[j] as usize } else { indices[j] };
                word |= (id as u64) << ((j - i) * bits)
            }
            out.extend(word.to_be_bytes())
        }
    }
    pub fn layer(&self, sy: i32, channel: usize, base: u8, out: &mut Vec<u8>) {
        let start = out.len();
        out.resize(start + 2048, base * 17);
        for (&[x, y, z], v) in &self.light {
            if y >> 4 != sy {
                continue;
            }
            let i = ((y & 15) * 256 + (z & 15) * 16 + (x & 15)) as usize;
            let cell = &mut out[start + i / 2];
            let shift = (i % 2) * 4;
            *cell = (*cell & !(15 << shift)) | (v[channel] << shift);
        }
    }
    pub fn lighting(
        &self,
        p: u32,
        start: i32,
        end: i32,
        opts: &plugins::Options,
        out: &mut Vec<u8>,
    ) {
        if (735..763).contains(&p) {
            out.push(1)
        }
        let count = end - start + 2;
        let levels = [
            if opts.dimension == "overworld" {
                opts.sky_light
            } else {
                0
            },
            opts.block_light,
        ];
        let all = (1u64 << count) - 1;
        let mut masks = levels.map(|level| if level == 0 { 0 } else { all });
        for &[_, y, _] in self.light.keys() {
            let i = (y >> 4) - start + 1;
            if i > 0 && i < count - 1 {
                if opts.dimension == "overworld" {
                    masks[0] |= 1 << i
                }
                masks[1] |= 1 << i
            }
        }
        for mask in [masks[0], masks[1], all ^ masks[0], all ^ masks[1]] {
            if p < 755 {
                out.extend(var(mask as u32))
            } else if mask == 0 {
                out.push(0)
            } else {
                out.push(1);
                out.extend(mask.to_be_bytes())
            }
        }
        for (channel, mask) in masks.into_iter().enumerate() {
            if p >= 755 {
                out.extend(var(mask.count_ones()))
            }
            for i in 0..count {
                if mask & (1 << i) != 0 {
                    out.extend(var(2048));
                    self.layer(start + i - 1, channel, levels[channel], out)
                }
            }
        }
    }
}
#[test]
fn immutable_partial_snapshot() {
    let changes = Changes::default();
    changes.edit("set_block", "-1 4 5 stone").unwrap();
    let old = changes.snapshot((-1, 0)).unwrap();
    changes.edit("set_light", "-1 4 5 3 9").unwrap();
    let mut layer = vec![];
    changes
        .snapshot((-1, 0))
        .unwrap()
        .layer(0, 1, 0, &mut layer);
    assert_eq!(layer[(4 * 256 + 5 * 16 + 15) / 2], 144);
    assert!(old.light.is_empty());
    changes.edit("reset_chunk", "-1 4 5").unwrap();
    assert!(!changes.active());
}
