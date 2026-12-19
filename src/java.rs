use std::{
    collections::HashSet,
    io::{self, Read, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{sync_channel, SyncSender},
    time::Duration,
};
use tokio::sync::oneshot;

type Reply = oneshot::Sender<Vec<String>>;
pub struct Host {
    child: std::sync::Mutex<Child>,
    hooks: HashSet<String>,
    jobs: SyncSender<(Vec<u8>, Option<Reply>)>,
}
impl Drop for Host {
    fn drop(&mut self) {
        self.stop();
    }
}

fn receive(reader: &mut impl Read) -> io::Result<Vec<String>> {
    let mut count = [0];
    reader.read_exact(&mut count)?;
    if count[0] > 64 {
        return Err(io::Error::other("Java callback failed"));
    }
    (0..count[0])
        .map(|_| {
            let mut len = [0; 2];
            reader.read_exact(&mut len)?;
            let mut bytes = vec![0; u16::from_be_bytes(len) as usize];
            reader.read_exact(&mut bytes)?;
            String::from_utf8(bytes).map_err(io::Error::other)
        })
        .collect()
}

impl Host {
    fn stop(&self) {
        let mut child = self.child.lock().unwrap();
        let _ = child.kill();
        let _ = child.wait();
    }
    pub fn start(jar: &str, directory: &str) -> io::Result<Option<Self>> {
        if jar.is_empty() {
            return Ok(None);
        }
        let mut child = Command::new("java")
            .args(["-jar", jar, "--plugins", directory])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut input = child.stdin.take().unwrap();
        let mut output = io::BufReader::new(child.stdout.take().unwrap());
        let (jobs, queue) = sync_channel(256);
        let (ready, init) = sync_channel(1);
        let mut host = Host {
            child: child.into(),
            hooks: HashSet::new(),
            jobs,
        };
        std::thread::Builder::new()
            .name("hola-java".into())
            .spawn(move || {
                let run = || -> io::Result<()> {
                    let mut version = [0];
                    output.read_exact(&mut version)?;
                    if version != [0xA2] {
                        return Err(io::Error::other("Use HolaAPI.jar from this server release"));
                    }
                    let _ = ready.send(receive(&mut output)?);
                    for (data, reply) in queue {
                        if reply.as_ref().is_some_and(Reply::is_closed) {
                            continue;
                        }
                        input.write_all(&data)?;
                        input.flush()?;
                        let actions = receive(&mut output)?;
                        if let Some(tx) = reply {
                            let _ = tx.send(actions);
                        }
                    }
                    Ok(())
                };
                if let Err(e) = run() {
                    eprintln!("Java plugin host stopped: {e}");
                }
            })?;
        host.hooks = init
            .recv_timeout(Duration::from_secs(30))
            .map_err(io::Error::other)?
            .into_iter()
            .collect();
        Ok(Some(host))
    }
    pub fn has(&self, event: &str) -> bool {
        self.hooks.contains(event)
    }
    pub fn submit(
        &self,
        event: &str,
        player: &crate::Player<'_>,
        input: &str,
        reply: Option<Reply>,
    ) -> io::Result<()> {
        let mut data = Vec::with_capacity(96 + input.len());
        data.extend(player.v.protocol.to_be_bytes());
        for field in [
            event,
            &player.name,
            &player.id,
            input,
            &player.server.world_name,
        ] {
            data.extend((field.len() as u32).to_be_bytes());
            data.extend(field.as_bytes());
        }
        self.jobs
            .try_send((data, reply))
            .map_err(|_| io::Error::other("Java queue unavailable"))
    }
    pub async fn dispatch(
        &self,
        event: &str,
        player: &crate::Player<'_>,
        input: &str,
    ) -> io::Result<Vec<String>> {
        let (tx, rx) = oneshot::channel();
        self.submit(event, player, input, Some(tx))?;
        match tokio::time::timeout(Duration::from_secs(3), rx).await {
            Ok(result) => result.map_err(io::Error::other),
            Err(e) => {
                self.stop();
                Err(io::Error::other(e))
            }
        }
    }
}
