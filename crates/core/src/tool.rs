//! Runs ExifTool. It takes long to start, so it is kept running and gets one command after the other.
use anyhow::{bail, Context, Result};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{mpsc, Mutex, PoisonError};

/// Idle processes to keep. Previews are read side by side, so there can be more for a moment.
const SPARE: usize = 4;

static IDLE: Mutex<Vec<Worker>> = Mutex::new(Vec::new());

/// Gives ExifTool one command. Arguments go through a pipe, never through a shell.
/// Returns its output and its messages; fails if ExifTool reports an error.
pub(crate) fn run(tool: &str, args: &[String]) -> Result<(Vec<u8>, String)> {
    if args.iter().any(|a| a.contains(['\n', '\r'])) {
        bail!("line break in ExifTool argument");
    }
    let mut worker = match idle(tool) {
        Some(worker) => worker,
        None => Worker::start(tool)?,
    };
    // After a failure here, the worker is not used again: its next answer could belong to this command.
    let (out, messages, ok) = worker.command(args)?;
    let mut idle = IDLE.lock().unwrap_or_else(PoisonError::into_inner);
    if idle.len() < SPARE {
        idle.push(worker);
    }
    drop(idle);
    if !ok {
        bail!("ExifTool: {messages}");
    }
    Ok((out, messages))
}

/// One that ended while it was idle is left out.
fn idle(tool: &str) -> Option<Worker> {
    let mut idle = IDLE.lock().unwrap_or_else(PoisonError::into_inner);
    while let Some(i) = idle.iter().rposition(|w| w.tool == tool) {
        let mut worker = idle.swap_remove(i);
        if matches!(worker.child.try_wait(), Ok(None)) {
            return Some(worker);
        }
    }
    None
}

struct Worker {
    tool: String,
    child: Child,
    /// `None` only while the worker is being dropped.
    input: Option<ChildStdin>,
    output: ChildStdout,
    messages: mpsc::Receiver<Vec<u8>>,
    /// Number of commands so far.
    count: u64,
    _tie: Tie,
}

