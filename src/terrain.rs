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
    block_data: Option<ByteArray>,
    blocks: Option<Blocks>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Blocks {
    palette: HashMap<String, u32>,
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

pub struct Schematic(Vec<u8>);
pub fn load(path: &str) -> io::Result<Option<Schematic>> {
    if path.is_empty() {
        return Ok(None);
    }
    let mut raw = Vec::new();
    GzDecoder::new(std::fs::File::open(path)?)
        .take(4194305)
        .read_to_end(&mut raw)?;
    if raw.len() > 4194304 {
        return Err(invalid());
    }
    let root: Root =
        fastnbt::from_bytes(&raw).map_err(|e| io::Error::new(ErrorKind::InvalidData, e))?;
    let v = match root {
        Root::Wrapped { schematic } => schematic,
        Root::Direct(v) => v,
    };
    let (w, h, l) = (v.width as usize, v.height as usize, v.length as usize);
    if !(1..=16).contains(&w) || !(1..=16).contains(&l) || !(1..=256).contains(&h) {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "Schematic must fit in 16x256x16",
        ));
    }
    let blocks = match v.blocks {
        Some(b) => b,
        None => Blocks {
            palette: v.palette,
            data: v.block_data.ok_or_else(invalid)?,
        },
    };
    let mut map = HashMap::new();
    for (name, key) in blocks.palette {
        let id = match name.as_str() {
            "minecraft:air" => 0,
            "minecraft:stone" => 1,
            "minecraft:granite" => 2,
            "minecraft:dirt" => 3,
            "minecraft:cobblestone" => 4,
            "minecraft:oak_planks" => 5,
            "minecraft:glass" => 6,
            _ => {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    format!("Unsupported block {name}"),
                ))
            }
        };
        if key >= 128 || map.insert(key as u8, id).is_some() {
            return Err(invalid());
        }
    }
    if blocks.data.len() != w * h * l {
        return Err(invalid());
    }
    let mut cells = vec![0; 65536];
    for (i, &b) in blocks.data.iter().enumerate() {
        let index = i / (w * l) * 256 + (i / w % l) * 16 + i % w;
        cells[index] = *map.get(&(b as u8)).ok_or_else(invalid)?;
    }
    Ok(Some(Schematic(cells)))
}

fn palette(p: u32) -> [u32; 7] {
    if p < 393 {
        return [0, 16, 17, 48, 64, 80, 320];
    }
    let glass = match p {
        ..=578 => 230,
        735..=754 => 231,
        755..=758 => 262,
        759..=760 => 460,
        761 => 468,
        762 => 515,
        763..=767 => 519,
        777.. => 661,
        _ => 562,
    };
    [0, 1, 2, 10, 14, 15, glass]
}
fn section(p: u32, cells: &[u8], buf: &mut Vec<u8>) {
    let count = cells.iter().filter(|&&b| b != 0).count() as u16;
    if p >= 477 {
        buf.extend(count.to_be_bytes())
    }
    if p >= 757 && count == 0 {
        buf.extend([0, 0]);
        if p < 770 {
            buf.push(0)
        }
    } else {
        buf.extend([4, 7]);
        for id in palette(p) {
            buf.extend(var(id))
        }
        if p < 770 {
            buf.extend(var(256))
        }
        for group in cells.chunks_exact(16) {
            let word = group
                .iter()
                .rev()
                .fold(0u64, |a, &b| (a << 4) | u64::from(b));
            buf.extend(word.to_be_bytes());
        }
    }
    if p >= 757 {
        buf.extend([0, 0]);
        if p < 770 {
            buf.push(0)
        }
    }
    if p < 477 {
        buf.extend([0; 2048]);
        buf.extend([255; 2048])
    }
}
pub async fn send_chunk(s: &mut TcpStream, p: u32, server: &Server) -> io::Result<()> {
    let [_, _, _, _, _, _, _, packet, center, _] = display::ids(p);
    if packet == 255 {
        return Ok(());
    }
    let [x, _, z] = server.options.spawn;
    let (cx, cz) = ((x.floor() as i32) >> 4, (z.floor() as i32) >> 4);
    if center != 255 {
        send(s, center, &[var(cx as u32), var(cz as u32)].concat()).await?
    }
    let mut b = cx.to_be_bytes().to_vec();
    b.extend(cz.to_be_bytes());
    let mut data = vec![];
    let empty = [0u8; 4096];
    let cells = |i: usize| -> &[u8] {
        server
            .terrain
            .as_ref()
            .map_or(&empty[..], |t| &t.0[i * 4096..(i + 1) * 4096])
    };
    let mut mask = 1u32;
    if let Some(t) = &server.terrain {
        for (i, row) in t.0.chunks_exact(4096).enumerate() {
            if row.iter().any(|&c| c != 0) {
                mask |= 1 << i
            }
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
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        for i in 0..16 {
            if mask & (1 << i) != 0 {
                encoder.write_all(
                    &cells(i)
                        .iter()
                        .map(|&c| (palette(p)[c as usize] >> 4) as u8)
                        .collect::<Vec<_>>(),
                )?
            }
        }
        encoder.write_all(&vec![0; mask.count_ones() as usize * 4096])?;
        encoder.write_all(&vec![255; mask.count_ones() as usize * 2048])?;
        encoder.write_all(&[1; 256])?;
        let compressed = encoder.finish()?;
        b.extend((compressed.len() as i32).to_be_bytes());
        b.extend(compressed);
        return send(s, packet, &b).await;
    }
    if p >= 770 {
        b.push(0)
    } else if p >= 764 {
        b.extend([10, 0])
    } else if p >= 477 {
        b.extend([10, 0, 0, 0])
    }
    if (573..751).contains(&p) {
        for _ in 0..1024 {
            b.extend(1i32.to_be_bytes())
        }
    }
    if (751..757).contains(&p) {
        b.extend(var(1024));
        b.extend([0; 1024])
    }
    if p == 47 {
        for i in 0..16 {
            if mask & (1 << i) != 0 {
                for &c in cells(i) {
                    data.extend((palette(p)[c as usize] as u16).to_le_bytes())
                }
            }
        }
        data.resize(data.len() + mask.count_ones() as usize * 2048, 0);
        data.resize(data.len() + mask.count_ones() as usize * 2048, 255);
    } else {
        let (start, end) = if p >= 766 { (-4, 20) } else { (0, 16) };
        for i in start..end {
            if p < 757 && mask & (1 << i) == 0 {
                continue;
            }
            section(
                p,
                if (0..16).contains(&i) {
                    cells(i as usize)
                } else {
                    &empty
                },
                &mut data,
            );
        }
    }
    if p < 393 {
        data.extend([1; 256])
    } else if p < 573 {
        for _ in 0..256 {
            data.extend(1i32.to_be_bytes())
        }
    }
    b.extend(var(data.len() as u32));
    b.extend(data);
    if p >= 110 {
        b.push(0)
    }
    if p >= 757 {
        if p < 763 {
            b.push(1)
        }
        let sky = if p >= 766 { 26 } else { 18 };
        b.push(1);
        b.extend(((1u64 << sky) - 1).to_be_bytes());
        b.extend([0, 0, 0, sky]);
        for _ in 0..sky {
            b.extend(var(2048));
            b.extend([255; 2048])
        }
        b.push(0);
    }
    send(s, packet, &b).await
}
