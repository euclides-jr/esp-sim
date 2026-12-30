//! Plays what the speakers of the circuit make, as esp-emu records it.
use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, PipeReader, PipeWriter, Read, Write},
    os::fd::AsRawFd,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread,
};

/// Of a WAV file. esp-emu leaves it empty until the recording ends.
const HEADER_BYTES: usize = 44;
/// How much sound may wait for the player, 128 ms at 16 kHz. More is dropped, as it would
/// only be heard late.
const WAITING_BYTES: libc::c_int = 4096;

/// The recordings of a simulation that is about to start.
pub(super) struct Recordings {
    /// By the name esp-emu knows each speaker by.
    speakers: Vec<(String, PipeReader)>,
    /// The messages that tell the sample rates.
    formats: PipeReader,
    /// For esp-emu alone, so that the pipes end when it does.
    _ends: Vec<PipeWriter>,
}
impl Recordings {
    /// Has esp-emu record these parts into pipes, which it inherits.
    pub(super) fn new(speakers: &[String], command: &mut Command) -> io::Result<Self> {
        let mut ends = vec![];
        let mut pipe = || -> io::Result<_> {
            let (reader, writer) = io::pipe()?;
            let path = format!("/dev/fd/{}", writer.as_raw_fd());
            ends.push(writer);
            Ok((reader, path))
        };
        let mut recorded = vec![];
        for name in speakers {
            let (reader, path) = pipe()?;
            command.arg("--part-wav").arg(format!("{name}={path}"));
            recorded.push((name.clone(), reader));
        }
        let (formats, path) = pipe()?;
        command.args(["--cosim-log", &path, "--cosim-log-filter", "I2sFormat"]);
        inherit(command, ends.iter().map(AsRawFd::as_raw_fd).collect());
        Ok(Self {
            speakers: recorded,
            formats,
            _ends: ends,
        })
    }
    /// Plays them while `on`, until esp-emu exits. Call once it runs.
    pub(super) fn play(
        self,
        on: &Arc<AtomicBool>,
        report: impl Fn(String) + Clone + Send + 'static,
    ) {
        let mut rates = HashMap::new();
        for (name, sound) in self.speakers {
            let rate = Arc::new(AtomicU32::new(0));
            rates.insert(name, rate.clone());
            let (on, report) = (on.clone(), report.clone());
            thread::spawn(move || {
                let failed = |error| report(format!("Cannot play sound: {error}"));
                // An error ends the recording, as esp-emu's exit does.
                let _ = relay(sound, &rate, &on, Player::start, failed);
            });
        }
        let formats = BufReader::new(self.formats);
        thread::spawn(move || {
            for line in formats.lines().map_while(Result::ok) {
                if let Some((name, hertz)) = played_rate(&line)
                    && let Some(rate) = rates.get(&name)
                {
                    rate.store(hertz, Ordering::Relaxed);
                }
            }
        });
    }
}
/// Leaves these open in the process that the command starts.
fn inherit(command: &mut Command, files: Vec<libc::c_int>) {
    use std::os::unix::process::CommandExt;
    // SAFETY: only calls fcntl, which is allowed between fork and exec, on files that
    // are open until the command has started.
    unsafe {
        command.pre_exec(move || {
            for file in &files {
                if libc::fcntl(*file, libc::F_SETFD, 0) == -1 {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
}
/// The part that a message tells the rate of the sound it plays, and that rate.
fn played_rate(line: &str) -> Option<(String, u32)> {
    let message: serde_json::Value = serde_json::from_str(line).ok()?;
    let format = &message["msg"]["I2sFormat"];
    if format["receive"].as_bool()? {
        return None;
    }
    let rate = format["sample_rate_hz"].as_u64()?.try_into().ok()?;
    Some((message["part"].as_str()?.into(), rate))
}
/// Hands a recording to a player while `on`. Always reads on, or esp-emu would have to wait.
fn relay<P: Write>(
    mut sound: impl Read,
    rate: &AtomicU32,
    on: &AtomicBool,
    start: impl Fn(u32) -> io::Result<P>,
    failed: impl Fn(io::Error),
) -> io::Result<()> {
    sound.read_exact(&mut [0; HEADER_BYTES])?;
    let mut player: Option<(u32, P)> = None;
    // After a failure, sound has to be turned off and on to try again.
    let mut given_up = false;
    let mut buffer = [0; 1024];
    // Half a sample, if a read ended there.
    let mut kept = 0;
    loop {
        let filled = match sound.read(&mut buffer[kept..]) {
            Ok(0) => return Ok(()),
            Ok(count) => kept + count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        let whole = filled - filled % 2;
        let rate = rate.load(Ordering::Relaxed);
        if !on.load(Ordering::Relaxed) {
            player = None;
            given_up = false;
        } else if rate > 0 && !given_up {
            let mut play = || {
                if player.as_ref().is_none_or(|(old, _)| *old != rate) {
                    player = Some((rate, start(rate)?));
                }
                match &mut player {
                    Some((_, player)) => player.write_all(&buffer[..whole]),
                    None => Ok(()),
                }
            };
            match play() {
                Err(error) if error.kind() != io::ErrorKind::WouldBlock => {
                    player = None;
                    given_up = true;
                    failed(error);
                }
                // What the player has no room for is left out.
                _ => {}
            }
        }
        buffer.copy_within(whole..filled, 0);
        kept = filled - whole;
    }
}

/// PulseAudio's player, which also works with PipeWire. Stops when dropped.
struct Player(Child);
impl Player {
    fn start(rate: u32) -> io::Result<Self> {
        let child = Command::new("pacat")
            .args(["--playback", "--raw", "--format=s16le", "--channels=1"])
            .args(["--latency-msec=100", "--client-name=esp-sim"])
            .arg(format!("--rate={rate}"))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| match error.kind() {
                io::ErrorKind::NotFound => {
                    io::Error::other("install pacat, part of PulseAudio's utilities")
                }
                _ => error,
            })?;
        let player = Self(child);
        if let Some(input) = &player.0.stdin {
            let file = input.as_raw_fd();
            // SAFETY: changes only the pipe that was just made.
            let limited = unsafe {
                libc::fcntl(file, libc::F_SETPIPE_SZ, WAITING_BYTES) != -1
                    && libc::fcntl(file, libc::F_SETFL, libc::O_NONBLOCK) != -1
            };
            if !limited {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(player)
    }
}
impl Write for Player {
    /// The pipe takes all of a piece this small, or nothing.
    fn write(&mut self, sound: &[u8]) -> io::Result<usize> {
        let Some(input) = &mut self.0.stdin else {
            return Ok(sound.len());
        };
        input.write(sound).map_err(|error| match error.kind() {
            io::ErrorKind::BrokenPipe => io::Error::other("pacat found no sound server"),
            _ => error,
        })
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Gives one piece at each read, and does something before it.
    struct Pieces<'a>(Vec<(&'a [u8], Box<dyn Fn() + 'a>)>);
    impl Read for Pieces<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.0.is_empty() {
                return Ok(0);
            }
            let (piece, before) = self.0.remove(0);
            before();
            buffer[..piece.len()].copy_from_slice(piece);
            Ok(piece.len())
        }
    }
    /// Writes down what it is given, with the rate it was started for.
    struct Listener<'a>(u32, &'a RefCell<Vec<(u32, Vec<u8>)>>);
    impl Write for Listener<'_> {
        fn write(&mut self, sound: &[u8]) -> io::Result<usize> {
            if sound == [0xff; 2] {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            if sound == [0xee; 2] {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            self.1.borrow_mut().push((self.0, sound.into()));
            Ok(sound.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    #[test]
    fn whole_samples_are_played_at_their_rate_while_sound_is_on() {
        let (rate, on) = (AtomicU32::new(0), AtomicBool::new(true));
        let nothing = || Box::new(|| {}) as Box<dyn Fn()>;
        let set_rate = |hertz| -> Box<dyn Fn()> {
            let rate = &rate;
            Box::new(move || rate.store(hertz, Ordering::Relaxed))
        };
        let turn = |state| -> Box<dyn Fn()> {
            let on = &on;
            Box::new(move || on.store(state, Ordering::Relaxed))
        };
        let sound = Pieces(vec![
            (&[0; HEADER_BYTES], nothing()),
            (&[9, 9], nothing()), // At a rate not known yet.
            (&[1, 2, 3], set_rate(16_000)),
            (&[4], nothing()),
            (&[0xff; 2], nothing()), // No room.
            (&[5, 6], set_rate(48_000)),
            (&[7, 8], turn(false)),
            (&[9, 10], turn(true)),
            (&[0xee; 2], nothing()), // The player is gone.
            (&[11, 12], nothing()),
        ]);
        let heard = RefCell::default();
        let failures = RefCell::new(0);
        relay(
            sound,
            &rate,
            &on,
            |rate| Ok(Listener(rate, &heard)),
            |_| *failures.borrow_mut() += 1,
        )
        .unwrap();
        let expected = [
            (16_000, vec![1, 2]),
            (16_000, vec![3, 4]),
            (48_000, vec![5, 6]),
            (48_000, vec![9, 10]),
        ];
        assert_eq!(heard.into_inner(), expected);
        assert_eq!(failures.into_inner(), 1);
    }
    #[test]
    fn only_the_rate_of_what_a_part_plays_counts() {
        let line = |receive| {
            format!(
                r#"{{"dir":"to_part","msg":{{"I2sFormat":{{"bits":16,"channels":2,"receive":{receive},"sample_rate_hz":16000}}}},"part":"amp","t_ns":1}}"#
            )
        };
        assert_eq!(played_rate(&line(false)), Some(("amp".into(), 16_000)));
        assert_eq!(played_rate(&line(true)), None);
        assert_eq!(played_rate("cut off"), None);
    }
}
