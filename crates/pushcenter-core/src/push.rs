// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! Real-time WebSocket connection to Pushover.
//!
//! After connecting the client sends `login:<device id>:<secret>\n`. The
//! server then sends single-byte frames:
//!
//! | byte | meaning                                               |
//! |------|-------------------------------------------------------|
//! | `#`  | keep-alive                                            |
//! | `!`  | new message: download and delete                      |
//! | `R`  | reload: drop the connection and reconnect             |
//! | `E`  | permanent error: do not reconnect, user must sign in  |
//! | `A`  | device logged in elsewhere: do not reconnect          |

use crate::error::Result;
use crate::model::Session;
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

pub const DEFAULT_PUSH_URL: &str = "wss://client.pushover.net/push";

/// How long to wait without any frame before treating the connection as
/// dead. Pushover sends keep-alives regularly; the interval is not
/// documented, so this is generous.
pub const DEFAULT_KEEPALIVE_TIMEOUT: Duration = Duration::from_secs(150);

/// A frame byte from the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    KeepAlive,
    NewMessage,
    Reload,
    Error,
    LoggedInElsewhere,
    Unknown(u8),
}

impl Frame {
    pub fn from_byte(b: u8) -> Self {
        match b {
            b'#' => Frame::KeepAlive,
            b'!' => Frame::NewMessage,
            b'R' => Frame::Reload,
            b'E' => Frame::Error,
            b'A' => Frame::LoggedInElsewhere,
            other => Frame::Unknown(other),
        }
    }
}

/// Why a connection ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEnd {
    /// `R`: reconnect now.
    Reload,
    /// `E`: permanent problem; ask the user to sign in again.
    PermanentError,
    /// `A`: this device was logged in from another session.
    LoggedInElsewhere,
    /// The server closed the socket.
    Closed,
    /// No frame for longer than the keep-alive timeout.
    KeepAliveTimeout,
}

impl SessionEnd {
    /// Whether the client may reconnect automatically.
    pub fn may_reconnect(self) -> bool {
        !matches!(
            self,
            SessionEnd::PermanentError | SessionEnd::LoggedInElsewhere
        )
    }
}

/// Something the caller must act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushEvent {
    /// At least one new message is waiting; run a sync.
    NewMessages,
    /// The connection is over.
    Ended(SessionEnd),
}

pub struct PushConnection {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    keepalive_timeout: Duration,
    /// Frames already received but not yet returned.
    pending: std::collections::VecDeque<Frame>,
    /// Set once any valid frame arrived, i.e. the login was accepted.
    healthy: bool,
}

impl PushConnection {
    /// Connect and send the login line.
    pub async fn connect(
        url: &str,
        session: &Session,
        keepalive_timeout: Duration,
    ) -> Result<Self> {
        let (mut ws, _resp) = connect_async(url).await?;
        let login = format!("login:{}:{}\n", session.device_id, session.secret);
        ws.send(WsMessage::text(login)).await?;
        Ok(Self {
            ws,
            keepalive_timeout,
            pending: Default::default(),
            healthy: false,
        })
    }

    /// True once the server has sent at least one non-error frame, which
    /// means it accepted the login.
    pub fn is_healthy(&self) -> bool {
        self.healthy
    }

    /// Wait for the next event. Keep-alives are absorbed here.
    pub async fn next_event(&mut self) -> Result<PushEvent> {
        loop {
            if let Some(frame) = self.pending.pop_front() {
                match frame {
                    Frame::KeepAlive => self.healthy = true,
                    Frame::NewMessage => {
                        self.healthy = true;
                        // Several `!` in a row need only one sync.
                        while self.pending.front() == Some(&Frame::NewMessage) {
                            self.pending.pop_front();
                        }
                        return Ok(PushEvent::NewMessages);
                    }
                    Frame::Reload => return Ok(self.end(SessionEnd::Reload).await),
                    Frame::Error => return Ok(self.end(SessionEnd::PermanentError).await),
                    Frame::LoggedInElsewhere => {
                        return Ok(self.end(SessionEnd::LoggedInElsewhere).await);
                    }
                    Frame::Unknown(b) => {
                        tracing::debug!(byte = b, "ignoring unknown push frame");
                    }
                }
                continue;
            }

            let next = tokio::time::timeout(self.keepalive_timeout, self.ws.next()).await;
            let msg = match next {
                Err(_) => return Ok(self.end(SessionEnd::KeepAliveTimeout).await),
                Ok(None) => return Ok(PushEvent::Ended(SessionEnd::Closed)),
                Ok(Some(msg)) => msg?,
            };
            let bytes: Vec<u8> = match msg {
                WsMessage::Binary(b) => b.to_vec(),
                WsMessage::Text(t) => t.as_bytes().to_vec(),
                WsMessage::Close(_) => return Ok(PushEvent::Ended(SessionEnd::Closed)),
                // Pings are answered by tungstenite itself.
                WsMessage::Ping(_) | WsMessage::Pong(_) | WsMessage::Frame(_) => continue,
            };
            self.pending.extend(
                bytes
                    .into_iter()
                    .filter(|b| !b.is_ascii_whitespace())
                    .map(Frame::from_byte),
            );
        }
    }

    async fn end(&mut self, why: SessionEnd) -> PushEvent {
        let _ = self.ws.close(None).await;
        PushEvent::Ended(why)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_bytes() {
        assert_eq!(Frame::from_byte(b'#'), Frame::KeepAlive);
        assert_eq!(Frame::from_byte(b'!'), Frame::NewMessage);
        assert_eq!(Frame::from_byte(b'R'), Frame::Reload);
        assert_eq!(Frame::from_byte(b'E'), Frame::Error);
        assert_eq!(Frame::from_byte(b'A'), Frame::LoggedInElsewhere);
        assert_eq!(Frame::from_byte(b'?'), Frame::Unknown(b'?'));
    }

    #[test]
    fn reconnect_policy() {
        assert!(SessionEnd::Reload.may_reconnect());
        assert!(SessionEnd::Closed.may_reconnect());
        assert!(SessionEnd::KeepAliveTimeout.may_reconnect());
        assert!(!SessionEnd::PermanentError.may_reconnect());
        assert!(!SessionEnd::LoggedInElsewhere.may_reconnect());
    }
}
