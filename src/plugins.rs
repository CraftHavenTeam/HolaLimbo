use super::*;
use rhai::{Engine, Scope, AST};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Options {
    pub inventory_directory: String,
    pub codecs: BTreeMap<String, String>,
    pub plugin_directory: String,
    pub max_play_packet: usize,
    pub max_input_per_second: usize,
    pub max_chat_bytes: usize,
    pub maps: BTreeMap<String, String>,
    pub dimension: String,
    pub sky_light: u8,
    pub block_light: u8,
    pub biome: Option<u8>,
    pub tick_ms: u64,
    pub on_spawn: Vec<String>,
    pub cache_mib: usize,
    pub chunks_per_second: u16,
    pub metrics_seconds: u64,
    pub login_timeout: u64,
    pub game_mode: u8,
    pub simulation_distance: u8,
    pub reduced_debug: bool,
    pub fly_speed: Option<f32>,
    pub walk_speed: f32,
    pub spawn: [f64; 3],
    pub rotation: [f32; 2],
    pub schematic_origin: Option<[i32; 3]>,
    pub view_distance: u8,
    pub schematic_limit_mib: u32,
    pub missing_block: String,
    pub schematic: String,
    pub title: String,
    pub subtitle: String,
    pub action_bar: String,
    pub boss_bar: String,
    pub tab_header: String,
    pub tab_footer: String,
    pub commands: BTreeMap<String, String>,
    pub compression_threshold: i32,
    pub per_ip: usize,
    pub json_logs: bool,
    pub legacy: bool,
    pub bungeeguard_file: String,
    pub trusted_proxies: Vec<std::net::IpAddr>,
    pub floodgate_prefix: String,
    pub plugins: bool,
    pub java_host: String,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            inventory_directory: String::new(),
            codecs: Default::default(),
            plugin_directory: "plugins".into(),
            max_play_packet: 32768,
            max_input_per_second: 1048576,
            max_chat_bytes: 1024,
            maps: Default::default(),
            dimension: "overworld".into(),
            sky_light: 15,
            block_light: 0,
            biome: None,
            tick_ms: 1000,
            on_spawn: vec![],
            cache_mib: 32,
            chunks_per_second: 50,
            metrics_seconds: 0,
            login_timeout: 15,
            game_mode: 3,
            simulation_distance: 2,
            reduced_debug: true,
            fly_speed: None,
            walk_speed: 0.1,
            spawn: [8., 64., 8.],
            rotation: [0., 0.],
            schematic_origin: None,
            view_distance: 2,
            schematic_limit_mib: 128,
            missing_block: "stone".into(),
            schematic: String::new(),
            title: String::new(),
            subtitle: String::new(),
            action_bar: String::new(),
            boss_bar: String::new(),
            tab_header: String::new(),
            tab_footer: String::new(),
            commands: BTreeMap::new(),
            compression_threshold: -1,
            per_ip: 0,
            json_logs: false,
            legacy: false,
            bungeeguard_file: String::new(),
            trusted_proxies: vec![],
            floodgate_prefix: String::new(),
            plugins: false,
            java_host: String::new(),
        }
    }
}
impl Options {
    pub fn validate(&self, modern: bool) -> io::Result<()> {
        if !(32..=32768).contains(&self.max_play_packet)
            || !(1024..=67108864).contains(&self.max_input_per_second)
            || !(1..=1024).contains(&self.max_chat_bytes)
            || self.maps.len() > 256
            || !matches!(
                self.dimension.as_str(),
                "overworld" | "the_nether" | "the_end"
            )
            || self.sky_light > 15
            || self.block_light > 15
            || self.biome.is_some_and(|v| v > 63)
            || !(50..=60000).contains(&self.tick_ms)
            || self.on_spawn.len() > 64
            || self.on_spawn.iter().any(|v| v.len() > 4096)
            || self.cache_mib > 2048
            || !(1..=500).contains(&self.chunks_per_second)
            || self.metrics_seconds > 86400
            || !(1..=600).contains(&self.login_timeout)
            || self.game_mode > 3
            || !(2..=32).contains(&self.simulation_distance)
            || !(0.0..=1.0).contains(&self.walk_speed)
            || self.fly_speed.is_some_and(|x| !(0.0..=1.0).contains(&x))
            || !(2..=32).contains(&self.view_distance)
            || !(1..=1024).contains(&self.schematic_limit_mib)
            || !(-1..=32768).contains(&self.compression_threshold)
            || self
                .spawn
                .iter()
                .any(|v| !v.is_finite() || v.abs() > 29_999_984.)
            || !(0.0..256.0).contains(&self.spawn[1])
            || self.rotation.iter().any(|v| !v.is_finite())
            || self.legacy && (modern || self.trusted_proxies.is_empty())
            || !self.legacy && !self.bungeeguard_file.is_empty()
            || !self.floodgate_prefix.is_empty()
                && (!modern
                    || self.floodgate_prefix.len() > 4
                    || !self
                        .floodgate_prefix
                        .bytes()
                        .all(|c| c.is_ascii_punctuation()))
            || [
                &self.title,
                &self.subtitle,
                &self.action_bar,
                &self.boss_bar,
                &self.tab_header,
                &self.tab_footer,
            ]
            .into_iter()
            .chain(self.commands.values())
            .any(|s| s.len() > 2048)
        {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "Invalid [limbo] settings or incompatible proxy modes",
            ));
        }
        Ok(())
    }
}

