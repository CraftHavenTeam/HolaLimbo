use super::*;
use std::{
    collections::HashMap,
    io::{BufRead, Write},
};

impl Server {
    fn fork(&self, name: &str) -> io::Result<Arc<Self>> {
        let changes = Arc::new(changes::Changes::default());
        let mut options = self.options.clone();
        if !options.inventory_directory.is_empty() {
            let path = std::path::Path::new(&options.inventory_directory).join(name);
            std::fs::create_dir_all(&path)?;
            options.inventory_directory = path.to_string_lossy().into_owned();
        }
        // Only Rhai's block_at callback captures world-local edits.
        let plugins = if options.plugins {
            Arc::new(plugins::Plugins::with_world(
                &options,
                self.terrain.clone(),
                changes.clone(),
                self.plugins.java.clone(),
            )?)
        } else {
            self.plugins.clone()
        };
        Ok(Arc::new(Self {
            world_name: name.into(),
            changes,
            options,
            plugins,
            terrain: self.terrain.clone(),
            maps: self.maps.clone(),
            cache: Default::default(),
            addresses: Default::default(),
            guard: self.guard.clone(),
            key: self.key.clone(),
            max: self.max,
            slots: Semaphore::new(self.max),
            welcome: self.welcome.replace("{world}", name),
            motd: self.motd.replace("{world}", name),
        }))
    }
}

// Control messages use the parent process pipes. No public management socket.
pub async fn run(template: Arc<Server>) -> io::Result<()> {
    let mut worlds =
        HashMap::<String, (Arc<Server>, tokio::task::JoinHandle<io::Result<()>>)>::new();
    // The multi-thread runtime drives the listeners while the main thread waits here.
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let (command, name) = line.split_once(' ').unwrap_or(("", ""));
        let valid = (1..=32).contains(&name.len())
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'));
        let response = match command {
            "create" if valid && worlds.len() < 32 && !worlds.contains_key(name) => {
                let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
                let port = listener.local_addr()?.port();
                match template.fork(name) {
                    Ok(server) => {
                        let task = tokio::spawn(serve(listener, server.clone()));
                        worlds.insert(name.into(), (server, task));
                        format!("created {port}")
                    }
                    Err(e) => {
                        eprintln!("World setup failed: {e}");
                        "failed".into()
                    }
                }
            }
            "remove" if worlds.contains_key(name) => {
                let (server, _) = &worlds[name];
                if server.slots.available_permits() != server.max {
                    "busy".into()
                } else {
                    let (_, task) = worlds.remove(name).unwrap();
                    task.abort();
                    let _ = task.await;
                    "removed".into()
                }
            }
            _ => "invalid".into(),
        };
        println!("HOLA/1 {response}");
        std::io::stdout().flush()?;
    }
    Ok(())
}
