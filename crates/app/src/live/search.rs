//! Looks for the controller on a thread of its own, because Windows can be slow to answer.

use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread;
use std::time::Duration;

use crate::controller::Controller;
use crate::usb::{Device, Usb};

/// How long to wait before looking again. Each look opens every device that Windows counts as an
/// input device.
pub(super) const EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Copy)]
pub(super) enum Look {
    /// Keep checking whether there's one, but leave it alone.
    Only,
    /// Take it as soon as there is one, and then stop looking.
    ToTake,
}

/// What a look came to.
pub(super) enum Saw<D> {
    Connected,
    NotConnected(io::Error),
    Taken(Usb<D>),
    NotTaken(io::Error),
}

/// The thread that looks. It stops by itself once this is dropped, but it can still be taking a
/// controller just then, so close the controller afterwards.
pub(super) struct Search<D> {
    looks: Sender<(Look, Duration)>,
    saw: Receiver<Saw<D>>,
}

impl<D: Device + Send + 'static> Search<D> {
    /// Starts by only checking whether there's a controller.
    pub(super) fn start(controller: Controller<D>) -> Self {
        let (looks, requests) = mpsc::channel();
        let (sender, saw) = mpsc::channel();
        thread::spawn(move || search(&controller, &requests, &sender));
        Self { looks, saw }
    }

    /// Changes what to look for, from this long from now.
    pub(super) fn look_for(&self, look: Look, after: Duration) {
        // If it fails, the thread has panicked, and `saw` says so.
        let _ = self.looks.send((look, after));
    }

    /// The oldest result that hasn't been read yet. It never waits. If the thread has panicked, so
    /// does this, because no controller would ever be found again.
    pub(super) fn saw(&self) -> Option<Saw<D>> {
        match self.saw.try_recv() {
            Ok(saw) => Some(saw),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => panic!("looking for the controller has stopped"),
        }
    }
}

fn search<D: Device>(
    controller: &Controller<D>,
    requests: &Receiver<(Look, Duration)>,
    sender: &Sender<Saw<D>>,
) {
    let mut next = Some((Look::Only, Duration::ZERO));
    loop {
        let request = match next {
            Some((_, wait)) => requests.recv_timeout(wait),
            None => requests.recv().map_err(RecvTimeoutError::from),
        };
        let look = match (request, next) {
            (Ok(request), _) => {
                next = Some(request);
                continue;
            }
            (Err(RecvTimeoutError::Timeout), Some((look, _))) => look,
            (Err(_), _) => return,
        };
        let saw = match look {
            Look::Only => match controller.is_connected() {
                Ok(true) => Saw::Connected,
                Ok(false) => Saw::NotConnected(io::ErrorKind::NotFound.into()),
                Err(error) => Saw::NotConnected(error),
            },
            Look::ToTake => match controller.take() {
                Ok(usb) => Saw::Taken(usb),
                Err(error) => Saw::NotTaken(error),
            },
        };
        next = match saw {
            Saw::Taken(_) => None,
            _ => Some((look, EVERY)),
        };
        if sender.send(saw).is_err() {
            return;
        }
    }
}
