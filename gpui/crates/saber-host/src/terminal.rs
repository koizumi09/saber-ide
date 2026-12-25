//! PTY-backed terminal sessions with the Saber CLI shim on `PATH`.
//!
//! Ported from `src-tauri/src/terminal.rs` without Tauri types. Output is
//! delivered to a caller-provided emitter as raw UTF-8 text chunks; terminal
//! emulation (screen grid, scrollback) lives in the UI crate.

use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Serialize;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::workspace;

pub type TerminalEmitter = Arc<dyn Fn(TerminalEvent) + Send + Sync>;

const MIN_COLS: u16 = 20;
const MIN_ROWS: u16 = 4;
const MAX_COLS: u16 = 500;
const MAX_ROWS: u16 = 300;

static NEXT_SESSION_ID: AtomicU64 = AtomicU64::new(1);
static SHIM_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TerminalOpenResult {
    pub session_id: String,
    pub shell: String,
    pub cwd: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalEvent {
    Output {
        session_id: String,
        data: String,
    },
    Exit {
        session_id: String,
        exit_code: Option<i32>,
        success: bool,
    },
}

struct TerminalSession {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}

#[derive(Default)]
pub struct TerminalManager {
    sessions: Mutex<HashMap<String, TerminalSession>>,
}

fn clamp_size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols: cols.clamp(MIN_COLS, MAX_COLS),
        rows: rows.clamp(MIN_ROWS, MAX_ROWS),
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(target_os = "windows")]
fn windows_quote(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn saber_shim_dir() -> PathBuf {
    env::temp_dir().join(format!("saber-ide-bin-{}", std::process::id()))
}

fn write_saber_shim() -> Result<PathBuf, String> {
    let _guard = SHIM_LOCK
        .lock()
        .map_err(|_| "saber shim lock poisoned".to_string())?;
    let backend = workspace::resolve_backend()?;
    let dir = saber_shim_dir();
    fs::create_dir_all(&dir)
        .map_err(|error| format!("cannot create '{}': {error}", dir.display()))?;

    #[cfg(target_os = "windows")]
    {
        let mut script = String::from("@echo off\r\n");
        match &backend.process {
            workspace::BackendProcess::Python {
                interpreter,
                pythonpath,
            } => {
                if let Some(path) = pythonpath {
                    let pythonpath = workspace::backend_pythonpath(path)?;
                    script.push_str(&format!(
                        "set \"PYTHONPATH={}\"\r\n",
                        pythonpath.to_string_lossy()
                    ));
                }
                script.push_str(&format!(
                    "{} -m saber_foundry %*\r\n",
                    windows_quote(interpreter)
                ));
            }
            workspace::BackendProcess::RustCli { executable } => {
                script.push_str(&format!(
                    "{} %*\r\n",
                    windows_quote(&executable.to_string_lossy())
                ));
            }
        }
        fs::write(dir.join("saber.cmd"), script)
            .map_err(|error| format!("cannot write saber shim: {error}"))?;
    }

    #[cfg(not(target_os = "windows"))]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut script = String::from("#!/bin/sh\n");
        match &backend.process {
            workspace::BackendProcess::Python {
                interpreter,
                pythonpath,
            } => {
                if let Some(path) = pythonpath {
                    let pythonpath = workspace::backend_pythonpath(path)?;
                    script.push_str(&format!(
                        "PYTHONPATH={} export PYTHONPATH\n",
                        shell_quote(&pythonpath.to_string_lossy())
                    ));
                }
                script.push_str(&format!(
                    "exec {} -m saber_foundry \"$@\"\n",
                    shell_quote(interpreter)
                ));
            }
            workspace::BackendProcess::RustCli { executable } => {
                script.push_str(&format!(
                    "exec {} \"$@\"\n",
                    shell_quote(&executable.to_string_lossy())
                ));
            }
        }
        let path = dir.join("saber");
        fs::write(&path, script).map_err(|error| format!("cannot write saber shim: {error}"))?;
        let mut permissions = fs::metadata(&path)
            .map_err(|error| format!("cannot inspect saber shim: {error}"))?
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&path, permissions)
            .map_err(|error| format!("cannot make saber shim executable: {error}"))?;
    }

    Ok(dir)
}

fn terminal_path(shim_dir: &Path) -> Result<std::ffi::OsString, String> {
    let mut paths = vec![shim_dir.to_path_buf()];
    if let Some(existing) = env::var_os("PATH") {
        paths.extend(env::split_paths(&existing));
    }
    // GUI launches can inherit a minimal PATH; keep standard system locations
    // available so shell rc files and tools like fish/dbus-* resolve.
    for directory in [
        "/usr/local/bin",
        "/usr/bin",
        "/bin",
        "/usr/local/sbin",
        "/usr/sbin",
        "/sbin",
    ] {
        let candidate = PathBuf::from(directory);
        if candidate.is_dir() && !paths.iter().any(|existing| existing == &candidate) {
            paths.push(candidate);
        }
    }
    env::join_paths(paths).map_err(|error| format!("cannot build terminal PATH: {error}"))
}