impl Worker {
    fn start(tool: &str) -> Result<Self> {
        let mut command = Command::new(tool);
        command
            .args(["-stay_open", "True", "-@", "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let (mut child, input, tie) =
            Tie::spawn(command).with_context(|| format!("cannot start {tool}"))?;
        let output = child.stdout.take().context("no stdout")?;
        let mut errors = BufReader::new(child.stderr.take().context("no stderr")?);
        let (sender, messages) = mpsc::channel();
        // Read all the time, as ExifTool would stop at a full pipe.
        std::thread::spawn(move || loop {
            let mut line = Vec::new();
            match errors.read_until(b'\n', &mut line) {
                Ok(1..) if sender.send(line).is_ok() => {}
                _ => break,
            }
        });
        Ok(Self {
            tool: tool.to_owned(),
            child,
            input: Some(input),
            output,
            messages,
            count: 0,
            _tie: tie,
        })
    }

    /// Output, messages and whether ExifTool is content.
    fn command(&mut self, args: &[String]) -> Result<(Vec<u8>, String, bool)> {
        self.count += 1;
        let id = self.count;
        // Both are printed once the command is done, the first one to the messages.
        let (done, ready) = (format!("{{done{id} "), format!("{{ready{id}}}"));
        let mut text = String::from("-charset\nfilename=utf8\n");
        for arg in args {
            text += arg;
            text.push('\n');
        }
        text += &format!("-echo4\n{done}${{status}}}}\n-execute{id}\n");
        let input = self.input.as_mut().context("no stdin")?;
        input
            .write_all(text.as_bytes())
            .context("ExifTool has ended")?;
        input.flush()?;

        let mut out = Vec::new();
        let mut part = vec![0; 1 << 16];
        let length = loop {
            // Windows ends the line with a carriage return and a line feed.
            let end = out.strip_suffix(b"\n").unwrap_or(&[]);
            let end = end.strip_suffix(b"\r").unwrap_or(end);
            if let Some(result) = end.strip_suffix(ready.as_bytes()) {
                break result.len();
            }
            match self.output.read(&mut part)? {
                0 => bail!("ExifTool ended unexpectedly: {}", self.rest()),
                n => out.extend(&part[..n]),
            }
        };
        out.truncate(length);

        let mut messages = Vec::new();
        loop {
            let line = self.messages.recv().context("ExifTool has ended")?;
            // A message can lack its line break, so the mark need not start the line.
            let mark = done.as_bytes();
            let Some(at) = line.windows(mark.len()).position(|w| w == mark) else {
                messages.extend(line);
                continue;
            };
            messages.extend(&line[..at]);
            let messages = String::from_utf8_lossy(&messages).trim().to_owned();
            return Ok((out, messages, line[at + mark.len()..].starts_with(b"0}")));
        }
    }

    /// The last messages of a process that has ended.
    fn rest(&self) -> String {
        let lines: Vec<u8> = self.messages.iter().flatten().collect();
        String::from_utf8_lossy(&lines).trim().to_owned()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // It may be in the middle of something, but only a failed command gets here then,
        // and its working copy is thrown away.
        drop(self.input.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Ends ExifTool together with this program, even after a crash. On its own, it would wait
/// for more commands forever.
#[cfg(unix)]
struct Tie(Child);

#[cfg(unix)]
impl Tie {
    /// `sh` passes the commands on. When this program ends, so does its input, and it tells ExifTool to end.
    fn spawn(mut command: Command) -> std::io::Result<(Child, ChildStdin, Self)> {
        let mut relay = Command::new("sh")
            .args(["-c", "cat; printf '\\n-stay_open\\nFalse\\n'"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let gone = || std::io::Error::other("no pipe");
        let input = relay.stdin.take().ok_or_else(gone)?;
        let output = relay.stdout.take().ok_or_else(gone)?;
        let tie = Self(relay);
        let child = command.stdin(output).spawn()?;
        Ok((child, input, tie))
    }
}

#[cfg(unix)]
impl Drop for Tie {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A job whose processes Windows ends when its last handle is closed.
#[cfg(windows)]
struct Tie(std::os::windows::io::OwnedHandle);

#[cfg(windows)]
impl Tie {
    fn spawn(mut command: Command) -> std::io::Result<(Child, ChildStdin, Self)> {
        use std::os::windows::io::AsRawHandle;
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        // CREATE_NO_WINDOW: otherwise the desktop app flashes a console for every process.
        command.creation_flags(0x0800_0000).stdin(Stdio::piped());
        let tie = Self::new()?;
        let mut child = command.spawn()?;
        // SAFETY: both handles are open.
        if unsafe { AssignProcessToJobObject(tie.0.as_raw_handle(), child.as_raw_handle()) } == 0 {
            let error = std::io::Error::last_os_error();
            let _ = child.kill();
            return Err(error);
        }
        let gone = || std::io::Error::other("no pipe");
        let input = child.stdin.take().ok_or_else(gone)?;
        Ok((child, input, tie))
    }

    fn new() -> std::io::Result<Self> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        // SAFETY: no attributes and no name; a handle that is not null is ours to close.
        let job = unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            OwnedHandle::from_raw_handle(job)
        };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the pointer and the size describe `limits`, which this call only reads.
        let set = unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                size_of_val(&limits) as u32,
            )
        };
        if set == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Self(job))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| (*a).to_owned()).collect()
    }

    /// Needs ExifTool on the PATH.
    #[test]
    fn answers_belong_to_their_commands() {
        let photo = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/photo.jpg");
        let mut worker = Worker::start("exiftool").unwrap();
        let mut run = |list: &[&str]| worker.command(&args(list)).unwrap();
        for _ in 0..2 {
            let (out, messages, ok) = run(&["-s3", "-Model", photo]);
            assert_eq!(String::from_utf8(out).unwrap().trim_end(), "Camera");
            assert_eq!((messages.as_str(), ok), ("", true));
            // Binary data ends without a line break.
            let (out, _, ok) = run(&["-b", "-ThumbnailImage", photo]);
            assert_eq!((out.len(), ok), (901, true));
            // An error does not end the process or spill into the next command.
            let (_, messages, ok) = run(&["-Model", "/no/such.jpg"]);
            assert!(!ok && messages.contains("such.jpg"), "{messages}");
        }
    }

    #[test]
    fn says_what_cannot_start() {
        let e = run("no-such-tool", &[]).unwrap_err();
        assert!(e.to_string().starts_with("cannot start no-such-tool"));
        assert!(run("exiftool", &args(&["-Title=a\n-execute"])).is_err());
    }

    /// ExifTool must not outlive a program that crashed, so only the pipe is closed here.
    #[cfg(unix)]
    #[test]
    fn ends_with_the_program() {
        let mut worker = Worker::start("exiftool").unwrap();
        assert!(worker.command(&args(&["-ver"])).unwrap().2);
        drop(worker.input.take());
        let start = std::time::Instant::now();
        while worker.child.try_wait().unwrap().is_none() {
            assert!(start.elapsed().as_secs() < 10, "still running");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}
