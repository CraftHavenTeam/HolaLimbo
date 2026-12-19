use super::*;
use std::{collections::HashMap, sync::OnceLock};
type Names = HashMap<String, u32>;
type Registry = (u32, Names, Names);
fn registry(p: u32) -> &'static Registry {
    static TABLES: [OnceLock<Registry>; 779] = [const { OnceLock::new() }; 779];
    TABLES[p as usize].get_or_init(|| {
        let mut input = &include_bytes!("items.bin")[..];
        loop {
            let id = u16::from_be_bytes(input[..2].try_into().unwrap()) as u32;
            let n = u32::from_be_bytes(input[2..6].try_into().unwrap()) as usize;
            if id == p {
                return serde_json::from_reader(flate2::read::GzDecoder::new(&input[6..6 + n]))
                    .unwrap();
            }
            input = &input[n + 6..];
        }
    })
}
pub fn lookup(p: u32, name: &str, block: bool) -> io::Result<u32> {
    if let Ok(id) = name.parse() {
        return Ok(id);
    }
    let (_, items, blocks) = registry(p);
    let table = if block { blocks } else { items };
    table
        .get(name.strip_prefix("minecraft:").unwrap_or(name))
        .copied()
        .ok_or_else(invalid)
}
pub type Maps = std::collections::BTreeMap<String, Vec<u8>>;
pub fn load(opts: &plugins::Options) -> io::Result<Maps> {
    use std::io::Read;
    let mut maps = Maps::new();
    for (name, path) in &opts.maps {
        let mut data = vec![];
        std::fs::File::open(path)?
            .take(16385)
            .read_to_end(&mut data)?;
        if data.len() != 16384 {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                format!("{path} must contain 128x128 map colors"),
            ));
        }
        maps.insert(name.clone(), data);
    }
    Ok(maps)
}
fn map_item(p: u32, id: u32, index: i16) -> io::Result<Vec<u8>> {
    let item = lookup(p, "filled_map", false)?;
    let mut b = actions::slot(p, index, item, 1, None)?;
    if p < 393 {
        b[6..8].copy_from_slice(&(id as u16).to_be_bytes())
    } else if p < 766 {
        b.pop();
        b.push(10);
        if p < 764 {
            b.extend([0, 0])
        }
        b.extend([3, 0, 3, b'm', b'a', b'p']);
        b.extend(id.to_be_bytes());
        b.push(0);
    } else {
        b.truncate(b.len() - 2);
        b.extend([1, 0]);
        b.extend(var(registry(p).0));
        b.extend(var(id));
    }
    Ok(b)
}
pub async fn send_map(
    s: &mut (impl AsyncWriteExt + Unpin),
    player: &Player<'_>,
    value: &str,
) -> io::Result<()> {
    let p = player.v.protocol;
    let mut args = value.split_whitespace();
    let Some((id, (_, pixels))) = args.next().and_then(|key| {
        player
            .server
            .maps
            .iter()
            .enumerate()
            .find(|(_, (name, _))| name.as_str() == key)
    }) else {
        return Ok(());
    };
    let index = args.next().unwrap_or("36");
    let ids = action_ids::ids(p);
    if let Ok(slot @ 0..=45) = index.parse::<i16>() {
        send(s, ids[5], &map_item(p, id as u32, slot)?).await?;
    }
    if p < 47 {
        for x in 0..128 {
            let mut b = var(id as u32);
            b.extend([0, 131, 0, x as u8, 0]);
            b.extend(pixels.iter().skip(x).step_by(128));
            send(s, ids[6], &b).await?
        }
        return Ok(());
    }
    player
        .server
        .prepared(s, cache::Key::Map(p, id), ids[6], || {
            let mut b = var(id as u32);
            b.push(0);
            if (107..755).contains(&p) {
                b.push(0)
            }
            if p >= 477 {
                b.push(1)
            }
            b.extend([0, 128, 128, 0, 0]);
            b.extend(var(16384));
            b.extend(pixels);
            Ok(b)
        })
        .await
}
#[test]
fn all_items() {
    for p in 4..=778 {
        if Version::find(p).is_some() {
            assert!(map_item(p, 5, 36).unwrap().len() > 4);
            assert!(lookup(p, "stone", true).is_ok());
        }
    }
}
