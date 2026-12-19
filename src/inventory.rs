use super::*;
pub type Containers = std::collections::HashMap<[i32; 3], Vec<Stack>>;
pub fn containers(
    entries: &[std::collections::HashMap<String, Tag>],
    origin: [i32; 3],
    size: [usize; 3],
) -> io::Result<Containers> {
    let mut result = Containers::new();
    for entry in entries {
        let Some(Tag::String(kind)) = entry.get("Id") else {
            continue;
        };
        if !matches!(
            kind.as_str(),
            "minecraft:chest"
                | "minecraft:trapped_chest"
                | "minecraft:barrel"
                | "minecraft:shulker_box"
                | "minecraft:hopper"
                | "minecraft:dispenser"
                | "minecraft:dropper"
                | "minecraft:furnace"
                | "Chest"
                | "Furnace"
                | "Hopper"
        ) {
            continue;
        }
        let Some(Tag::IntArray(coords)) = entry.get("Pos") else {
            return Err(invalid());
        };
        if coords.len() != 3 || (0..3).any(|i| coords[i] as usize >= size[i]) {
            return Err(invalid());
        }
        let pos = std::array::from_fn(|i| origin[i] + coords[i]);
        let data = match entry.get("Data") {
            Some(Tag::Compound(data)) => data,
            _ => entry,
        };
        let mut stacks = vec![];
        if let Some(Tag::List(list)) = data.get("Items") {
            for item in list.iter().take(27) {
                let Tag::Compound(item) = item else { continue };
                let Some(Tag::String(id)) = item.get("id") else {
                    continue;
                };
                let Some(Tag::Byte(index @ 0..=26)) = item.get("Slot") else {
                    continue;
                };
                let count = match item.get("count").or_else(|| item.get("Count")) {
                    Some(Tag::Byte(n)) => i32::from(*n),
                    Some(Tag::Int(n)) => *n,
                    _ => 1,
                };
                if !(1..=127).contains(&count) {
                    continue;
                }
                stacks.push(Stack {
                    slot: 9 + i16::from(*index),
                    item: id.clone(),
                    count: count as u8,
                    name: None,
                    lore: vec![],
                    glint: None,
                    damage: None,
                });
            }
        }
        result.insert(pos, stacks);
    }
    Ok(result)
}
pub async fn preview(
    s: &mut (impl AsyncWriteExt + Unpin),
    player: &Player<'_>,
    value: &str,
) -> io::Result<()> {
    let coords = value
        .split_whitespace()
        .map(str::parse::<i32>)
        .collect::<Result<Vec<_>, _>>();
    let Ok(coords) = coords else { return Ok(()) };
    let Ok(point) = <[i32; 3]>::try_from(coords) else {
        return Ok(());
    };
    let Some(stacks) = player
        .server
        .terrain
        .as_ref()
        .and_then(|world| world.containers.get(&point))
    else {
        return Ok(());
    };
    if player
        .server
        .changes
        .snapshot(changes::coord(point))
        .is_some_and(|c| c.blocks.contains_key(&point))
    {
        return Ok(());
    }
    let p = player.v.protocol;
    let mut batch = vec![];
    for index in 9..36 {
        let slot = stacks
            .iter()
            .find(|s| s.slot == index)
            .and_then(|s| s.body(p).ok());
        let data = if let Some(data) = slot {
            data
        } else {
            actions::slot(p, index, 0, 0, None)?
        };
        batch.extend(frame_bytes(action_ids::ids(p)[5], &data)?);
    }
    timeout(Duration::from_secs(5), s.write_all(&batch)).await?
}

