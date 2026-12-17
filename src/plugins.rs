use super::*;
use rhai::{Engine, Scope, AST};
use std::{collections::BTreeMap, path::Path};

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Options {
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
}
impl Default for Options {
    fn default() -> Self {
        Self {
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
        }
    }
}
impl Options {
    pub fn validate(&self, modern: bool) -> io::Result<()> {
        if !(2..=32).contains(&self.view_distance)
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
    engine: Engine,
    scripts: Vec<(String, AST)>,
}
impl Plugins {
    pub fn load(enabled: bool) -> io::Result<Self> {
        let mut engine = Engine::new();
        engine
            .set_max_operations(20000)
            .set_max_call_levels(12)
            .set_max_string_size(8192)
            .set_max_array_size(128)
            .set_max_map_size(64);
        engine.on_print(|s| eprintln!("{}", json!({"event":"plugin_print","message":s})));
        let mut scripts = vec![];
        if enabled {
            let dir = Path::new("plugins");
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
        Ok(Self { engine, scripts })
    }
    pub fn call(&self, hook: &str, name: &str, protocol: u32, input: &str) -> Vec<String> {
        let mut out = vec![];
        for (file, ast) in &self.scripts {
            if !ast.iter_functions().any(|f| f.name == hook) {
                continue;
            }
            match self.engine.call_fn::<String>(
                &mut Scope::new(),
                ast,
                hook,
                (name.to_owned(), i64::from(protocol), input.to_owned()),
            ) {
                Ok(s) if !s.is_empty() && s.len() <= 4096 => out.push(s),
                Ok(_) => (),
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
    let mut plugins = Plugins::load(false).unwrap();
    let ast = plugins
        .engine
        .compile(include_str!("../examples/hello.rhai"))
        .unwrap();
    plugins.scripts.push(("hello".into(), ast));
    assert!(plugins.call("on_command", "Steve", 47, "hello")[0].contains("Steve"));
    assert!(plugins
        .call("on_command", "Steve", 47, "unknown")
        .is_empty());
    assert!(!plugins.call("on_join", "Steve", 47, "").is_empty());
}
