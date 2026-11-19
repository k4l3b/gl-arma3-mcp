//! Reading this process's own RPT (`read_rpt`).
//!
//! Everything here is blocking file I/O: callers run it on a blocking task in the tokio
//! runtime, never on the game thread.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, NaiveDateTime, Timelike};

/// What the Extension knows about its own process, used to find its RPT. The real DLL fills
/// it from Windows (`ProcessFacts::current`); tests inject a temp folder and synthetic values.
#[derive(Debug, Clone)]
pub struct ProcessFacts {
    /// The full process command line.
    pub command_line: String,
    pub exe_path: PathBuf,
    pub started_at: DateTime<Local>,
    /// `%LOCALAPPDATA%`; the default RPT folder is `Arma 3` inside it.
    pub local_app_data: Option<PathBuf>,
    /// `rpt_dir` from `glmcp.toml`, already resolved.
    pub rpt_dir: Option<PathBuf>,
}

impl ProcessFacts {
    /// The facts of the running process. `rpt_dir` is left unset: it comes from `glmcp.toml`.
    pub fn current() -> Self {
        Self {
            command_line: raw_command_line(),
            exe_path: std::env::current_exe().unwrap_or_default(),
            started_at: process_start_time().unwrap_or_else(Local::now),
            local_app_data: std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
            rpt_dir: None,
        }
    }
}

/// The command line exactly as Windows holds it, quotes included (`GetCommandLineW`).
fn raw_command_line() -> String {
    use windows_sys::Win32::System::Environment::GetCommandLineW;

    // SAFETY: GetCommandLineW returns a pointer to a NUL-terminated UTF-16 string owned by the
    // process, valid for its whole lifetime; it is only read up to the terminator.
    unsafe {
        let ptr = GetCommandLineW();
        if ptr.is_null() {
            return String::new();
        }
        let len = (0..).take_while(|&i| *ptr.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }
}

/// When this process was created, from `GetProcessTimes`.
fn process_start_time() -> Option<DateTime<Local>> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: the pseudo handle of the current process is always valid, and every out
    // pointer refers to a live, writable FILETIME.
    let ok = unsafe {
        GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user)
    };
    if ok == 0 {
        return None;
    }
    // 100 ns intervals since 1601-01-01 UTC.
    let ticks = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
    let since_epoch = ticks.checked_sub(UNIX_EPOCH_TICKS)?;
    let secs = i64::try_from(since_epoch / 10_000_000).ok()?;
    let nanos = u32::try_from((since_epoch % 10_000_000) * 100).ok()?;
    DateTime::from_timestamp(secs, nanos).map(|t| t.with_timezone(&Local))
}

/// The selected lines of an RPT, ready to be sent as `Response::Rpt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RptRead {
    pub file: String,
    pub text: String,
    pub truncated: bool,
    pub notes: Vec<String>,
}

/// The filters of one `ReadRpt` request.
#[derive(Debug, Clone, Default)]
pub struct Filters {
    pub exec: Option<String>,
    pub pattern: Option<String>,
    pub lines: Option<u32>,
}

