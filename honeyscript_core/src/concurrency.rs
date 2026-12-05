//! Go-Style Multi-Core Channels, Parallel Task Pool & Elixir-Style Supervision (`v2.5.0`).
//!
//! Zero external crates — built directly on Rust `std::sync::{Arc, Mutex, Condvar}` and `std::thread`.

use crate::value::HoneyValue;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Debug)]
struct ChannelState {
    queue: VecDeque<HoneyValue>,
    capacity: usize, // 0 = unbounded (capped at 65_536 for DoS safety)
    closed: bool,
}

/// Thread-safe Go-style MPMC channel shared across `@spawn` OS threads.
#[derive(Debug, Clone)]
pub struct HoneyChannel {
    inner: Arc<(Mutex<ChannelState>, Condvar)>,
}

impl HoneyChannel {
    pub fn new(capacity: usize) -> Self {
        Self {
            inner: Arc::new((
                Mutex::new(ChannelState {
                    queue: VecDeque::new(),
                    capacity: capacity.min(65_536),
                    closed: false,
                }),
                Condvar::new(),
            )),
        }
    }

    pub fn send(&self, val: HoneyValue) -> Result<(), String> {
        let (lock, cvar) = &*self.inner;
        let mut st = lock.lock().map_err(|_| "Channel mutex poisoned".to_string())?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let limit = if st.capacity == 0 { 65_536 } else { st.capacity };
        while st.queue.len() >= limit && !st.closed {
            let now = Instant::now();
            if now >= deadline {
                return Err("Channel send timed out (buffer full).".to_string());
            }
            let (guard, _) = cvar
                .wait_timeout(st, deadline.saturating_duration_since(now))
                .map_err(|_| "Channel mutex poisoned".to_string())?;
            st = guard;
        }
        if st.closed {
            return Err("Cannot send on a closed channel.".to_string());
        }
        st.queue.push_back(val);
        cvar.notify_all();
        Ok(())
    }

    pub fn recv(&self, timeout_ms: u64) -> Result<Option<HoneyValue>, String> {
        let (lock, cvar) = &*self.inner;
        let mut st = lock.lock().map_err(|_| "Channel mutex poisoned".to_string())?;
        let deadline = Instant::now() + Duration::from_millis(timeout_ms.clamp(1, 30_000));
        while st.queue.is_empty() && !st.closed {
            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            let (guard, _) = cvar
                .wait_timeout(st, deadline.saturating_duration_since(now))
                .map_err(|_| "Channel mutex poisoned".to_string())?;
            st = guard;
        }
        let item = st.queue.pop_front();
        if item.is_some() {
            cvar.notify_all();
        }
        Ok(item)
    }

    pub fn try_recv(&self) -> Result<Option<HoneyValue>, String> {
        let (lock, cvar) = &*self.inner;
        let mut st = lock.lock().map_err(|_| "Channel mutex poisoned".to_string())?;
        let item = st.queue.pop_front();
        if item.is_some() {
            cvar.notify_all();
        }
        Ok(item)
    }

    pub fn len(&self) -> usize {
        self.inner.0.lock().map(|st| st.queue.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn is_closed(&self) -> bool {
        self.inner.0.lock().map(|st| st.closed).unwrap_or(true)
    }

    pub fn close(&self) {
        let (lock, cvar) = &*self.inner;
        if let Ok(mut st) = lock.lock() {
            st.closed = true;
            cvar.notify_all();
        }
    }
}

/// Handle to a background OS thread spawned via `@spawn { ... }` or `spawn-call(...)`.
pub struct SpawnedTask {
    pub id: u64,
    pub handle: Option<JoinHandle<Result<HoneyValue, String>>>,
    pub result: Option<Result<HoneyValue, String>>,
}

impl std::fmt::Debug for SpawnedTask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpawnedTask")
            .field("id", &self.id)
            .field("done", &self.handle.is_none())
            .finish()
    }
}

impl SpawnedTask {
    pub fn join(&mut self) -> Result<HoneyValue, String> {
        if let Some(ref res) = self.result {
            return res.clone();
        }
        if let Some(h) = self.handle.take() {
            let res = match h.join() {
                Ok(r) => r,
                Err(_) => Err("Spawned worker thread panicked.".to_string()),
            };
            self.result = Some(res.clone());
            return res;
        }
        Ok(HoneyValue::Null)
    }
}

/// Elixir-style declarative worker supervisor (`<supervisor id="sup" fn="worker" restarts="3" />`).
#[derive(Debug, Clone)]
pub struct SupervisorDecl {
    pub id: String,
    pub fn_name: String,
    pub max_restarts: usize,
    pub restarts_used: usize,
    pub last_error: Option<String>,
    pub status: String,
}

impl SupervisorDecl {
    pub fn to_honey_value(&self) -> HoneyValue {
        let mut m = BTreeMap::new();
        m.insert("id".into(), HoneyValue::Text(self.id.clone()));
        m.insert("fn".into(), HoneyValue::Text(self.fn_name.clone()));
        m.insert("max_restarts".into(), HoneyValue::Number(self.max_restarts as f64));
        m.insert("restarts".into(), HoneyValue::Number(self.restarts_used as f64));
        m.insert("status".into(), HoneyValue::Text(self.status.clone()));
        m.insert(
            "last_error".into(),
            self.last_error
                .as_ref()
                .map(|e| HoneyValue::Text(e.clone()))
                .unwrap_or(HoneyValue::Null),
        );
        HoneyValue::Map(m)
    }
}
