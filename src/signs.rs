use super::*;
use fastnbt::Value as Tag;
use std::collections::HashMap;
type Fields = HashMap<String, Tag>;
pub type Index = HashMap<(i32, i32), Vec<Sign>>;
#[derive(Clone)]
pub struct Sign {
    pub pos: [i32; 3],
    hanging: bool,
    front: [String; 4],
    back: [String; 4],
}

fn literal(value: &serde_json::Value, out: &mut String) {
    match value {
        serde_json::Value::String(s) => out.push_str(s),
        serde_json::Value::Object(map) => {
            if let Some(text) = map.get("text") {
                literal(text, out)
            }
            if let Some(extra) = map.get("extra") {
                literal(extra, out)
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                literal(item, out)
            }
        }
        _ => {}
    }
}
fn line(tag: &Tag) -> String {
    let mut out = String::new();
    if let Tag::String(s) = tag {
        if let Ok(
            v @ (serde_json::Value::String(_)
            | serde_json::Value::Array(_)
            | serde_json::Value::Object(_)),
        ) = serde_json::from_str(s)
        {
            literal(&v, &mut out)
        } else {
            out.push_str(s)
        }
    } else if let Ok(v) = serde_json::to_value(tag) {
        literal(&v, &mut out)
    }
    out.chars().filter(|c| !c.is_control()).take(384).collect()
}
fn side(data: &Fields, key: &str) -> [String; 4] {
    let messages = match data.get(key) {
        Some(Tag::Compound(side)) => match side.get("messages") {
            Some(Tag::List(items)) => Some(items),
            _ => None,
        },
        _ => None,
    };
    std::array::from_fn(|i| {
        messages
            .and_then(|v| v.get(i))
            .or_else(|| {
                if key == "front_text" {
                    data.get(&format!("Text{}", i + 1))
                } else {
                    None
                }
            })
            .map(line)
            .unwrap_or_default()
    })
}
pub fn index(
    entries: Vec<Fields>,
    origin: [i32; 3],
    size: [usize; 3],
    cells: &[u16],
    names: &[&str],
) -> io::Result<Index> {
    let mut result = Index::new();
    let mut seen = std::collections::HashSet::new();
    for fields in entries {
        let Some(Tag::String(id)) = fields.get("Id") else {
            continue;
        };
        let hanging = match id.as_str() {
            "minecraft:sign" | "Sign" => false,
            "minecraft:hanging_sign" => true,
            _ => continue,
        };
        let Some(Tag::IntArray(coords)) = fields.get("Pos") else {
            return Err(invalid());
        };
        if coords.len() != 3 || (0..3).any(|i| coords[i] as usize >= size[i]) {
            return Err(invalid());
        }
        let idx =
            (coords[1] as usize * size[2] + coords[2] as usize) * size[0] + coords[0] as usize;
        let name = names[cells[idx] as usize];
        if !(name == "sign" || name.ends_with("_sign")) || name.ends_with("hanging_sign") != hanging
        {
            continue;
        }
        let pos = std::array::from_fn(|i| origin[i] + coords[i]);
        if !seen.insert(pos) {
            return Err(invalid());
        }
        let data = match fields.get("Data") {
            Some(Tag::Compound(d)) => d,
            _ => &fields,
        };
        result
            .entry((pos[0] >> 4, pos[2] >> 4))
            .or_default()
            .push(Sign {
                pos,
                hanging,
                front: side(data, "front_text"),
                back: side(data, "back_text"),
            });
    }
    Ok(result)
}
fn component(text: &str, p: u32) -> String {
    if p < 47 {
        text.chars().take(15).collect()
    } else if p >= 770 {
        text.to_owned()
    } else {
        json!({"text":text}).to_string()
    }
}
fn face(lines: &[String; 4], p: u32) -> Tag {
    Tag::Compound(HashMap::from([
        (
            "messages".into(),
            Tag::List(lines.iter().map(|s| Tag::String(component(s, p))).collect()),
        ),
        ("color".into(), Tag::String("black".into())),
        ("has_glowing_text".into(), Tag::Byte(0)),
    ]))
}
fn encode(sign: &Sign, p: u32) -> io::Result<Vec<u8>> {
    let [x, y, z] = sign.pos;
    let mut data = Fields::new();
    let mut out = vec![];
    if p >= 757 {
        out.push((((x & 15) << 4) | (z & 15)) as u8);
        out.extend((y as i16).to_be_bytes());
        out.push(if sign.hanging { 8 } else { 7 });
    } else {
        data.insert(
            "id".into(),
            Tag::String(if p < 315 { "Sign" } else { "minecraft:sign" }.into()),
        );
        for (key, val) in ["x", "y", "z"].into_iter().zip(sign.pos) {
            data.insert(key.into(), Tag::Int(val));
        }
    }
    if p >= 763 {
        data.insert("front_text".into(), face(&sign.front, p));
        data.insert("back_text".into(), face(&sign.back, p));
    } else {
        for (i, s) in sign.front.iter().enumerate() {
            data.insert(format!("Text{}", i + 1), Tag::String(component(s, p)));
        }
    }
    let bytes = fastnbt::to_bytes(&data).map_err(|_| invalid())?;
    if p >= 764 {
        out.push(10);
        out.extend(&bytes[3..])
    } else {
        out.extend(bytes)
    }
    Ok(out)
}
pub fn append(out: &mut Vec<u8>, p: u32, signs: &[Sign]) -> io::Result<()> {
    let mut count = 0;
    let mut body = Vec::new();
    for sign in signs {
        if (sign.hanging && p < 763) || (p < 766 && !(0..256).contains(&sign.pos[1])) {
            continue;
        }
        let record = encode(sign, p)?;
        if body.len() + record.len() > 1_048_576 {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "Sign data exceeds 1 MiB in one chunk",
            ));
        }
        body.extend(record);
        count += 1;
    }
    out.extend(var(count));
    out.extend(body);
    Ok(())
}
pub async fn legacy(
    s: &mut (impl AsyncWriteExt + Unpin),
    p: u32,
    signs: &[Sign],
) -> io::Result<()> {
    if p >= 110 {
        return Ok(());
    }
    for sign in signs {
        let [x, y, z] = sign.pos;
        if sign.hanging || !(0..256).contains(&y) {
            continue;
        }
        let mut body = vec![];
        if p < 47 {
            body.extend(x.to_be_bytes());
            body.extend((y as i16).to_be_bytes());
            body.extend(z.to_be_bytes());
        } else {
            let packed =
                ((x as u64 & 0x3ffffff) << 38) | ((y as u64) << 26) | (z as u64 & 0x3ffffff);
            body.extend(packed.to_be_bytes());
        }
        for line in &sign.front {
            body.extend(string(&component(line, p)))
        }
        send(s, if p < 107 { 51 } else { 70 }, &body).await?;
    }
    Ok(())
}
