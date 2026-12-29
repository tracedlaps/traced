//! Async work off the UI thread, on one runtime for the app's lifetime, its results handed back to the UI thread.

use std::sync::{Arc, LazyLock, Mutex, mpsc};

use rune::Waker;
use tokio::{runtime::Runtime, task::JoinHandle};

use crate::state::State;

type Job = Box<dyn FnOnce(&mut State) + Send>;

static RUNTIME: LazyLock<Runtime> =
    LazyLock::new(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("tokio runtime"));

/// The way back to a UI thread, for work that outlives the screen that started it.
#[derive(Clone)]
pub struct Post {
    jobs: mpsc::Sender<Job>,
    waker: Arc<Mutex<Option<Waker>>>,
}

impl Post {
    /// Runs `job` on the UI thread, at its next frame.
    pub fn send(&self, job: impl FnOnce(&mut State) + Send + 'static) {
        let _ = self.jobs.send(Box::new(job));
        self.wake();
    }

    /// Asks for a frame, e.g. once a `Live` value changed. The frame rebuilds only if `poll` says so.
    pub fn wake(&self) {
        if let Some(wake) = &*self.waker.lock().unwrap() {
            wake();
        }
    }
}

thread_local! {
    static QUEUE: (Post, mpsc::Receiver<Job>) = {
        let (jobs, queue) = mpsc::channel();
        (Post { jobs, waker: Arc::default() }, queue)
    };
}

/// This UI thread's way back.
pub fn post() -> Post {
    QUEUE.with(|(post, _)| post.clone())
}

/// The window's waker, from `AppSpec::setup`.
pub fn set_waker(waker: Waker) {
    *post().waker.lock().unwrap() = Some(waker);
}

/// Spawns on the app's runtime, for work with no single result (streams, timers).
pub fn spawn<T: Send + 'static>(work: impl Future<Output = T> + Send + 'static) -> JoinHandle<T> {
    RUNTIME.spawn(work)
}

/// Runs `work` off the UI thread, then `done` on it. Survives leaving the screen that started it.
pub fn run<T: Send + 'static>(work: impl Future<Output = T> + Send + 'static, done: impl FnOnce(&mut State, T) + Send + 'static) {
    let post = post();
    spawn(async move {
        let value = work.await;
        post.send(move |s| done(s, value));
    });
}

/// Runs what came back; whether anything did. Called by `poll`.
pub fn drain(s: &mut State) -> bool {
    let jobs: Vec<Job> = QUEUE.with(|(_, queue)| queue.try_iter().collect());
    let any = !jobs.is_empty();
    jobs.into_iter().for_each(|job| job(s));
    any
}

#[cfg(test)]
mod tests {
    use std::{thread, time::Duration};

    use super::*;
    use crate::{state::Route, test};

    #[test]
    fn done_runs_on_the_ui_thread_after_leaving_the_screen() {
        let mut rt = test::app();
        rt.state.show(Route::Settings);
        rt.frame(0.0);
        let ui = thread::current().id();
        run(
            async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                thread::current().id()
            },
            move |s, worker| {
                assert_eq!((thread::current().id() == ui, worker == ui), (true, false));
                s.onboarded = false;
            },
        );
        rt.state.show(Route::History);
        test::until(&mut rt, |s| !s.onboarded);
    }
}
