use super::*;

#[derive(Clone, Copy)]
pub struct Version {
    pub protocol: u32,
    join: u8,
    pub abilities: u8,
    pub position: u8,
    pub chat: u8,
    pub ping: u8,
    pub reply: u8,
}

impl Version {
    pub fn find(protocol: u32) -> Option<Self> {
        let [join, abilities, position, chat, ping, reply] = match protocol {
            4 | 5 | 47 => [1, 0x39, 8, 2, 0, 0],
            107..=110 | 210 | 315 | 316 => [0x23, 0x2b, 0x2e, 0xf, 0x1f, 0xb],
            335 => [0x23, 0x2b, 0x2e, 0xf, 0x1f, 0xc],
            338 | 340 => [0x23, 0x2c, 0x2f, 0xf, 0x1f, 0xb],
            393 | 401 | 404 => [0x25, 0x2e, 0x32, 0xe, 0x21, 0xe],
            477 | 480 | 485 | 490 | 498 => [0x25, 0x31, 0x35, 0xe, 0x20, 0xf],
            573 | 575 | 578 => [0x26, 0x32, 0x36, 0xf, 0x21, 0xf],
            735 | 736 => [37, 49, 53, 14, 32, 16],
            751 | 753 | 754 => [36, 48, 52, 14, 31, 16],
            755..=758 => [38, 50, 56, 15, 33, 15],
            759 => [35, 47, 54, 95, 30, 17],
            760 => [37, 49, 57, 98, 32, 18],
            761 => [36, 48, 56, 96, 31, 17],
            762 | 763 => [40, 52, 60, 100, 35, 18],
            764 => [41, 54, 62, 103, 36, 20],
            765 => [41, 54, 62, 105, 36, 21],
            766 | 767 => [43, 56, 64, 108, 38, 24],
            768 | 769 => [44, 58, 66, 115, 39, 26],
            770..=772 => [43, 57, 65, 114, 38, if protocol == 770 { 26 } else { 27 }],
            773 | 774 => [48, 62, 70, 119, 43, 27],
            775 | 776 => [49, 64, 72, 121, 44, 28],
            777 => [50, 65, 73, 124, 45, 28],
            778 => [51, 66, 74, 125, 46, 28],
            _ => return None,
        };
        Some(Self {
            protocol,
            join,
            abilities,
            position,
            chat,
            ping,
            reply,
        })
    }

    pub fn challenge(self, id: u32) -> Vec<u8> {
        match self.protocol {
            4 | 5 => id.to_be_bytes().to_vec(),
            340.. => u64::from(id).to_be_bytes().to_vec(),
            _ => var(id),
        }
    }

    pub async fn spawn(
        self,
        s: &mut TcpStream,
        server: &Server,
        name: &str,
        profile: &velocity::Profile,
    ) -> io::Result<()> {
        let max = server.max;
        let options = &server.options;
        let p = self.protocol;
        server
            .prepared(s, cache::Key::Join(p), self.join, || {
                Ok(if p >= 735 {
                    world::join(p, max, options)
                } else {
                    let mut join = 1i32.to_be_bytes().to_vec();
                    join.push(if p < 47 && options.game_mode == 3 {
                        1
                    } else {
                        options.game_mode
                    });
                    let dimension: i32 = match options.dimension.as_str() {
                        "the_nether" => -1,
                        "the_end" => 1,
                        _ => 0,
                    };
                    if p >= 108 {
                        join.extend(dimension.to_be_bytes())
                    } else {
                        join.push(dimension as u8)
                    }
                    if p < 477 {
                        join.push(0)
                    }
                    if p >= 573 {
                        join.extend([0; 8])
                    }
                    join.push(max.min(255) as u8);
                    join.extend(string("flat"));
                    if p >= 477 {
                        join.push(options.view_distance)
                    }
                    if p >= 47 {
                        join.push(options.reduced_debug as u8)
                    }
                    if p >= 573 {
                        join.push(0)
                    }
                    join
                })
            })
            .await?;
        if p >= 765 {
            let event = match p {
                765 => 32,
                768 | 769 => 35,
                773..=776 => 38,
                777 => 39,
                778 => 40,
                _ => 34,
            };
            send(s, event, &[13, 0, 0, 0, 0]).await?;
        }
        let mut abilities = vec![match options.game_mode {
            3 => 7,
            1 => 15,
            _ => 0,
        }];
        abilities.extend(
            options
                .fly_speed
                .unwrap_or(if server.terrain.is_some() {
                    0.05f32
                } else {
                    0f32
                })
                .to_be_bytes(),
        );
        abilities.extend(options.walk_speed.to_be_bytes());
        send(s, self.abilities, &abilities).await?;
        terrain::send_chunk(s, p, server).await?;
        let pos = self.position_data(options.spawn, options.rotation, 1);
        send(s, self.position, &pos).await?;
        if !server.welcome.is_empty() {
            self.output(
                s,
                &format!("chat:{}", server.welcome.replace("{player}", name)),
            )
            .await?;
        }
        self.present(s, server, name, profile).await
    }
}

impl Version {
    pub fn position_data(self, xyz: [f64; 3], angles: [f32; 2], id: u32) -> Vec<u8> {
        let p = self.protocol;
        let mut pos = Vec::new();
        for v in xyz {
            pos.extend(v.to_be_bytes())
        }
        if p >= 768 {
            pos.splice(..0, var(id));
            pos.extend([0; 24]);
            for f in angles {
                pos.extend(f.to_be_bytes())
            }
            pos.extend([0; 4])
        } else {
            for f in angles {
                pos.extend(f.to_be_bytes())
            }
            pos.push(0);
            if p >= 107 {
                pos.extend(var(id))
            }
            if (755..762).contains(&p) {
                pos.push(0)
            }
        }
        pos
    }
}
