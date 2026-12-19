//! The control socket's server side: reads one request line, answers one response line.

use super::wire::ControlResponse;
use crate::process::Shared;
use serde_json::Value;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
use zeroize::Zeroizing;

/// Requests larger than this are refused. Fixed, not a setting (J-274): it bounds what any
/// local caller can make the supervisor buffer, and the largest real request (a typed text or
/// a file list) is far smaller.
const MAX_REQUEST: usize = 1 << 20;

pub(crate) async fn serve_connection(stream: tokio::net::UnixStream, shared: Arc<Shared>) {
    let (read, mut write) = stream.into_split();
    let mut reader = tokio::io::BufReader::new(read);
    // A request may carry a handed-over site's cookies: wiped when the connection ends.
    let mut line = Zeroizing::new(String::new());
    loop {
        line.clear();
        // Never buffers more than the limit, however long the line a caller sends.
        let mut bounded = (&mut reader).take(MAX_REQUEST as u64 + 1);
        match bounded.read_line(&mut line).await {
            Ok(0) | Err(_) => return,
            Ok(_) => (),
        }
        let too_large = line.len() > MAX_REQUEST;
        let response = if too_large {
            ControlResponse::Err("request too large".into())
        } else {
            match serde_json::from_str::<Value>(&line) {
                Err(_) => ControlResponse::Err("invalid request".into()),
                Ok(request) => {
                    let mut ops = shared.ops.lock().await;
                    match ops.execute(&shared, &request).await {
                        Ok(result) => ControlResponse::Ok(result),
                        Err(error) => ControlResponse::Err(format!("{error:#}")),
                    }
                }
            }
        };
        let Ok(mut out) = serde_json::to_string(&response) else {
            return;
        };
        out.push('\n');
        // The rest of an oversized line is not a request: the connection ends with the answer.
        if write.write_all(out.as_bytes()).await.is_err() || too_large {
            return;
        }
    }
}
