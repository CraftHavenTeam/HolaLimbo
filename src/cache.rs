use super::*;
use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
};

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub enum Key {
    Map(u32, usize),
    Chunk(u32, i32, i32, u64),
    Light(u32, i32, i32, u64),
    Registry(u32, bool, usize),
    Join(u32),
}
#[derive(Default)]
struct Entries {
    packets: HashMap<Key, Arc<[u8]>>,
    order: VecDeque<Key>,
    bytes: usize,
    hits: u64,
    misses: u64,
}
#[derive(Default)]
pub struct Cache(Mutex<Entries>);
impl Cache {
    pub fn prepare(
        &self,
        limit: usize,
        key: Key,
        build: impl FnOnce() -> io::Result<Vec<u8>>,
    ) -> io::Result<Arc<[u8]>> {
        if limit > 0 {
            let mut state = self.0.lock().unwrap();
            if let Some(data) = state.packets.get(&key).cloned() {
                state.hits += 1;
                return Ok(data);
            }
            state.misses += 1;
        }
        // Never hold a lock while encoding, compressing or writing to a socket.
        let data: Arc<[u8]> = build()?.into();
        if data.len() > limit || limit == 0 {
            return Ok(data);
        }
        let mut state = self.0.lock().unwrap();
        if let Some(existing) = state.packets.get(&key) {
            return Ok(existing.clone());
        }
        while state.bytes + data.len() > limit || state.order.len() >= 16384 {
            let oldest = state.order.pop_front().unwrap();
            state.bytes -= state.packets.remove(&oldest).unwrap().len();
        }
        state.bytes += data.len();
        state.order.push_back(key);
        state.packets.insert(key, data.clone());
        Ok(data)
    }
    pub fn stats(&self) -> serde_json::Value {
        let s = self.0.lock().unwrap();
        json!({"entries":s.order.len(),"bytes":s.bytes,"hits":s.hits,"misses":s.misses})
    }
}
impl Server {
    pub async fn prepared(
        &self,
        s: &mut (impl AsyncWriteExt + Unpin),
        key: Key,
        id: u8,
        body: impl FnOnce() -> io::Result<Vec<u8>>,
    ) -> io::Result<()> {
        let bytes = self.cache.prepare(self.options.cache_mib << 20, key, || {
            frame_bytes(id, &body()?)
        })?;
        timeout(Duration::from_secs(5), s.write_all(&bytes)).await?
    }
}
#[test]
fn bounded_cache() {
    let cache = Cache::default();
    let get = |p| {
        cache
            .prepare(6, Key::Join(p), || Ok(vec![p as u8; 4]))
            .unwrap()
    };
    let a = get(47);
    assert!(Arc::ptr_eq(&a, &get(47)));
    assert_eq!(get(107)[0], 107);
    assert!(!Arc::ptr_eq(&a, &get(47)));
    assert_eq!(cache.stats()["bytes"], 4);
    assert_eq!(cache.stats()["hits"], 1);
}