#[cfg(target_os = "windows")]
fn default_shell() -> String {
    env::var("COMSPEC")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "cmd.exe".to_string())
}

#[cfg(not(target_os = "windows"))]
fn default_shell() -> String {
    if let Ok(shell) = env::var("SHELL") {
        let trimmed = shell.trim();
        if !trimmed.is_empty() && Path::new(trimmed).is_file() {
            return trimmed.to_string();
        }
    }
    if Path::new("/bin/bash").is_file() {
        "/bin/bash".to_string()
    } else {
        "/bin/sh".to_string()
    }
}

fn decode_utf8_chunk(pending: &mut Vec<u8>, bytes: &[u8]) -> String {
    pending.extend_from_slice(bytes);
    let mut output = String::new();
    loop {
        let error = match std::str::from_utf8(pending) {
            Ok(text) => {
                output.push_str(text);
                pending.clear();
                break;
            }
            Err(error) => error,
        };
        let valid = error.valid_up_to();
        let invalid = error.error_len();
        if valid > 0 {
            if let Ok(text) = std::str::from_utf8(&pending[..valid]) {
                output.push_str(text);
            }
            pending.drain(..valid);
        }
        match invalid {
            Some(length) => {
                output.push('\u{FFFD}');
                pending.drain(..length);
            }
            None => break,
        }
    }
    output
}

fn emit_output(emitter: &TerminalEmitter, session_id: &str, data: &str) {
    if data.is_empty() {
        return;
    }
    emitter(TerminalEvent::Output {
        session_id: session_id.to_string(),
        data: data.to_string(),
    });
}

fn emit_exit(emitter: &TerminalEmitter, session_id: &str, exit_code: Option<i32>, success: bool) {
    emitter(TerminalEvent::Exit {
        session_id: session_id.to_string(),
        exit_code,
        success,
    });
}

impl TerminalManager {
    pub fn open(
        &self,
        root: &str,
        cols: u16,
        rows: u16,
        emitter: TerminalEmitter,
    ) -> Result<TerminalOpenResult, String> {
        self.open_with_shell(root, cols, rows, emitter, None)
    }

    pub fn open_with_shell(
        &self,
        root: &str,
        cols: u16,
        rows: u16,
        emitter: TerminalEmitter,
        shell_override: Option<String>,
    ) -> Result<TerminalOpenResult, String> {
        let root_path = fs::canonicalize(root)
            .map_err(|error| format!("cannot open project '{root}': {error}"))?;
        if !root_path.is_dir() {
            return Err(format!(
                "project path is not a directory: {}",
                root_path.display()
            ));
        }

        let shim_dir = write_saber_shim()?;
        let path = terminal_path(&shim_dir)?;
        let shell = shell_override
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(default_shell);

        let mut command = CommandBuilder::new(&shell);
        // Embedded terminals should not fail because an interactive rc file
        // re-execs another shell (for example `exec fish`) that needs a richer
        // terminal query response than the GPUI renderer provides.
        let shell_name = Path::new(&shell)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        if shell_name == "bash" {
            command.arg("--norc");
            command.arg("--noprofile");
        }
        command.cwd(&root_path);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("SABER_IDE", "1");
        command.env("PATH", path);
        self.spawn_prepared(root_path, cols, rows, emitter, command, shell)
    }

    /// Open a terminal session that runs one command directly (used by Run),
    /// avoiding interactive shell rc files and input races.
    pub fn open_with_command(
        &self,
        root: &str,
        cols: u16,
        rows: u16,
        emitter: TerminalEmitter,
        command_line: &str,
    ) -> Result<TerminalOpenResult, String> {
        let root_path = fs::canonicalize(root)
            .map_err(|error| format!("cannot open project '{root}': {error}"))?;
        if !root_path.is_dir() {
            return Err(format!(
                "project path is not a directory: {}",
                root_path.display()
            ));
        }
        let shim_dir = write_saber_shim()?;
        let path = terminal_path(&shim_dir)?;
        let shell = if Path::new("/bin/sh").is_file() {
            "/bin/sh".to_string()
        } else {
            default_shell()
        };
        let mut command = CommandBuilder::new(&shell);
        command.arg("-c");
        command.arg(command_line);
        command.cwd(&root_path);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("SABER_IDE", "1");
        command.env("PATH", path);
        self.spawn_prepared(root_path, cols, rows, emitter, command, shell)
    }

