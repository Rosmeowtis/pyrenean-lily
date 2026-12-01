//! `rgx --serve` 的 stdio 客户端：照 docs/rgx-serve-protocol.md 分帧。
//!
//! 一条查询 = 一行 JSON argv 进 stdin；应答 = begin 帧 + 原始正文 + end 帧出 stdout。
//! 正文是字节、不保证以换行结尾，因此结束位置靠在字节流里搜 end 帧确定，不按行切。

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use serde_json::Value;

pub enum Event {
    /// 正文里的一整行。按字节留存到上层再解析。
    Body(String),
    /// 一条查询结束。status 见协议 §4.2：0 命中 / 1 无命中 / 2 出错。
    Done { status: i32, error: Option<String> },
    /// 进程级故障：服务器起不来，或中途退出。
    Fatal(String),
}

pub struct Serve {
    child: Child,
    requests: Sender<Vec<String>>,
    pub events: Receiver<Event>,
}

impl Drop for Serve {
    fn drop(&mut self) {
        // 协议没有取消消息，唯一的停法就是收掉进程
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Serve {
    pub fn start(exe: &Path) -> Result<Serve, String> {
        let mut child = Command::new(exe)
            .arg("--serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .no_console_window()
            .spawn()
            .map_err(|e| format!("无法启动 {}: {e}", exe.display()))?;

        let stdin = child.stdin.take().ok_or("子进程 stdin 不可用")?;
        let stdout = child.stdout.take().ok_or("子进程 stdout 不可用")?;
        let stderr = child.stderr.take().ok_or("子进程 stderr 不可用")?;

        let mut reader = BufReader::with_capacity(64 * 1024, stdout);
        let tag = read_ready_tag(&mut reader, exe).inspect_err(|_| {
            let _ = child.kill();
        })?;

        let (requests, incoming) = channel::<Vec<String>>();
        let (events_out, events) = channel::<Event>();

        thread::spawn(move || drain_stderr(stderr));
        thread::spawn(move || session(stdin, reader, tag, incoming, events_out));

        Ok(Serve {
            child,
            requests,
            events,
        })
    }

    pub fn send(&self, argv: Vec<String>) -> Result<(), String> {
        self.requests
            .send(argv)
            .map_err(|_| "serve 线程已退出".to_string())
    }

    pub fn try_next(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }
}

fn read_ready_tag(reader: &mut BufReader<ChildStdout>, exe: &Path) -> Result<String, String> {
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| format!("读 ready 帧失败: {e}"))?;
    let frame: Value = serde_json::from_str(line.trim()).map_err(|_| {
        format!(
            "{} 不是 rgx 的 --serve 服务器（首行: {}）",
            exe.display(),
            line.trim()
        )
    })?;
    if frame.get("rgx").and_then(Value::as_str) != Some("ready") {
        return Err(format!(
            "{} 的首帧不是 ready: {}",
            exe.display(),
            line.trim()
        ));
    }
    frame
        .get("tag")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "ready 帧缺 tag".to_string())
}

fn session(
    mut stdin: ChildStdin,
    mut reader: BufReader<ChildStdout>,
    tag: String,
    incoming: Receiver<Vec<String>>,
    events: Sender<Event>,
) {
    let mut seq: u64 = 0;
    while let Ok(argv) = incoming.recv() {
        seq += 1;
        let Ok(mut line) = serde_json::to_string(&argv) else {
            let _ = events.send(Event::Fatal("查询参数无法序列化".into()));
            return;
        };
        line.push('\n');
        if stdin.write_all(line.as_bytes()).is_err() || stdin.flush().is_err() {
            let _ = events.send(Event::Fatal("写入 rgx stdin 失败（进程可能已退出）".into()));
            return;
        }
        if let Err(err) = read_answer(&mut reader, seq, &tag, &events) {
            let _ = events.send(Event::Fatal(err));
            return;
        }
    }
}

fn read_answer(
    reader: &mut BufReader<ChildStdout>,
    seq: u64,
    tag: &str,
    events: &Sender<Event>,
) -> Result<(), String> {
    let marker = format!("{{\"rgx\":\"end\",\"seq\":{seq},\"tag\":\"{tag}\"");
    let marker = marker.as_bytes();
    let mut pending: Vec<u8> = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];

    loop {
        if let Some(pos) = find(&pending, marker) {
            // end 帧之后还有 status / matched，等它自己的行尾到齐
            if let Some(nl) = pending[pos..].iter().position(|&b| b == b'\n') {
                emit_body(&pending[..pos], events);
                finish_frame(&pending[pos..pos + nl], events);
                return Ok(());
            }
        } else {
            // 保留了 marker.len()-1 个字节，避免把半个 end 帧当成正文
            let limit = pending.len().saturating_sub(marker.len().saturating_sub(1));
            if let Some(nl) = pending[..limit].iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = pending.drain(..=nl).collect();
                emit_body(&line, events);
                continue;
            }
        }

        let read = reader
            .read(&mut chunk)
            .map_err(|e| format!("读 rgx stdout 失败: {e}"))?;
        if read == 0 {
            let _ = events.send(Event::Done {
                status: 2,
                error: Some("rgx 进程提前退出".into()),
            });
            return Err("rgx 进程提前退出".into());
        }
        pending.extend_from_slice(&chunk[..read]);
    }
}

/// begin 帧不是正文；正文按整行送出，末尾不带换行的残段在收尾时一起送。
/// begin 帧不是正文；正文按行送出（一段缓冲区里可能有好几行记录）。
fn emit_body(bytes: &[u8], events: &Sender<Event>) {
    for line in bytes.split(|&b| b == b'\n') {
        if line.is_empty() {
            continue;
        }
        let text = String::from_utf8_lossy(line);
        let is_frame = text
            .strip_prefix("{\"rgx\":\"")
            .is_some_and(|rest| rest.starts_with("begin\""));
        if !is_frame {
            let _ = events.send(Event::Body(text.into_owned()));
        }
    }
}

fn finish_frame(frame: &[u8], events: &Sender<Event>) {
    let text = String::from_utf8_lossy(frame);
    let parsed: Option<Value> = serde_json::from_str(text.trim()).ok();
    let (status, error) = match parsed {
        Some(v) => (
            v.get("status").and_then(Value::as_i64).unwrap_or(2) as i32,
            v.get("error").and_then(Value::as_str).map(str::to_owned),
        ),
        None => (2, Some(format!("无法解析 end 帧: {}", text.trim()))),
    };
    let _ = events.send(Event::Done { status, error });
}

/// stderr 不属于协议，但必须一直排空：写满管道会让服务器卡在写诊断上。
fn drain_stderr(mut stderr: ChildStderr) {
    let mut sink = Vec::new();
    let _ = stderr.read_to_end(&mut sink);
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(windows)]
pub(crate) trait NoConsoleWindow {
    fn no_console_window(&mut self) -> &mut Self;
}

#[cfg(windows)]
impl NoConsoleWindow for Command {
    fn no_console_window(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        self.creation_flags(CREATE_NO_WINDOW)
    }
}

#[cfg(not(windows))]
pub(crate) trait NoConsoleWindow {
    fn no_console_window(&mut self) -> &mut Self;
}

#[cfg(not(windows))]
impl NoConsoleWindow for Command {
    fn no_console_window(&mut self) -> &mut Self {
        self
    }
}