/// Finds this process's RPT and returns its selected tail. `Err` is the message for the
/// MCP server.
pub fn read_rpt(facts: &ProcessFacts, filters: &Filters) -> Result<RptRead, String> {
    let folder = rpt_folder(facts)?;
    let path = find_rpt(&folder, facts)?;
    let tail = read_tail(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let no_logs = runs_with_no_logs(&facts.command_line);
    let mut notes: Vec<String> = no_logs.then(|| NO_LOGS.to_string()).into_iter().collect();
    let (lines, exec_notes) = select(&tail, filters, no_logs)?;
    notes.extend(exec_notes);
    let (text, truncated) = cap(&lines, RESPONSE_CAP);
    Ok(RptRead { file, text, truncated, notes })
}

/// Most UTF-8 bytes of RPT text in one response.
pub const RESPONSE_CAP: usize = 64 * 1024;

/// Joins `lines` with `\n`, keeping the last ones that fit in `max` bytes. A last line longer
/// than `max` keeps its end, cut on a character boundary. `true` when anything was dropped.
fn cap(lines: &[&str], max: usize) -> (String, bool) {
    let mut kept = 0;
    let mut size = 0;
    for line in lines.iter().rev() {
        let add = line.len() + usize::from(kept > 0);
        if size + add > max {
            break;
        }
        size += add;
        kept += 1;
    }
    let truncated = kept < lines.len();
    if kept == 0 && truncated {
        let last = lines[lines.len() - 1];
        let mut from = last.len() - max;
        while !last.is_char_boundary(from) {
            from += 1;
        }
        return (last[from..].to_string(), true);
    }
    (lines[lines.len() - kept..].join("\n"), truncated)
}

/// Lines returned when the request does not say how many.
pub const DEFAULT_LINES: u32 = 200;
/// Larger `lines` values are clamped to this.
pub const MAX_LINES: u32 = 2000;

/// Note added when an Exec has a begin marker but no end marker. A runtime error aborts the
/// whole script, so the end marker is never written.
pub const NO_END_MARKER: &str = "no end marker: the Exec stopped on a Script error, is still \
    running, timed out or was cancelled; lines after begin may belong to other scripts";

/// Note for an Instance started with `-noLogs`: the engine then drops every script line,
/// `diag_log` and the Exec markers included (seen in a live game, 2026-11-19).
const NO_LOGS: &str = "this Instance runs with -noLogs; Script errors, diag_log output and \
    Exec markers are not written to the RPT";

/// Applies the filters in order: `exec`, `pattern`, then `lines`. Returns the lines and any
/// notes; `Err` when the Exec is not in the tail (under `-noLogs` it never is).
fn select<'a>(
    tail: &'a Tail,
    filters: &Filters,
    no_logs: bool,
) -> Result<(Vec<&'a str>, Vec<String>), String> {
    let mut lines: Vec<&str> = tail.lines.iter().map(String::as_str).collect();
    let mut notes = Vec::new();
    if let Some(exec) = filters.exec.as_deref() {
        let (from, to) = exec_slice(&lines, exec).ok_or_else(|| {
            if no_logs {
                format!(
                    "Exec {exec} not found: this Instance runs with -noLogs, so Exec markers \
                     are not written to the RPT"
                )
            } else if tail.whole_file {
                format!("Exec {exec} not found in this RPT")
            } else {
                let mb = SCAN_WINDOW / (1024 * 1024);
                format!("Exec {exec} not found in the last {mb} MB of the RPT")
            }
        })?;
        if to.is_none() {
            notes.push(NO_END_MARKER.to_string());
        }
        lines.truncate(to.map_or(lines.len(), |to| to + 1));
        lines.drain(..from);
    }
    if let Some(pattern) = filters.pattern.as_deref().map(str::to_lowercase) {
        lines.retain(|l| l.to_lowercase().contains(&pattern));
    }
    let keep = filters.lines.unwrap_or(DEFAULT_LINES).min(MAX_LINES) as usize;
    Ok((lines.split_off(lines.len().saturating_sub(keep)), notes))
}

/// The indexes of the last `[GLMCP] exec <id> begin` marker and of the first matching `end`
/// marker after it, if any. `None` when there is no begin marker. The marker text must match
/// what `addons/main/functions/fn_exec.sqf` writes with `diag_log`.
fn exec_slice(lines: &[&str], exec: &str) -> Option<(usize, Option<usize>)> {
    let begin = format!("[GLMCP] exec {exec} begin");
    let end = format!("[GLMCP] exec {exec} end");
    let from = lines.iter().rposition(|l| l.contains(&begin))?;
    let to = lines[from..].iter().position(|l| l.contains(&end)).map(|i| from + i);
    Some((from, to))
}

/// The folder holding the RPT: `rpt_dir` if set, else `-profiles=` from the command line
/// (relative to the exe folder), else `%LOCALAPPDATA%\Arma 3`.
fn rpt_folder(facts: &ProcessFacts) -> Result<PathBuf, String> {
    if let Some(dir) = &facts.rpt_dir {
        return Ok(dir.clone());
    }
    if let Some(profiles) = switch_value(&facts.command_line, "-profiles=") {
        let exe_dir = facts.exe_path.parent().unwrap_or(Path::new(""));
        // `join` keeps an absolute path as is.
        return Ok(exe_dir.join(profiles));
    }
    facts
        .local_app_data
        .as_ref()
        .map(|d| d.join("Arma 3"))
        .ok_or_else(|| "no RPT folder: %LOCALAPPDATA% is not set".to_string())
}