use fastnbt::Value as Tag;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, serde::Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stack {
    slot: i16,
    item: String,
    count: u8,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    lore: Vec<String>,
    #[serde(default)]
    damage: Option<u16>,
    #[serde(default)]
    glint: Option<bool>,
}
impl Stack {
    fn check(&self) -> io::Result<()> {
        if !(0..=45).contains(&self.slot)
            || self.count > 127
            || self.item.len() > 128
            || self.item.is_empty()
            || self.item.parse::<u32>().is_ok()
            || self.name.as_ref().is_some_and(|s| s.len() > 256)
            || self.lore.len() > 8
            || self.lore.iter().any(|s| s.len() > 256)
        {
            return Err(invalid());
        }
        Ok(())
    }
    fn body(&self, p: u32) -> io::Result<Vec<u8>> {
        self.check()?;
        let id = if self.count == 0 {
            0
        } else {
            items::lookup(p, &self.item, false)?
        };
        let mut b = actions::slot(p, self.slot, id, self.count, None)?;
        if self.count == 0 {
            return Ok(b);
        }
        if p >= 766 {
            let [name, damage, lore, glint] = component_ids(p);
            b.truncate(b.len() - 2);
            b.extend([
                u8::from(self.name.is_some())
                    + u8::from(self.damage.is_some())
                    + u8::from(!self.lore.is_empty())
                    + u8::from(self.glint.is_some()),
                0,
            ]);
            if let Some(text) = &self.name {
                b.push(name);
                b.extend(display::component(p, text))
            }
            if let Some(n) = self.damage {
                b.push(damage);
                b.extend(var(n.into()))
            }
            if !self.lore.is_empty() {
                b.extend([lore, self.lore.len() as u8]);
                for line in &self.lore {
                    b.extend(display::component(p, line))
                }
            }
            if let Some(value) = self.glint {
                b.extend([glint, value as u8])
            }
        } else {
            let mut root = std::collections::HashMap::<String, Tag>::new();
            let mut display = std::collections::HashMap::new();
            let label = |s: &str, modern: bool| {
                Tag::String(if modern {
                    json!({"text":s}).to_string()
                } else {
                    s.into()
                })
            };
            if let Some(name) = &self.name {
                display.insert("Name".into(), label(name, p >= 393));
            }
            if !self.lore.is_empty() {
                display.insert(
                    "Lore".into(),
                    Tag::List(self.lore.iter().map(|s| label(s, p >= 477)).collect()),
                );
            }
            if !display.is_empty() {
                root.insert("display".into(), Tag::Compound(display));
            }
            if let Some(damage) = self.damage {
                if p < 393 {
                    b[6..8].copy_from_slice(&damage.to_be_bytes())
                } else {
                    root.insert("Damage".into(), Tag::Int(damage.into()));
                }
            }
            if !root.is_empty() {
                let nbt = fastnbt::to_bytes(&root).map_err(|_| invalid())?;
                if p < 47 {
                    use std::io::Write;
                    let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
                    z.write_all(&nbt)?;
                    let data = z.finish()?;
                    b.truncate(b.len() - 2);
                    b.extend((data.len() as u16).to_be_bytes());
                    b.extend(data)
                } else {
                    b.pop();
                    if p >= 764 {
                        b.push(10);
                        b.extend(&nbt[3..])
                    } else {
                        b.extend(nbt)
                    }
                }
            }
        }
        Ok(b)
    }
}

type Slots = BTreeMap<i16, Stack>;
fn file(player: &Player<'_>) -> io::Result<PathBuf> {
    let id = player.id.replace('-', "");
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    Ok(PathBuf::from(&player.server.options.inventory_directory)
        .join(format!("{}.json", id.to_ascii_lowercase())))
}
fn read(path: &std::path::Path) -> io::Result<Slots> {
    use std::io::Read;
    match std::fs::File::open(path) {
        Ok(f) => {
            let slots: Slots = serde_json::from_reader(f.take(262145))?;
            if slots.len() > 46
                || slots
                    .iter()
                    .any(|(i, s)| s.slot != *i || s.check().is_err())
            {
                return Err(invalid());
            }
            Ok(slots)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Slots::new()),
        Err(e) => Err(e),
    }
}
pub async fn restore(s: &mut (impl AsyncWriteExt + Unpin), player: &Player<'_>) -> io::Result<()> {
    if player.server.options.inventory_directory.is_empty() {
        return Ok(());
    }
    let path = file(player)?;
    let slots = tokio::task::spawn_blocking(move || read(&path)).await??;
    let p = player.v.protocol;
    for stack in slots.values() {
        if let Ok(b) = stack.body(p) {
            send(s, action_ids::ids(p)[5], &b).await?
        }
    }
    Ok(())
}
pub async fn give(
    s: &mut (impl AsyncWriteExt + Unpin),
    player: &Player<'_>,
    value: &str,
) -> io::Result<()> {
    let Ok(stack) = serde_json::from_str::<Stack>(value) else {
        return Ok(());
    };
    let p = player.v.protocol;
    let Ok(b) = stack.body(p) else { return Ok(()) };
    if !player.server.options.inventory_directory.is_empty() {
        let path = file(player)?;
        tokio::task::spawn_blocking(move || -> io::Result<()> {
            // Serialize updates to the same UUID without blocking the network workers.
            static LOCKS: [std::sync::Mutex<()>; 64] = [const { std::sync::Mutex::new(()) }; 64];
            let stripe = path.file_name().unwrap().as_encoded_bytes()[0] as usize % 64;
            let _lock = LOCKS[stripe].lock().unwrap();
            let mut slots = read(&path)?;
            if stack.count == 0 {
                slots.remove(&stack.slot);
            } else {
                slots.insert(stack.slot, stack);
            }
            let bytes = serde_json::to_vec(&slots)?;
            if bytes.len() > 262144 {
                return Err(invalid());
            }
            let temp = path.with_extension("tmp");
            std::fs::write(&temp, bytes)?;
            std::fs::rename(temp, path)
        })
        .await??;
    }
    send(s, action_ids::ids(p)[5], &b).await
}

fn component_ids(p: u32) -> [u8; 4] {
    match p {
        766 | 767 => [5, 3, 7, 18],
        768 | 769 => [5, 3, 8, 19],
        770..=773 => [5, 3, 8, 18],
        _ => [6, 3, 11, 21],
    }
}
#[test]
fn named_stack() {
    let stack:Stack=serde_json::from_value(json!({"slot":36,"item":"stone","count":1,"name":"Hola","damage":1,"lore":["Hello"],"glint":true})).unwrap();
    for p in [47, 393, 404, 765, 766, 769, 774, 778] {
        let body = stack.body(p).unwrap();
        assert!(body.windows(4).any(|w| w == b"Hola"));
    }
}
