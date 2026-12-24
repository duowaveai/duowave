//! The agent machine's line over one pipe (docs/plans/own-agent/agent-on-windows-linux.md, stage 3.2). A machine on a
//! Mac or on Linux has a socket for each of the line's ports. A container with no network has one pipe only, the input
//! and output of a process in it. Here many connections go over that pipe, each begun from either end and named by its
//! port (agent-box/README.md, «The machine's line»).
//!
//! The same code stands at both ends: DuoWave's (crates/duowave-pc/src/own_agent/machine_wslc.rs) and the box's
//! (`main.rs`, /duowave/line in the image). It needs only a stream of bytes each way, so a machine's console port would
//! do as well as a process's pipes.
//!
//! On the wire: yamux, and in each of its streams first the port, two bytes, the high one first.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use futures::{AsyncReadExt, AsyncWriteExt};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{mpsc, oneshot};
use tokio_util::compat::{Compat, FuturesAsyncReadCompatExt, TokioAsyncReadCompatExt};

/// Which end of the pipe this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// DuoWave's.
    DuoWave,
    /// The box's.
    Box,
}

/// Connections at a time, both ways together. The agent's browser opens a hundred on a heavy page.
const STREAMS: usize = 1024;

/// One connection of the line.
pub struct Stream(Compat<yamux::Stream>);

impl AsyncRead for Stream {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().0).poll_read(cx, buf)
    }
}

impl AsyncWrite for Stream {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().0).poll_write(cx, buf)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().0).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().0).poll_shutdown(cx)
    }
}

type Asked = oneshot::Sender<io::Result<yamux::Stream>>;

/// This end of the line, to open connections with. The line ends with its last copy.
#[derive(Clone)]
pub struct Line {
    asks: mpsc::UnboundedSender<Asked>,
}

/// Connections the other end opened: the port, and the connection. It ends with the line.
pub type Incoming = mpsc::UnboundedReceiver<(u16, Stream)>;

fn gone() -> io::Error {
    io::Error::new(io::ErrorKind::NotConnected, "the line has ended")
}

impl Line {
    /// The line over `pipe` (in a Tokio runtime).
    pub fn over<P>(pipe: P, end: End) -> (Line, Incoming)
    where
        P: AsyncRead + AsyncWrite + Send + Unpin + 'static,
    {
        let mut config = yamux::Config::default();
        config.set_max_num_streams(STREAMS);
        // 256 KB for each connection and more where one is fast: the whole stays under this.
        config.set_max_connection_receive_window(Some(STREAMS * 256 * 1024));
        let mode = match end {
            End::DuoWave => yamux::Mode::Client,
            End::Box => yamux::Mode::Server,
        };
        let (asks, asked) = mpsc::unbounded_channel();
        let (came, incoming) = mpsc::unbounded_channel();
        tokio::spawn(drive(yamux::Connection::new(pipe.compat(), config, mode), asked, came));
        (Line { asks }, incoming)
    }

    /// A connection to the other end's `port`.
    pub async fn open(&self, port: u16) -> io::Result<Stream> {
        let (tx, rx) = oneshot::channel();
        self.asks.send(tx).map_err(|_| gone())?;
        let mut stream = rx.await.map_err(|_| gone())??;
        stream.write_all(&port.to_be_bytes()).await?;
        stream.flush().await?;
        Ok(Stream(stream.compat()))
    }

    /// Whether the line still runs.
    pub fn is_open(&self) -> bool {
        !self.asks.is_closed()
    }
}

