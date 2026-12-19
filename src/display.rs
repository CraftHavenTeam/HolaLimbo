use super::*;

// Title, subtitle, boss, tab, profile, command, signed command, chunk, center, command tree.
// 255 indicates a packet that does not exist in that protocol.
pub fn ids(p: u32) -> [u8; 10] {
    match p {
        4 | 5 => [255, 255, 255, 255, 56, 1, 255, 33, 255, 255],
        47 => [69, 255, 255, 71, 56, 1, 255, 33, 255, 255],
        107..=109 => [69, 255, 12, 72, 45, 2, 255, 32, 255, 255],
        110..=316 => [69, 255, 12, 71, 45, 2, 255, 32, 255, 255],
        335 => [71, 255, 12, 73, 45, 3, 255, 32, 255, 255],
        338 | 340 => [72, 255, 12, 74, 46, 2, 255, 32, 255, 255],
        393..=404 => [75, 255, 12, 78, 48, 2, 255, 34, 255, 17],
        477..=498 | 735 | 736 => [79, 255, 12, 83, 51, 3, 255, 33, 64, 17],
        573..=578 => [80, 255, 13, 84, 52, 3, 255, 34, 65, 18],
        751..=754 => [79, 255, 12, 83, 50, 3, 255, 32, 64, 16],
        755 | 756 => [89, 87, 13, 94, 54, 3, 255, 34, 73, 18],
        757 | 758 => [90, 88, 13, 95, 54, 3, 255, 34, 73, 18],
        759 => [90, 88, 10, 96, 52, 3, 255, 31, 72, 15],
        760 => [93, 91, 10, 99, 55, 4, 255, 33, 75, 15],
        761 => [91, 89, 10, 97, 54, 4, 255, 32, 74, 14],
        762 | 763 => [95, 93, 11, 101, 58, 4, 255, 36, 78, 16],
        764 => [97, 95, 10, 104, 60, 4, 255, 37, 80, 17],
        765 => [99, 97, 10, 106, 60, 4, 255, 37, 82, 17],
        766 | 767 => [101, 99, 10, 109, 62, 4, 5, 39, 84, 17],
        768 | 769 => [108, 106, 10, 116, 64, 5, 6, 40, 88, 17],
        770 => [107, 105, 9, 115, 63, 5, 6, 39, 87, 16],
        771 | 772 => [107, 105, 9, 115, 63, 6, 7, 39, 87, 16],
        773 | 774 => [112, 110, 9, 120, 68, 6, 7, 44, 92, 16],
        775 | 776 => [114, 112, 9, 122, 70, 7, 8, 45, 94, 16],
        777 => [116, 114, 9, 125, 71, 7, 8, 46, 96, 16],
        778 => [117, 115, 10, 126, 72, 7, 8, 47, 97, 17],
        _ => [255; 10],
    }
}

pub fn component(p: u32, message: &str) -> Vec<u8> {
    if p < 765 {
        return string(&json!({"text":message}).to_string());
    }
    // Anonymous NBT string, encoded in Java modified UTF-8.
    let mut out = vec![8, 0, 0];
    for c in message.encode_utf16() {
        match c {
            1..=127 => out.push(c as u8),
            0..=2047 => out.extend([192 | (c >> 6) as u8, 128 | (c & 63) as u8]),
            _ => out.extend([
                224 | (c >> 12) as u8,
                128 | ((c >> 6) & 63) as u8,
                128 | (c & 63) as u8,
            ]),
        }
    }
    let size = (out.len() - 3) as u16;
    out[1..3].copy_from_slice(&size.to_be_bytes());
    out
}

impl Version {
    pub async fn command(self, packet: &[u8]) -> io::Result<Option<String>> {
        let [_, _, _, _, _, normal, signed, ..] = ids(self.protocol);
        if packet[0] == 255 || (packet[0] != normal && packet[0] != signed) {
            return Ok(None);
        }
        let raw = read_string(&mut &packet[1..], 1024).await?;
        let line = if self.protocol < 759 {
            let Some(rest) = raw.strip_prefix('/') else {
                return Ok(None);
            };
            rest
        } else {
            &raw
        };
        Ok(Some(line.trim().to_owned()))
    }
    pub async fn output(
        self,
        s: &mut (impl AsyncWriteExt + Unpin),
        response: &str,
    ) -> io::Result<()> {
        let (mode, value) = response.split_once(':').unwrap_or(("chat", response));
        let p = self.protocol;
        let [title, subtitle, ..] = ids(p);
        if matches!(mode, "title" | "subtitle") && title != 255 {
            let mut b = vec![];
            if subtitle == 255 {
                b.push(u8::from(mode == "subtitle"))
            }
            b.extend(component(p, value));
            return send(
                s,
                if mode == "subtitle" && subtitle != 255 {
                    subtitle
                } else {
                    title
                },
                &b,
            )
            .await;
        }
        let action = mode == "action";
        let mut b = component(
            p,
            if matches!(mode, "title" | "subtitle" | "action" | "chat") {
                value
            } else {
                response
            },
        );
        if p >= 760 {
            b.push(action.into())
        } else if p >= 47 {
            b.push(if action { 2 } else { 1 })
        }
        if (735..759).contains(&p) {
            b.extend([0; 16])
        }
        send(s, self.chat, &b).await
    }

    pub async fn present(
        self,
        s: &mut TcpStream,
        server: &Server,
        name: &str,
        profile: &velocity::Profile,
    ) -> io::Result<()> {
        let p = self.protocol;
        let [_, _, boss, tab, info, _, _, _, _, tree] = ids(p);
        let o = &server.options;
        let expand = |v: &str| {
            v.replace("{player}", name)
                .replace("{protocol}", &p.to_string())
        };
        if p >= 47 && info != 255 && profile.properties.iter().any(|v| v.name == "textures") {
            let id =
                u128::from_str_radix(&profile.id.replace('-', ""), 16).map_err(|_| invalid())?;
            let mut data = vec![u8::from(p >= 761), 1];
            data.extend(id.to_be_bytes());
            data.extend(string(name));
            data.extend(profile.textures());
            if p < 761 {
                data.extend([3, 0, 0]);
                if p >= 759 {
                    data.push(0)
                }
            }
            send(s, info, &data).await?;
        }
        if tree != 255 && !o.commands.is_empty() {
            let mut data = var(o.commands.len() as u32 + 1);
            data.push(0);
            data.extend(var(o.commands.len() as u32));
            for i in 1..=o.commands.len() {
                data.extend(var(i as u32))
            }
            for literal in o.commands.keys() {
                data.extend([5, 0]);
                data.extend(string(literal))
            }
            data.push(0);
            send(s, tree, &data).await?;
        }
        if tab != 255 && (!o.tab_header.is_empty() || !o.tab_footer.is_empty()) {
            let mut data = component(p, &expand(&o.tab_header));
            data.extend(component(p, &expand(&o.tab_footer)));
            send(s, tab, &data).await?;
        }
        if boss != 255 && !o.boss_bar.is_empty() {
            let mut data = vec![0; 17];
            data[15] = 1;
            data.extend(component(p, &expand(&o.boss_bar)));
            data.extend(1f32.to_be_bytes());
            data.extend([1, 0, 0]);
            send(s, boss, &data).await?;
        }
        for (mode, value) in [
            ("subtitle", &o.subtitle),
            ("title", &o.title),
            ("action", &o.action_bar),
        ] {
            if !value.is_empty() {
                self.output(s, &format!("{mode}:{}", expand(value))).await?
            }
        }
        Ok(())
    }
}
