//! Running ffmpeg until it finishes, or until somebody stops it.

use super::VideoError;
use std::io::{self, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TrySendError, channel, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

/// How long to wait for ffmpeg to go. It takes a few milliseconds, unless it is
/// stuck, for example on a network drive that has stopped answering.
pub const PATIENCE: Duration = Duration::from_secs(2);

/// How often to look whether to stop.
const PAUSE: Duration = Duration::from_millis(2);

/// Stops the opening or writing of a video from another thread. Clones share it.
/// Once stopped it stays stopped, so make a new one each time.
#[derive(Clone, Debug, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    /// Returns at once, and may be called at any time and more than once. Whatever is
    /// opening or writing the video then ends ffmpeg and returns, so wait for that
    /// before the program exits, or ffmpeg may be left running.
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub(crate) fn check(&self) -> Result<(), VideoError> {
        if self.is_stopped() {
            return Err(VideoError::Cancelled);
        }
        Ok(())
    }

    /// Do something that cannot be called off, such as asking a network drive that has
    /// stopped answering. Once stopped, it is left behind.
    pub(super) fn unless_stopped<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, VideoError> {
        self.check()?;
        self.wait_for(&on_a_thread(work))
    }

    fn wait_for<T>(&self, answer: &Receiver<T>) -> Result<T, VideoError> {
        loop {
            let answer = answer.recv_timeout(PAUSE);
            // It may only have come because of the stop.
            self.check()?;
            match answer {
                Ok(answer) => return Ok(answer),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(io::Error::from(io::ErrorKind::BrokenPipe).into());
                }
            }
        }
    }
}

/// What ffmpeg writes. This ends once stopped, and is then closed.
///
/// What was started may be a launcher, as some installers provide, and stopping that
/// leaves the real ffmpeg running. With nowhere to write it ends too.
pub struct Pipe {
    from: Option<ChildStdout>,
    stop: Stop,
}

impl Read for Pipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match &mut self.from {
            Some(from) if self.stop.check().is_ok() => from.read(buffer),
            _ => Ok(0),
        }
    }
}

/// Bytes kept of what ffmpeg writes in words, enough to list a million pictures.
const MOST: u64 = 256 << 20;

/// All that it writes, unless that is more than any real video needs.
pub fn everything(pipe: impl Read) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    let read = pipe.take(MOST + 1).read_to_end(&mut data)?;
    if read as u64 > MOST {
        let message = "It has too much to say about this file, which may be damaged.";
        return Err(io::Error::other(message));
    }
    Ok(data)
}

/// What came of running ffmpeg.
pub struct Output<T> {
    pub succeeded: bool,
    pub stdout: T,
    pub stderr: String,
}

/// A running ffmpeg. Dropping it stops ffmpeg, and returns once that has gone and
/// its outputs are closed, or after [`PATIENCE`].
pub struct Running<T> {
    child: Child,
    stdout: Receiver<io::Result<T>>,
    stderr: Receiver<io::Result<Vec<u8>>>,
    stop: Stop,
}

impl<T: Send + 'static> Running<T> {
    /// Start it, with something to make sense of what it writes.
    pub fn start(
        command: &mut Command,
        stop: &Stop,
        read: impl FnOnce(Pipe) -> io::Result<T> + Send + 'static,
    ) -> Result<Self, VideoError> {
        stop.check()?;
        let mut child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let (from, stderr) = (child.stdout.take(), child.stderr.take());
        let (to_stop, stop) = (stop.clone(), stop.clone());
        Ok(Self {
            child,
            stdout: on_a_thread(move || {
                read(Pipe {
                    from,
                    stop: to_stop,
                })
            }),
            stderr: on_a_thread(|| stderr.map_or(Ok(Vec::new()), everything)),
            stop,
        })
    }

    /// Hand it these to read, and wait until it has taken them all. An error may only
    /// mean that ffmpeg ended, and what it said will explain more.
    pub fn write(
        &mut self,
        pieces: impl Iterator<Item = Vec<u8>>,
    ) -> Result<io::Result<()>, VideoError> {
        const AHEAD: usize = 2;
        let Some(stdin) = self.child.stdin.take() else {
            return Ok(Err(io::ErrorKind::BrokenPipe.into()));
        };
        let (sender, receiver) = sync_channel(AHEAD);
        // A write to ffmpeg cannot be called off, so it is left to another thread.
        let written = on_a_thread(move || write_all(stdin, &receiver));
        'pieces: for mut piece in pieces {
            loop {
                self.stop.check()?;
                piece = match sender.try_send(piece) {
                    Ok(()) => break,
                    Err(TrySendError::Full(piece)) => piece,
                    Err(TrySendError::Disconnected(_)) => break 'pieces,
                };
                thread::sleep(PAUSE);
            }
        }
        drop(sender);
        self.stop.wait_for(&written)
    }

    /// Wait until it has finished.
    pub fn finish(mut self) -> Result<Output<T>, VideoError> {
        let stdout = self.stop.wait_for(&self.stdout)??;
        let stderr = self.stop.wait_for(&self.stderr)??;
        let status = loop {
            self.stop.check()?;
            match self.child.try_wait()? {
                Some(status) => break status,
                None => thread::sleep(PAUSE),
            }
        };
        Ok(Output {
            succeeded: status.success(),
            stdout,
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        })
    }
}

impl<T> Drop for Running<T> {
    fn drop(&mut self) {
        // It may already have finished, which is fine.
        let _ = self.child.kill();
        let until = Instant::now() + PATIENCE;
        let left = || until.saturating_duration_since(Instant::now());
        // These close when the real ffmpeg ends, if this was only a launcher.
        let _ = self.stdout.recv_timeout(left());
        let _ = self.stderr.recv_timeout(left());
        while matches!(self.child.try_wait(), Ok(None)) && !left().is_zero() {
            thread::sleep(PAUSE);
        }
    }
}

/// Do something that may never end, without having to wait for it.
fn on_a_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (sender, receiver) = channel();
    thread::spawn(move || sender.send(work()));
    receiver
}

fn write_all(mut to: ChildStdin, pieces: &Receiver<Vec<u8>>) -> io::Result<()> {
    pieces.iter().try_for_each(|piece| to.write_all(&piece))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_started_once_stopped() {
        let start = |stop: &Stop| {
            let mut missing = Command::new("a program that does not exist");
            Running::start(&mut missing, stop, everything).err()
        };
        let stop = Stop::default();
        assert!(matches!(start(&stop), Some(VideoError::Io(_))));
        stop.stop();
        assert!(matches!(start(&stop), Some(VideoError::Cancelled)));
    }

    /// A small file can make it list the same pictures millions of times.
    #[test]
    fn only_so_much_is_kept_of_what_ffmpeg_writes() {
        let most = usize::try_from(MOST).unwrap();
        let read = |bytes| everything(io::repeat(b'0').take(bytes)).map(|data| data.len());
        assert_eq!(read(MOST).unwrap(), most);
        assert!(read(MOST + 1).is_err());
    }

    #[test]
    fn a_drive_that_does_not_answer_is_left_behind() {
        let stop = Stop::default();
        let (answer, never) = channel::<bool>();
        let stopper = stop.clone();
        let asked = stop.unless_stopped(move || {
            stopper.stop();
            never.recv()
        });
        assert!(matches!(asked, Err(VideoError::Cancelled)));
        drop(answer);
        let stop = Stop::default();
        assert!(matches!(stop.unless_stopped(|| true), Ok(true)));
    }
}