pub struct Plugins {
    pub(crate) java: Option<Arc<crate::java::Host>>,
    engine: Engine,
    scripts: Vec<(String, AST)>,
    hooks: BTreeMap<String, Vec<usize>>,
}
impl Plugins {
    #[cfg(test)]
    pub fn load(opts: &Options, map: Option<Arc<terrain::Schematic>>) -> io::Result<Self> {
        Self::with_world(opts, map, Default::default(), None)
    }
    pub fn with_world(
        opts: &Options,
        map: Option<Arc<terrain::Schematic>>,
        changes: Arc<changes::Changes>,
        java: Option<Arc<crate::java::Host>>,
    ) -> io::Result<Self> {
        let mut engine = Engine::new();
        engine
            .set_max_operations(20000)
            .set_max_call_levels(12)
            .set_max_string_size(8192)
            .set_max_array_size(128)
            .set_max_map_size(64);
        engine.on_print(|s| eprintln!("{}", json!({"event":"plugin_print","message":s})));
        let mut scripts = vec![];
        if opts.plugins {
            engine.register_fn("block_at", move |x: i64, y: i64, z: i64| {
                if let (Ok(x), Ok(y), Ok(z)) =
                    (i32::try_from(x), i32::try_from(y), i32::try_from(z))
                {
                    let pos = [x, y, z];
                    if let Some(patch) = changes.snapshot(changes::coord(pos)) {
                        if let Some(block) = patch.blocks.get(&pos) {
                            return block.clone();
                        }
                    }
                }
                map.as_ref()
                    .map_or("minecraft:air", |m| m.at([x, y, z]))
                    .to_owned()
            });
            for (key, is_block) in [("item_id", false), ("state_id", true)] {
                engine.register_fn(key, move |protocol: i64, name: &str| -> i64 {
                    let Ok(p) = u32::try_from(protocol) else {
                        return -1;
                    };
                    if Version::find(p).is_none() {
                        return -1;
                    }
                    items::lookup(p, name, is_block).map_or(-1, i64::from)
                });
            }
            let dir = Path::new(&opts.plugin_directory);
            std::fs::create_dir_all(dir)?;
            let mut paths = std::fs::read_dir(dir)?
                .map(|p| p.map(|p| p.path()))
                .collect::<Result<Vec<_>, _>>()?;
            paths.sort();
            for path in paths {
                if path.extension().is_none_or(|ext| ext != "rhai") {
                    continue;
                }
                let source = std::fs::read_to_string(&path)?;
                let ast = engine.compile(source).map_err(|e| {
                    io::Error::new(ErrorKind::InvalidData, format!("{}: {e}", path.display()))
                })?;
                scripts.push((path.display().to_string(), ast));
            }
        }
        let mut plugins = Self {
            engine,
            scripts,
            hooks: Default::default(),
            java,
        };
        plugins.index();
        Ok(plugins)
    }
    fn index(&mut self) {
        self.hooks.clear();
        for (i, (_, ast)) in self.scripts.iter().enumerate() {
            for f in ast
                .iter_functions()
                .filter(|f| f.name.starts_with("on_") && f.params.len() == 3)
            {
                self.hooks.entry(f.name.to_owned()).or_default().push(i);
            }
        }
    }
    pub fn has(&self, hook: &str) -> bool {
        self.hooks.contains_key(hook) || self.java.as_ref().is_some_and(|j| j.has(hook))
    }

    pub fn leave(&self, player: &crate::Player<'_>) {
        self.call("on_leave", &player.name, player.v.protocol, &player.id);
        if let Some(host) = self.java.as_ref().filter(|j| j.has("on_leave")) {
            let _ = host.submit("on_leave", player, &player.id, None);
        }
    }
    pub async fn dispatch(
        &self,
        event: &str,
        player: &crate::Player<'_>,
        input: &str,
    ) -> io::Result<Vec<String>> {
        let mut actions = self.call(event, &player.name, player.v.protocol, input);
        if let Some(host) = self.java.as_ref().filter(|j| j.has(event)) {
            actions.extend(host.dispatch(event, player, input).await?);
        }
        Ok(actions)
    }
    pub fn call(&self, hook: &str, name: &str, protocol: u32, input: &str) -> Vec<String> {
        let mut out = vec![];
        let Some(indices) = self.hooks.get(hook) else {
            return out;
        };
        for &i in indices {
            let (file, ast) = &self.scripts[i];
            match self.engine.call_fn::<rhai::Dynamic>(
                &mut Scope::new(),
                ast,
                hook,
                (name.to_owned(), i64::from(protocol), input.to_owned()),
            ) {
                Ok(value) => {
                    let items = if value.is::<rhai::Array>() {
                        value.cast::<rhai::Array>()
                    } else {
                        vec![value]
                    };
                    for item in items.into_iter().take(32) {
                        if let Ok(s) = item.into_string() {
                            if !s.is_empty() && s.len() <= 4096 {
                                out.push(s)
                            }
                        }
                    }
                }
                Err(e) => eprintln!(
                    "{}",
                    json!({"event":"plugin_error","file":file,"hook":hook,"error":e.to_string()})
                ),
            }
        }
        out
    }
}

#[test]
fn example_plugin() {
    let mut plugins = Plugins::load(&Default::default(), None).unwrap();
    let ast = plugins
        .engine
        .compile(include_str!("../examples/hello.rhai"))
        .unwrap();
    plugins.scripts.push(("hello".into(), ast));
    plugins.index();
    assert!(plugins.call("on_command", "Steve", 47, "hello")[0].contains("Steve"));
    assert!(plugins
        .call("on_command", "Steve", 47, "unknown")
        .is_empty());
    assert!(!plugins.call("on_join", "Steve", 47, "").is_empty());
}