    fn spawn_prepared(
        &self,
        root_path: PathBuf,
        cols: u16,
        rows: u16,
        emitter: TerminalEmitter,
        command: CommandBuilder,
        shell: String,
    ) -> Result<TerminalOpenResult, String> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(clamp_size(cols, rows))
            .map_err(|error| format!("cannot create terminal: {error}"))?;

        let mut child = pair
            .slave
            .spawn_command(command)
            .map_err(|error| format!("cannot start shell '{shell}': {error}"))?;
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|error| format!("cannot read terminal output: {error}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|error| format!("cannot open terminal input: {error}"))?;
        let killer = child.clone_killer();

        let session_id = format!(
            "terminal-{}-{}",
            std::process::id(),
            NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed)
        );

        {
            let mut sessions = self
                .sessions
                .lock()
                .map_err(|_| "terminal manager lock poisoned".to_string())?;
            sessions.insert(
                session_id.clone(),
                TerminalSession {
                    master: pair.master,
                    writer,
                    killer,
                },
            );
        }

        let reader_session_id = session_id.clone();
        let reader_emitter = emitter.clone();
        thread::spawn(move || {
            let mut buffer = [0u8; 8192];
            let mut pending_utf8 = Vec::new();
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(count) => {
                        let text = decode_utf8_chunk(&mut pending_utf8, &buffer[..count]);
                        emit_output(&reader_emitter, &reader_session_id, &text);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            if !pending_utf8.is_empty() {
                emit_output(&reader_emitter, &reader_session_id, "\u{FFFD}");
            }
        });

        let wait_session_id = session_id.clone();
        let wait_emitter = emitter;
        thread::spawn(move || {
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        let exit_code = i32::try_from(status.exit_code()).ok();
                        emit_exit(&wait_emitter, &wait_session_id, exit_code, status.success());
                        break;
                    }
                    Ok(None) => thread::sleep(Duration::from_millis(30)),
                    Err(_) => {
                        emit_exit(&wait_emitter, &wait_session_id, None, false);
                        break;
                    }
                }
            }
        });

        Ok(TerminalOpenResult {
            session_id,
            shell,
            cwd: root_path.to_string_lossy().to_string(),
        })
    }

    pub fn write(&self, session_id: &str, data: &str) -> Result<(), String> {
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| "terminal manager lock poisoned".to_string())?;
        let session = sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("terminal session not found: {session_id}"))?;
        session
            .writer
            .write_all(data.as_bytes())
            .map_err(|error| format!("cannot write to terminal: {error}"))?;
        session
            .writer
            .flush()
            .map_err(|error| format!("cannot flush terminal input: {error}"))
    }

    pub fn resize(&self, session_id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let sessions = self
            .sessions
            .lock()
            .map_err(|_| "terminal manager lock poisoned".to_string())?;
        let session = sessions
            .get(session_id)
            .ok_or_else(|| format!("terminal session not found: {session_id}"))?;
        session
            .master
            .resize(clamp_size(cols, rows))
            .map_err(|error| format!("cannot resize terminal: {error}"))
    }

    pub fn close(&self, session_id: &str) -> Result<(), String> {
        let session = {
            let mut sessions = self
                .sessions
                .lock()
                .map_err(|_| "terminal manager lock poisoned".to_string())?;
            sessions.remove(session_id)
        };
        if let Some(mut session) = session {
            let _ = session.killer.kill();
            drop(session.writer);
            drop(session.master);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!("saber-terminal-test-{label}-{unique}"));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn shim_dir_is_unique_per_process() {
        let dir = saber_shim_dir();
        assert!(dir.ends_with(format!("saber-ide-bin-{}", std::process::id())));
    }

    #[test]
    fn shell_quote_handles_single_quotes() {
        assert_eq!(shell_quote("plain"), "'plain'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn preserves_utf8_split_across_chunks() {
        let mut pending = Vec::new();
        let bytes = "héllo 🚀".as_bytes();
        let mut output = String::new();
        for chunk in bytes.chunks(2) {
            output.push_str(&decode_utf8_chunk(&mut pending, chunk));
        }
        assert_eq!(output, "héllo 🚀");
        assert!(pending.is_empty());
    }

    #[test]
    fn terminal_path_includes_system_directories() {
        let path = terminal_path(Path::new("/tmp/saber-shim")).unwrap();
        let entries: Vec<String> = env::split_paths(&path)
            .map(|entry| entry.to_string_lossy().to_string())
            .collect();
        assert_eq!(entries[0], "/tmp/saber-shim");
        assert!(entries.iter().any(|entry| entry == "/usr/bin"));
        assert!(entries.iter().any(|entry| entry == "/bin"));
    }

    #[test]
    fn clamps_terminal_dimensions() {
        let tiny = clamp_size(0, 0);
        assert_eq!((tiny.cols, tiny.rows), (MIN_COLS, MIN_ROWS));
        let large = clamp_size(u16::MAX, u16::MAX);
        assert_eq!((large.cols, large.rows), (MAX_COLS, MAX_ROWS));
    }

    #[test]
    fn rejects_unknown_session_operations() {
        let manager = TerminalManager::default();
        assert!(manager.write("missing", "x").is_err());
        assert!(manager.resize("missing", 80, 24).is_err());
        assert!(manager.close("missing").is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn runs_shell_commands_through_a_pty_and_reports_exit() {
        if !crate::workspace::backend_status().ok {
            return;
        }
        let manager = TerminalManager::default();
        let root = temp_dir("pty");
        let (sender, receiver) = mpsc::channel::<TerminalEvent>();
        let emitter: TerminalEmitter = Arc::new(move |event| {
            let _ = sender.send(event);
        });
        let opened = manager
            .open_with_shell(
                root.to_string_lossy().as_ref(),
                100,
                30,
                emitter,
                Some("/bin/sh".to_string()),
            )
            .unwrap();
        assert_eq!(opened.shell, "/bin/sh");
        assert_eq!(PathBuf::from(&opened.cwd), fs::canonicalize(&root).unwrap());

        thread::sleep(Duration::from_millis(80));
        manager
            .write(
                &opened.session_id,
                "printf 'saber-terminal-%s\\n' ok; exit 7\r",
            )
            .unwrap();

        let mut output = String::new();
        let mut exit_code = None;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && exit_code.is_none() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let Ok(event) = receiver.recv_timeout(remaining) else {
                break;
            };
            match event {
                TerminalEvent::Output { session_id, data } if session_id == opened.session_id => {
                    output.push_str(&data);
                }
                TerminalEvent::Exit {
                    session_id,
                    exit_code: code,
                    ..
                } if session_id == opened.session_id => {
                    exit_code = code;
                }
                _ => {}
            }
        }
        assert!(
            output.contains("saber-terminal-ok"),
            "output was: {output:?}"
        );
        assert_eq!(exit_code, Some(7));
        manager.close(&opened.session_id).unwrap();
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn runs_one_shot_command_through_a_pty() {
        let manager = TerminalManager::default();
        let root = temp_dir("command");
        let (sender, receiver) = mpsc::channel::<TerminalEvent>();
        let emitter: TerminalEmitter = Arc::new(move |event| {
            let _ = sender.send(event);
        });
        let opened = manager
            .open_with_command(
                root.to_string_lossy().as_ref(),
                100,
                24,
                emitter,
                "printf 'one-shot-%s\\n' ok; exit 5",
            )
            .unwrap();
        let mut output = String::new();
        let mut exit_code = None;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && exit_code.is_none() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let Ok(event) = receiver.recv_timeout(remaining) else {
                break;
            };
            match event {
                TerminalEvent::Output { session_id, data } if session_id == opened.session_id => {
                    output.push_str(&data);
                }
                TerminalEvent::Exit {
                    session_id,
                    exit_code: code,
                    ..
                } if session_id == opened.session_id => {
                    exit_code = code;
                }
                _ => {}
            }
        }
        assert!(output.contains("one-shot-ok"), "output was: {output:?}");
        assert_eq!(exit_code, Some(5));
        manager.close(&opened.session_id).unwrap();
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn exposes_a_saber_shim_on_the_terminal_path() {
        if !crate::workspace::backend_status().ok {
            return;
        }
        let manager = TerminalManager::default();
        let root = temp_dir("shim");
        let (sender, receiver) = mpsc::channel::<TerminalEvent>();
        let emitter: TerminalEmitter = Arc::new(move |event| {
            let _ = sender.send(event);
        });
        let opened = manager
            .open_with_shell(
                root.to_string_lossy().as_ref(),
                100,
                30,
                emitter,
                Some("/bin/sh".to_string()),
            )
            .unwrap();
        thread::sleep(Duration::from_millis(80));
        manager
            .write(
                &opened.session_id,
                "saber --help; printf 'shim-done\\n'; exit\r",
            )
            .unwrap();
        let mut output = String::new();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut exited = false;
        while Instant::now() < deadline && !exited {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let Ok(event) = receiver.recv_timeout(remaining) else {
                break;
            };
            match event {
                TerminalEvent::Output { session_id, data } if session_id == opened.session_id => {
                    output.push_str(&data);
                }
                TerminalEvent::Exit { session_id, .. } if session_id == opened.session_id => {
                    exited = true;
                }
                _ => {}
            }
        }
        assert!(output.contains("usage: saber"), "output was: {output:?}");
        assert!(output.contains("shim-done"), "output was: {output:?}");
        manager.close(&opened.session_id).unwrap();
        let _ = fs::remove_dir_all(&root);
    }
}
