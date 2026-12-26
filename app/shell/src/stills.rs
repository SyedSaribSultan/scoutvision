//! Small pictures of where films were left, for the recent list. Made one at a time on a worker thread,
//! so that neither the next film nor quitting waits for them.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;

use scoutvision_core::Film;

use crate::{engine, log};

/// The longest that anything waits for a still.
const PATIENCE: Duration = Duration::from_secs(1);

enum Job {
    Take { film: Film, position: f64, to: PathBuf },
    /// Answers once every job before it is done.
    Tell(Sender<()>),
}

pub struct Stills(Sender<Job>);

impl Stills {
    pub fn new() -> Self {
        let (jobs, work) = channel();
        std::thread::spawn(move || {
            for job in work {
                match job {
                    Job::Take { film, position, to } => match engine::still(&film.path, position, &to.to_string_lossy()) {
                        Ok(()) => log::line("still", &film.title, position),
                        Err(error) => eprintln!("no still of {}: {error}", film.path),
                    },
                    Job::Tell(done) => drop(done.send(())),
                }
            }
        });
        Self(jobs)
    }

    pub fn take(&self, film: Film, position: f64, to: PathBuf) {
        let _ = self.0.send(Job::Take { film, position, to });
    }

    /// Waits for the stills asked for so far, but not for long.
    pub fn wait(&self) {
        let (done, is_done) = channel();
        let _ = self.0.send(Job::Tell(done));
        let _ = is_done.recv_timeout(PATIENCE);
    }
}
