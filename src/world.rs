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
const WORLD: &str = "minecraft:overworld";
fn dimension(p: u32) -> Compound {
    let mut d = Compound::default();
    for k in [
        "piglin_safe",
        "ultrawarm",
        "has_ceiling",
        "respawn_anchor_works",
        "shrunk",
    ] {
        d.field(1, k, [0])
    }
    for k in ["natural", "has_skylight", "bed_works", "has_raids"] {
        d.field(1, k, [1])
    }
    d.field(6, "coordinate_scale", 1f64.to_be_bytes());
    d.float("ambient_light", 1.);
    d.int("logical_height", 256);
    d.int("height", 256);
    d.int("min_y", 0);
    d.int("monster_spawn_block_light_limit", 0);
    d.int("monster_spawn_light_level", 0);
    d.string("effects", WORLD);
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
fn biome() -> Compound {
    let mut b = Compound::default();
    b.string("precipitation", "none");
    b.field(1, "has_precipitation", [0]);
    b.string("category", "plains");
    for (name, f) in [
        ("depth", 0.1),
        ("temperature", 0.8),
        ("scale", 0.1),
        ("downfall", 0.),
    ] {
        b.float(name, f)
    }
    let mut effects = Compound::default();
    for (k, c) in [
        ("sky_color", 0x83c8ff),
        ("fog_color", 0xc7edff),
        ("water_color", 0x375eff),
        ("water_fog_color", 0x07143e),
    ] {
        effects.int(k, c)
    }
    b.field(10, "effects", effects.end());
    b
}

fn damage_names(p: u32) -> Vec<&'static str> {
    let mut names="generic arrow bad_respawn_point cactus cramming dragon_breath drown dry_out explosion fall falling_anvil falling_block falling_stalactite fireball fireworks fly_into_wall freeze generic_kill hot_floor in_fire in_wall indirect_magic lava lightning_bolt magic mob_attack mob_attack_no_aggro mob_projectile on_fire out_of_world outside_border player_attack player_explosion sonic_boom spit stalagmite starve sting sweet_berry_bush thorns thrown trident unattributed_fireball wither wither_skull".split_ascii_whitespace().collect::<Vec<_>>();
    if p >= 767 {
        names.extend(["campfire", "wind_charge"])
    }
    if p >= 768 {
        names.extend(["mace_smash", "ender_pearl"])
    }
    if p >= 774 {
        names.push("spear")
    }
    if p >= 776 {
        names.push("sulfur_cube_hot")
    }
    names
}

fn chat_type(protocol: u32) -> Compound {
    let mut entry = Compound::default();
    for (key, translation) in [
        ("chat", "chat.type.text"),
        ("narration", "chat.type.text.narrate"),
    ] {
        let mut decoration = Compound::default();
        decoration.string("translation_key", translation);
        let mut parameters = vec![8, 0, 0, 0, 2];
        parameters.extend(text("sender"));
        parameters.extend(text("content"));
        decoration.field(9, "parameters", parameters);
        if protocol == 759 {
            let mut container = Compound::default();
            if key == "narration" {
                container.string("priority", "chat")
            }
            container.field(10, "decoration", decoration.end());
            decoration = container;
        }
        entry.field(10, key, decoration.end());
    }
    entry
}
fn trims(root: &mut Compound, p: u32) {
    let mut material = Compound::default();
    material.string("ingredient", "minecraft:iron_ingot");
    material.string("asset_name", "iron");
    material.float("item_model_index", 0.2);
    let mut pattern = Compound::default();
    pattern.string(
        "template_item",
        "minecraft:sentry_armor_trim_smithing_template",
    );
    pattern.string("asset_id", "minecraft:sentry");
    pattern.field(1, "decal", [0]);
    for (entry, name) in [(&mut pattern, "Sentry"), (&mut material, "Iron")] {
        if p < 765 {
            entry.string("description", &json!({"text":name}).to_string());
        } else {
            let mut description = Compound::default();
            description.string("text", name);
            entry.field(10, "description", description.end());
        }
    }
    root.registry("trim_material", vec![("iron", material)]);
    root.registry("trim_pattern", vec![("sentry", pattern)]);
}
fn codec(p: u32) -> Vec<u8> {
    let mut root = Compound::default();
    if p < 751 {
        let mut d = dimension(p);
        d.string("name", WORLD);
        root.list("dimension", vec![d]);
    } else {
        root.registry("dimension_type", vec![("overworld", dimension(p))]);
        root.registry("worldgen/biome", vec![("plains", biome())]);
        if p >= 759 {
            root.registry("chat_type", vec![("chat", chat_type(p))])
        }
        if p >= 762 {
            trims(&mut root, p);
            let rows = damage_names(p)
                .into_iter()
                .map(|name| {
                    let mut entry = Compound::default();
                    entry.string("message_id", "generic");
                    entry.string("scaling", "never");
                    entry.float("exhaustion", 0.);
                    (name, entry)
                })
                .collect();
            root.registry("damage_type", rows);
        }
    }
    let mut out = vec![10];
    if p < 764 {
        out.extend([0, 0])
    }
    out.extend(root.end());
    out
}

pub fn join(p: u32, max: usize) -> Vec<u8> {
    let mut b = 1i32.to_be_bytes().to_vec();
    if p >= 751 {
        b.push(0)
    }
    if p < 764 {
        b.extend([3, 255])
    }
    b.push(1);
    b.extend(string(WORLD));
    if p < 764 {
        b.extend(codec(p))
    } else {
        b.extend(var(max as u32));
        b.extend([2, 2, 1, 0, 0])
    }
    if p >= 766 {
        b.push(0)
    } else if (751..759).contains(&p) {
        b.extend([10, 0, 0]);
        b.extend(dimension(p).end())
    } else {
        b.extend(string(WORLD))
    }
    b.extend(string(WORLD));
    if p < 778 {
        b.extend([0; 8]);
    }
    if p < 764 {
        if p < 751 {
            b.push(max.min(255) as u8)
        } else {
            b.extend(var(max as u32))
        }
        b.push(2);
        if p >= 757 {
            b.push(2)
        }
        b.extend([1, 0]);
    } else {
        b.extend([3, 255])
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

pub async fn configure(s: &mut TcpStream, p: u32) -> io::Result<()> {
    let finish = if p < 766 {
        send(s, 5, &codec(p)).await?;
        2
    } else {
        known_packs(s, p).await?;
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

async fn known_packs(s: &mut TcpStream, p: u32) -> io::Result<()> {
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
        if number(&mut r).await? != 1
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
    for data in registries(p) {
        send(s, 7, data).await?;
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
