//! Linux comparison only. One exclusive job in transit, no polling thread.
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::thread::JoinHandle;
pub(crate) struct Helper<T, R> {
    send: Option<SyncSender<T>>,
    done: Receiver<R>,
    join: Option<JoinHandle<()>>,
}
impl<T: Send + 'static, R: Send + 'static> Helper<T, R> {
    pub(crate) fn start(
        name: &'static str,
        init: impl FnOnce() -> bool + Send + 'static,
        mut job: impl FnMut(T) -> R + Send + 'static,
    ) -> Option<Self> {
        let (tx, rx) = sync_channel(1);
        let (reply, done) = sync_channel(1);
        let (confirm, started) = sync_channel(1);
        let join = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let ready = init();
                if confirm.send(ready).is_err() || !ready {
                    return;
                }
                let mut calls = 0u64;
                while let Ok(input) = rx.recv() {
                    calls += 1;
                    if reply.send(job(input)).is_err() {
                        break;
                    }
                }
                eprintln!("H3154_STOP worker={name} jobs={calls}");
            })
            .ok()?;
        let result = Self {
            send: Some(tx),
            done,
            join: Some(join),
        };
        started.recv().ok()?.then_some(result)
    }
    pub(crate) fn offer(&self, item: T) -> Result<(), T> {
        self.send
            .as_ref()
            .unwrap()
            .try_send(item)
            .map_err(|e| match e {
                std::sync::mpsc::TrySendError::Full(t)
                | std::sync::mpsc::TrySendError::Disconnected(t) => t,
            })
    }
    pub(crate) fn take(&self) -> Result<R, std::sync::mpsc::RecvError> {
        self.done.recv()
    }
    pub(crate) fn ready(&self) -> Result<R, std::sync::mpsc::TryRecvError> {
        self.done.try_recv()
    }
}
impl<T, R> Drop for Helper<T, R> {
    fn drop(&mut self) {
        self.send.take();
        // Disconnect the receiver before joining, even on an abandoned return.
        let (_, empty) = sync_channel(1);
        self.done = empty;
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}
