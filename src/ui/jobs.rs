use std::sync::{Arc, Mutex};

type Job = Box<dyn FnOnce() + Send>;

/// One running operation and one replaceable request. The worker exits when
/// idle. Never hold the queue lock while doing network, disk or decoder work.
#[derive(Default)]
pub(super) struct Latest(Arc<Mutex<State>>);
#[derive(Default)]
struct State {
    running: bool,
    pending: Option<Job>,
}
impl Latest {
    pub fn submit(&self, job: impl FnOnce() + Send + 'static) {
        let mut state = self.0.lock().unwrap();
        if state.running {
            state.pending = Some(Box::new(job));
            return;
        }
        state.running = true;
        let shared = self.0.clone();
        std::thread::spawn(move || {
            let mut next: Job = Box::new(job);
            loop {
                next();
                let mut state = shared.lock().unwrap();
                match state.pending.take() {
                    Some(job) => next = job,
                    None => {
                        state.running = false;
                        return;
                    }
                }
            }
        });
    }
    pub fn clear(&self) {
        self.0.lock().unwrap().pending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};
    #[test]
    fn rapid_requests_keep_only_latest_and_clear_removes_queued_work() {
        let jobs = Latest::default();
        let (release, wait) = mpsc::channel();
        let (tx, rx) = mpsc::channel();
        jobs.submit(move || wait.recv().unwrap());
        for i in 0..100 {
            let tx = tx.clone();
            jobs.submit(move || tx.send(i).unwrap());
        }
        assert!(rx.try_recv().is_err());
        release.send(()).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), 99);
        let jobs = Latest::default();
        let (release, wait) = mpsc::channel();
        jobs.submit(move || wait.recv().unwrap());
        jobs.submit(move || tx.send(100).unwrap());
        jobs.clear();
        release.send(()).unwrap();
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }
}
