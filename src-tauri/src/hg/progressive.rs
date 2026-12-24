// Progressive streaming decryption buffer for low-latency playback startup.

use std::sync::Arc;
use tokio::sync::{Mutex, Notify};

pub(super) struct ProgressiveInner {
    pub(super) buf: Vec<u8>,
    pub(super) ready_end: usize,
    pub(super) done: bool,
    pub(super) error: Option<String>,
    pub(super) completed: Option<Arc<Vec<u8>>>,
}

pub struct ProgressiveEpisode {
    pub(super) out_total: usize,
    pub(super) inner: Mutex<ProgressiveInner>,
    pub(super) notify: Notify,
}

impl ProgressiveEpisode {
    pub(super) fn new(out_total: usize, initial_buf: Vec<u8>, initial_ready: usize) -> Arc<Self> {
        let is_done = initial_ready >= out_total;
        let (buf, completed) = if is_done {
            (Vec::new(), Some(Arc::new(initial_buf)))
        } else {
            (initial_buf, None)
        };
        Arc::new(Self {
            out_total,
            inner: Mutex::new(ProgressiveInner {
                buf,
                ready_end: initial_ready,
                done: is_done,
                error: None,
                completed,
            }),
            notify: Notify::new(),
        })
    }

    pub fn total_len(&self) -> usize {
        self.out_total
    }

    /// Reads up to `max_chunk` decrypted bytes starting at `offset` (up to `end_inclusive`),
    /// waiting only until at least 1 byte at `offset` is decrypted and available.
    pub async fn read_chunk(
        &self,
        offset: usize,
        end_inclusive: usize,
        max_chunk: usize,
    ) -> Result<Vec<u8>, String> {
        if offset > end_inclusive || offset >= self.out_total || max_chunk == 0 {
            return Ok(Vec::new());
        }
        let want_end = offset
            .saturating_add(max_chunk - 1)
            .min(end_inclusive)
            .min(self.out_total - 1);
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let guard = self.inner.lock().await;
                if let Some(ref arc) = guard.completed {
                    return Ok(arc[offset..=want_end].to_vec());
                }
                if guard.ready_end > offset {
                    let avail_end = (guard.ready_end - 1).min(want_end);
                    return Ok(guard.buf[offset..=avail_end].to_vec());
                }
                if let Some(ref err) = guard.error {
                    return Err(err.clone());
                }
                if guard.done {
                    return Ok(Vec::new());
                }
            }
            notified.await;
        }
    }

    pub async fn wait_complete(&self) -> Result<Arc<Vec<u8>>, String> {
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let guard = self.inner.lock().await;
                if let Some(ref arc) = guard.completed {
                    return Ok(arc.clone());
                }
                if let Some(ref err) = guard.error {
                    return Err(err.clone());
                }
            }
            notified.await;
        }
    }

    pub(super) async fn fail(&self, err: String) {
        let mut guard = self.inner.lock().await;
        if guard.completed.is_none() && guard.error.is_none() {
            guard.error = Some(err);
            guard.done = true;
            guard.buf.clear();
        }
        drop(guard);
        self.notify.notify_waiters();
    }
}

#[derive(Clone)]
pub enum EpisodeStream {
    Complete(Arc<Vec<u8>>),
    Progressive(Arc<ProgressiveEpisode>),
}

impl EpisodeStream {
    pub fn total_len(&self) -> usize {
        match self {
            EpisodeStream::Complete(b) => b.len(),
            EpisodeStream::Progressive(p) => p.total_len(),
        }
    }

    pub async fn read_chunk(
        &self,
        offset: usize,
        end_inclusive: usize,
        max_chunk: usize,
    ) -> Result<Vec<u8>, String> {
        match self {
            EpisodeStream::Complete(b) => {
                if offset > end_inclusive || offset >= b.len() || max_chunk == 0 {
                    return Ok(Vec::new());
                }
                let want_end = offset
                    .saturating_add(max_chunk - 1)
                    .min(end_inclusive)
                    .min(b.len() - 1);
                Ok(b[offset..=want_end].to_vec())
            }
            EpisodeStream::Progressive(p) => p.read_chunk(offset, end_inclusive, max_chunk).await,
        }
    }

    pub async fn wait_complete(&self) -> Result<Arc<Vec<u8>>, String> {
        match self {
            EpisodeStream::Complete(b) => Ok(b.clone()),
            EpisodeStream::Progressive(p) => p.wait_complete().await,
        }
    }
}