/// Whether the Instance was started with `-noLogs` (any case), the exe path excluded.
fn runs_with_no_logs(command_line: &str) -> bool {
    arguments(command_line).iter().skip(1).any(|arg| arg.eq_ignore_ascii_case("-noLogs"))
}

/// The value of the last `<name><value>` argument (`name` matched case-insensitively), the
/// exe path excluded.
fn switch_value(command_line: &str, name: &str) -> Option<String> {
    arguments(command_line).into_iter().skip(1).rev().find_map(|arg| {
        let head = arg.get(..name.len())?;
        head.eq_ignore_ascii_case(name).then(|| arg[name.len()..].to_string())
    })
}

/// Splits a command line on whitespace outside double quotes, dropping the quotes, so both
/// `"-profiles=C:\a b"` and `-profiles="C:\a b"` give `-profiles=C:\a b`.
fn arguments(command_line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_arg = false;
    let mut quoted = false;
    for c in command_line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                in_arg = true;
            }
            c if c.is_whitespace() && !quoted => {
                if in_arg {
                    args.push(std::mem::take(&mut current));
                    in_arg = false;
                }
            }
            c => {
                current.push(c);
                in_arg = true;
            }
        }
    }
    if in_arg {
        args.push(current);
    }
    args
}

/// How far before the process start time an RPT's name may be: the name has whole seconds and
/// the two clocks are read at different moments.
const START_TOLERANCE: chrono::TimeDelta = chrono::TimeDelta::seconds(1);

/// The newest `<exe stem>_YYYY-MM-DD_hh-mm-ss.rpt` in `folder` named at or after the process
/// start: one RPT per process start, so older ones belong to earlier runs, and the exe stem
/// keeps a Game client's and a Dedicated server's RPTs apart.
fn find_rpt(folder: &Path, facts: &ProcessFacts) -> Result<PathBuf, String> {
    let stem = facts.exe_path.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default();
    let prefix = format!("{}_", stem.to_lowercase());
    let started = facts.started_at.naive_local().with_nanosecond(0).unwrap_or_default();
    let earliest = started - START_TOLERANCE;
    let not_found = || format!("no RPT found in {}", folder.display());
    let entries = std::fs::read_dir(folder).map_err(|_| not_found())?;
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let stamp = name.strip_prefix(&prefix)?.strip_suffix(".rpt")?;
            let at = NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d_%H-%M-%S").ok()?;
            (at >= earliest).then(|| (at, entry.path()))
        })
        .max_by_key(|(at, _)| *at)
        .map(|(_, path)| path)
        .ok_or_else(not_found)
}

/// How much of the end of an RPT is read at most: a Dedicated server's RPT can reach hundreds
/// of MB.
pub const SCAN_WINDOW: u64 = 8 * 1024 * 1024;

/// The decoded lines at the end of an RPT.
struct Tail {
    lines: Vec<String>,
    /// The window held the whole file. When false, earlier lines exist but were not read
    /// (an Exec not found may lie before the window).
    whole_file: bool,
}

/// Reads the last `SCAN_WINDOW` bytes as lossy UTF-8 lines, CRLF or LF. A first line cut by
/// the window start is dropped.
fn read_tail(path: &Path) -> std::io::Result<Tail> {
    let mut file = open_shared(path)?;
    let len = file.metadata()?.len();
    // Mid-file, read one byte before the window too: dropping everything up to the first `\n`
    // then drops only that byte when the window starts a line, or the cut line otherwise.
    let start = len.saturating_sub(SCAN_WINDOW + 1);
    let whole_file = start == 0;
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::with_capacity((len - start) as usize);
    file.take(len - start).read_to_end(&mut bytes)?;
    if !whole_file {
        let cut = bytes.iter().position(|&b| b == b'\n').map_or(bytes.len(), |i| i + 1);
        bytes.drain(..cut);
    }
    let text = String::from_utf8_lossy(&bytes);
    let lines = text.lines().map(String::from).collect();
    Ok(Tail { lines, whole_file })
}

/// Opens the RPT for reading while the game keeps writing it: full read/write/delete sharing.
fn open_shared(path: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .open(path)
}
