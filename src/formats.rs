use super::*;
use fastnbt::{ByteArray, IntArray, Value};
use std::collections::HashMap;
type Fields = HashMap<String, Value>;
pub struct Map {
    pub size: [usize; 3],
    pub palette: Vec<String>,
    pub cells: Vec<u16>,
    pub entities: Vec<Fields>,
}
#[derive(Deserialize)]
struct Structure {
    size: [usize; 3],
    #[serde(default)]
    palette: Vec<Entry>,
    #[serde(default)]
    palettes: Vec<Vec<Entry>>,
    blocks: Vec<Block>,
}
#[derive(Deserialize)]
struct Block {
    pos: [i32; 3],
    state: usize,
    nbt: Option<Fields>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Entry {
    name: String,
    #[serde(default)]
    properties: std::collections::BTreeMap<String, String>,
}
fn entity(mut nbt: Fields, pos: [i32; 3]) -> Fields {
    if let Some(id) = nbt.remove("id") {
        nbt.insert("Id".into(), id);
    }
    nbt.insert("Pos".into(), Value::IntArray(IntArray::new(pos.to_vec())));
    nbt
}
fn total(size: [usize; 3], limit: usize) -> io::Result<usize> {
    let n = size
        .into_iter()
        .try_fold(1usize, usize::checked_mul)
        .ok_or_else(invalid)?;
    if n == 0 || n > limit || size[1] > 384 || size.iter().any(|&n| n > 65535) {
        return Err(invalid());
    }
    Ok(n)
}
pub fn structure(raw: &[u8], limit: usize) -> io::Result<Map> {
    let s: Structure = fastnbt::from_bytes(raw).map_err(|_| invalid())?;
    let n = total(s.size, limit)?;
    let palette = if s.palette.is_empty() {
        s.palettes.into_iter().next().ok_or_else(invalid)?
    } else {
        s.palette
    };
    if palette.len() > 65535 {
        return Err(invalid());
    }
    let mut map = Map {
        size: s.size,
        cells: vec![0; n],
        palette: vec!["air".into()],
        entities: vec![],
    };
    for entry in palette {
        let mut name = entry.name;
        if !entry.properties.is_empty() {
            name.push('[');
            for (k, v) in entry.properties {
                name.push_str(&format!("{k}={v},"))
            }
            name.pop();
            name.push(']');
        }
        map.palette.push(name);
    }
    for block in s.blocks {
        if block.state >= map.palette.len() - 1
            || block
                .pos
                .iter()
                .zip(s.size)
                .any(|(&i, len)| i as usize >= len)
        {
            return Err(invalid());
        }
        let [x, y, z] = block.pos.map(|i| i as usize);
        map.cells[(y * s.size[2] + z) * s.size[0] + x] = block.state as u16 + 1;
        if let Some(nbt) = block.nbt {
            map.entities.push(entity(nbt, block.pos))
        }
    }
    Ok(map)
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Classic {
    width: u16,
    height: u16,
    length: u16,
    blocks: ByteArray,
    data: ByteArray,
    add_blocks: Option<ByteArray>,
    #[serde(default)]
    tile_entities: Vec<Fields>,
}
pub fn classic(raw: &[u8], limit: usize) -> io::Result<Map> {
    let s: Classic = fastnbt::from_bytes(raw).map_err(|_| invalid())?;
    let size = [s.width as usize, s.height as usize, s.length as usize];
    let n = total(size, limit)?;
    if s.blocks.len() != n
        || s.data.len() != n
        || s.add_blocks
            .as_ref()
            .is_some_and(|v| v.len() != n.div_ceil(2))
    {
        return Err(invalid());
    }
    let mut map = Map {
        size,
        cells: Vec::with_capacity(n),
        palette: vec![],
        entities: vec![],
    };
    let mut names = HashMap::new();
    for line in include_str!("legacy.txt").lines() {
        let (id, name) = line.split_once(' ').unwrap();
        names.insert(id.parse::<u16>().unwrap(), name);
    }
    let mut indices = HashMap::new();
    for i in 0..n {
        let high = s
            .add_blocks
            .as_ref()
            .map_or(0, |b| (b[i / 2] as u8 >> (4 * (i % 2))) & 15);
        let block = (u16::from(high) << 8) | u16::from(s.blocks[i] as u8);
        let key = block << 4 | ((s.data[i] as u16) & 15);
        let index = *indices.entry(key).or_insert_with(|| {
            let name = names
                .get(&key)
                .or_else(|| names.get(&(block << 4)))
                .copied()
                .unwrap_or("holalimbo:unknown");
            map.palette.push(name.to_owned());
            (map.palette.len() - 1) as u16
        });
        map.cells.push(index)
    }
    for fields in s.tile_entities {
        let mut pos = [0; 3];
        for (i, k) in ["x", "y", "z"].iter().enumerate() {
            let Some(Value::Int(v)) = fields.get(*k) else {
                return Err(invalid());
            };
            pos[i] = *v
        }
        map.entities.push(entity(fields, pos))
    }
    Ok(map)
}
