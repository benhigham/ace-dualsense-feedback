use std::io::{BufRead, BufReader};
use std::process::ChildStdout;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

/// What another program prints, read on its own thread so that a test never waits forever.
pub struct Lines(Receiver<String>);

impl From<ChildStdout> for Lines {
    fn from(output: ChildStdout) -> Self {
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                if sender.send(line.unwrap()).is_err() {
                    return;
                }
            }
        });
        Self(lines)
    }
}

impl Lines {
    /// Waits for a line containing `wanted`, and returns it.
    pub fn wait_for(&self, wanted: &str) -> String {
        loop {
            let line = (self.0.recv_timeout(Duration::from_secs(5)))
                .unwrap_or_else(|_| panic!("never printed {wanted:?}"));
            if line.contains(wanted) {
                return line;
            }
        }
    }
}
