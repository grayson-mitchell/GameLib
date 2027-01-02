//! Debug builds only (`#[cfg(debug_assertions)]` at the `mod` line): lets a test script run JavaScript in the main page
//! and read the answer, so live checks can be driven without a person (spike 100).
//!
//! Off unless `GAMELIB_DRIVE_PORT` and `GAMELIB_DRIVE_TOKEN` are both set. It listens on 127.0.0.1 only and drops any
//! request that does not open with the token, because whoever can talk to it can do what the page can.
//!
//! One request per connection: the token line, then the script until the client closes its writing half. The answer is
//! the script's value as JSON. An evaluation cannot wait for a promise, so the client stores a result on `window` and
//! asks again.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::Duration;

use tauri::Manager;

const MIN_TOKEN: usize = 16;
const MAX_REQUEST: u64 = 1024 * 1024;
const ANSWER_LIMIT: Duration = Duration::from_secs(10);

/// The script of a request whose first line is `token`.
fn script_of<'a>(request: &'a str, token: &str) -> Option<&'a str> {
    let (first, script) = request.split_once('\n')?;
    (token.len() >= MIN_TOKEN && first == token).then_some(script)
}

pub fn start(app: &tauri::AppHandle) {
    let (Ok(port), Ok(token)) = (
        std::env::var("GAMELIB_DRIVE_PORT"),
        std::env::var("GAMELIB_DRIVE_TOKEN"),
    ) else {
        return;
    };
    let Ok(port) = port.parse::<u16>() else {
        crate::shell_log("WARN: dev drive: GAMELIB_DRIVE_PORT is not a port");
        return;
    };
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
        Ok(listener) => listener,
        Err(error) => {
            let kind = error.kind();
            crate::shell_log(&format!("WARN: dev drive: cannot listen: {kind}"));
            return;
        }
    };
    crate::shell_log("dev drive: listening for a test script (debug build)");
    let app = app.clone();
    // Holds no shutdown registrant: it has no work to finish, and ends with the process.
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = answer(&app, stream, &token);
        }
    });
}

fn answer(app: &tauri::AppHandle, mut stream: TcpStream, token: &str) -> std::io::Result<()> {
    stream.set_read_timeout(Some(ANSWER_LIMIT))?;
    let mut request = String::new();
    (&stream).take(MAX_REQUEST).read_to_string(&mut request)?;
    let Some(script) = script_of(&request, token) else {
        return Ok(());
    };
    let (send, receive) = mpsc::channel();
    // Not `get_webview_window`: that finds nothing any more once a store page has been open.
    let evaluated = app
        .get_webview(crate::MAIN_WINDOW_LABEL)
        .is_some_and(|page| {
            page.eval_with_callback(script, move |value| {
                let _ = send.send(value);
            })
            .is_ok()
        });
    let value = evaluated
        .then(|| receive.recv_timeout(ANSWER_LIMIT).ok())
        .flatten();
    // An empty answer means that the page gave none.
    stream.write_all(value.unwrap_or_default().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::script_of;

    #[test]
    fn only_a_request_with_the_token_has_a_script() {
        let token = "0123456789abcdef";
        assert_eq!(script_of("0123456789abcdef\n1+1\n2", token), Some("1+1\n2"));
        assert_eq!(script_of("wrong\n1+1", token), None);
        assert_eq!(script_of("0123456789abcdef", token), None);
        assert_eq!(script_of("\n1+1", ""), None);
    }
}