/// The connection's own work: whatever its streams do happens only while this is polled.
async fn drive<T>(
    mut connection: yamux::Connection<T>,
    mut asked: mpsc::UnboundedReceiver<Asked>,
    came: mpsc::UnboundedSender<(u16, Stream)>,
) where
    T: futures::AsyncRead + futures::AsyncWrite + Send + Unpin + 'static,
{
    enum Next {
        Came(yamux::Stream),
        Opened(Asked, io::Result<yamux::Stream>),
        Ended,
    }
    let mut waiting: Option<Asked> = None;
    loop {
        let next = std::future::poll_fn(|cx| {
            if waiting.is_none() {
                match asked.poll_recv(cx) {
                    Poll::Ready(Some(asked)) => waiting = Some(asked),
                    // Nobody opens a connection any more and nobody holds the line.
                    Poll::Ready(None) => return Poll::Ready(Next::Ended),
                    Poll::Pending => {}
                }
            }
            if waiting.is_some() {
                if let Poll::Ready(opened) = connection.poll_new_outbound(cx) {
                    let asked = waiting.take().expect("asked for");
                    return Poll::Ready(Next::Opened(asked, opened.map_err(io::Error::other)));
                }
            }
            match connection.poll_next_inbound(cx) {
                Poll::Ready(Some(Ok(stream))) => Poll::Ready(Next::Came(stream)),
                Poll::Ready(Some(Err(_)) | None) => Poll::Ready(Next::Ended),
                Poll::Pending => Poll::Pending,
            }
        })
        .await;
        match next {
            Next::Opened(asked, opened) => {
                let _ = asked.send(opened);
            }
            Next::Came(mut stream) => {
                let came = came.clone();
                tokio::spawn(async move {
                    let mut port = [0u8; 2];
                    if stream.read_exact(&mut port).await.is_ok() {
                        let _ = came.send((u16::from_be_bytes(port), Stream(stream.compat())));
                    }
                });
            }
            Next::Ended => break,
        }
    }
    let _ = std::future::poll_fn(|cx| connection.poll_close(cx)).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    fn bytes(len: usize) -> Vec<u8> {
        (0..len).map(|at| (at * 31 % 251) as u8).collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn both_ends_open_connections_by_their_port() {
        let (ours, theirs) = tokio::io::duplex(8 * 1024);
        let (duowave, mut to_duowave) = Line::over(ours, End::DuoWave);
        let (the_box, mut to_box) = Line::over(theirs, End::Box);

        let mut call = the_box.open(7781).await.unwrap();
        call.write_all(b"model?").await.unwrap();
        let (port, mut taken) = to_duowave.recv().await.unwrap();
        assert_eq!(port, 7781);
        let mut heard = [0u8; 6];
        taken.read_exact(&mut heard).await.unwrap();
        assert_eq!(&heard, b"model?");

        let mut word = duowave.open(1024).await.unwrap();
        word.write_all(b"ping\n").await.unwrap();
        let (port, mut taken) = to_box.recv().await.unwrap();
        assert_eq!(port, 1024);
        taken.write_all(b"pong\n").await.unwrap();
        taken.shutdown().await.unwrap();
        let mut answer = String::new();
        word.read_to_string(&mut answer).await.unwrap();
        assert_eq!(answer, "pong\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn much_goes_through_whole_and_a_reader_that_waits_holds_back_no_other() {
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        let (duowave, mut to_duowave) = Line::over(ours, End::DuoWave);
        let (_the_box, mut to_box) = Line::over(theirs, End::Box);
        let sent = bytes(20 << 20);

        // One connection nobody reads at the other end: it fills its own window and stops there.
        let mut stuck = duowave.open(1).await.unwrap();
        let (_, _unread) = to_box.recv().await.unwrap();
        let filling = tokio::spawn(async move { stuck.write_all(&bytes(64 << 20)).await });

        let mut out = duowave.open(8642).await.unwrap();
        let (_, mut taken) = to_box.recv().await.unwrap();
        let echo = tokio::spawn(async move {
            let mut whole = Vec::new();
            taken.read_to_end(&mut whole).await.unwrap();
            taken.write_all(&whole).await.unwrap();
            taken.shutdown().await.unwrap();
        });
        out.write_all(&sent).await.unwrap();
        // A half closed: the other way still brings the answer.
        out.shutdown().await.unwrap();
        let mut back = Vec::new();
        out.read_to_end(&mut back).await.unwrap();
        assert!(back == sent, "20 MB there and back, the same bytes");
        echo.await.unwrap();
        assert!(!filling.is_finished());
        filling.abort();
        assert!(to_duowave.try_recv().is_err());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_line_ends_with_its_pipe() {
        let (ours, theirs) = tokio::io::duplex(1024);
        let (duowave, mut to_duowave) = Line::over(ours, End::DuoWave);
        drop(theirs);
        assert!(to_duowave.recv().await.is_none());
        for _ in 0..100 {
            if !duowave.is_open() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(!duowave.is_open());
        assert!(duowave.open(1024).await.is_err());
    }
}
