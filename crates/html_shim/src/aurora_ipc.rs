//! Requests to Aurora from a game on the headless host, over the same
//! loopback IPC Aurora's own steamclient uses (one JSON line each way).

use crate::friends_overlay::OverlayRequest;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

/// `tcp:<host>:<port>[/<overlay port>]|<token>`, set by Aurora for games it
/// starts on the headless host.
pub(crate) const ENV_HOST_IPC: &str = "AURORA_HOST_IPC";

/// Where Aurora listens and the launch's token.
fn target(value: &str) -> Option<(String, String)> {
    let (pipe, token) = value.split_once('|')?;
    let addr = pipe.strip_prefix("tcp:")?;
    let addr = addr.split_once('/').map_or(addr, |(a, _)| a);
    (!addr.is_empty() && !token.is_empty()).then(|| (addr.to_string(), token.to_string()))
}

/// The request line Aurora's IPC server reads (`protocol::Envelope` with
/// `Request::Overlay`).
fn overlay_line(token: &str, pid: u32, req: &OverlayRequest) -> String {
    format!(
        "{{\"token\":{},\"pid\":{pid},\"req\":{{\"t\":\"Overlay\",\"dialog\":{},\"target\":{}}}}}\n",
        json_string(token),
        json_string(&req.dialog),
        json_string(&req.target)
    )
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Aurora started this game and wants its overlay requests.
pub(crate) fn enabled() -> bool {
    std::env::var(ENV_HOST_IPC).ok().as_deref().and_then(target).is_some()
}

/// Ask Aurora to open its overlay; never blocks the game.
pub(crate) fn send_overlay(req: OverlayRequest) {
    #[cfg(test)]
    if let Some(sent) = RECORDED.lock().unwrap().as_mut() {
        sent.push(req);
        return;
    }
    let Some((addr, token)) = std::env::var(ENV_HOST_IPC).ok().as_deref().and_then(target) else {
        crate::trace_log(format_args!("overlay request {:?}: no Aurora IPC", req.dialog));
        return;
    };
    std::thread::spawn(move || {
        let line = overlay_line(&token, std::process::id(), &req);
        let sent = exchange(&addr, &line);
        // The dialog only: targets can hold server passwords.
        crate::trace_log(format_args!("overlay request {:?}: {:?}", req.dialog, sent.map(|_| ())));
    });
}

fn exchange(addr: &str, line: &str) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(addr)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.write_all(line.as_bytes())?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply)?;
    Ok(reply)
}

#[cfg(test)]
static RECORDED: std::sync::Mutex<Option<Vec<OverlayRequest>>> = std::sync::Mutex::new(None);

#[cfg(test)]
pub(crate) fn record_for_tests() {
    RECORDED.lock().unwrap().get_or_insert_with(Vec::new);
}

#[cfg(test)]
pub(crate) fn recorded() -> Vec<OverlayRequest> {
    RECORDED.lock().unwrap().clone().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_address_and_token_aurora_sets() {
        assert_eq!(target("tcp:127.0.0.1:4100/4101|abc"), Some(("127.0.0.1:4100".into(), "abc".into())));
        assert_eq!(target("tcp:127.0.0.1:4100|abc"), Some(("127.0.0.1:4100".into(), "abc".into())));
        assert_eq!(target("/run/pipe|abc"), None);
        assert_eq!(target("tcp:127.0.0.1:4100|"), None);
    }

    #[test]
    fn writes_the_envelope_aurora_reads() {
        let req = OverlayRequest { dialog: "user:steamid".into(), target: "say \"hi\"\n".into() };
        assert_eq!(
            overlay_line("tok", 9, &req),
            "{\"token\":\"tok\",\"pid\":9,\"req\":{\"t\":\"Overlay\",\"dialog\":\"user:steamid\",\"target\":\"say \\\"hi\\\"\\u000a\"}}\n"
        );
    }
}
