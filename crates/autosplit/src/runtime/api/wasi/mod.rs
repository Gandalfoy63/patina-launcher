use std::{
    collections::VecDeque,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{self, AtomicUsize},
    },
    task::{Context, Poll},
};

use tokio::io::{self, AsyncWrite};
use wasmtime::Error;
use wasmtime_wasi::{
    WasiCtxBuilder,
    cli::{IsTerminal, StdoutStream},
    p1::WasiP1Ctx,
    p2::{OutputStream, Pollable, StreamError},
};

use crate::Timer;

const ERR_CAPACITY: usize = 1 << 20;

#[derive(Clone)]
pub struct StdErr {
    buffer: Arc<Buf>,
}

struct Buf {
    flush_idx: AtomicUsize,
    buf: Mutex<VecDeque<u8>>,
}

impl StdoutStream for StdErr {
    fn async_stream(&self) -> Box<dyn AsyncWrite + Send + Sync> {
        Box::new(self.clone())
    }

    fn p2_stream(&self) -> Box<dyn OutputStream> {
        Box::new(self.clone())
    }
}

impl IsTerminal for StdErr {
    fn is_terminal(&self) -> bool {
        false
    }
}

impl StdErr {
    pub fn new() -> Self {
        StdErr {
            buffer: Arc::new(Buf {
                flush_idx: AtomicUsize::new(0),
                buf: Mutex::new(VecDeque::new()),
            }),
        }
    }

    pub fn print_lines<T: Timer>(&self, timer: &mut T) {
        let flush_idx = self.buffer.flush_idx.swap(0, atomic::Ordering::Relaxed);
        if flush_idx == 0 {
            return;
        }
        let buf = &mut *self.buffer.buf.lock().unwrap();
        let (first, _) = buf.as_slices();
        let to_print = match first.get(..flush_idx) {
            Some(to_print) => to_print,
            None => &buf.make_contiguous()[..flush_idx],
        };
        timer.log_auto_splitter(format_args!("{}", String::from_utf8_lossy(to_print).trim()));
        buf.drain(..flush_idx);
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), StreamError> {
        let buffer = &mut *self.buffer.buf.lock().unwrap();
        if bytes.len() > ERR_CAPACITY - buffer.len() {
            return Err(StreamError::Trap(Error::msg(
                "write beyond capacity of StdErr",
            )));
        }

        self.buffer.flush_idx.store(
            buffer.len() + bytes.iter().rposition(|&b| b == b'\n').unwrap_or_default(),
            atomic::Ordering::Relaxed,
        );

        buffer.extend(bytes);
        Ok(())
    }
}

impl OutputStream for StdErr {
    fn write(&mut self, bytes: bytes::Bytes) -> Result<(), StreamError> {
        self.write(&bytes)
    }

    fn flush(&mut self) -> Result<(), StreamError> {
        let len = self.buffer.buf.lock().unwrap().len();
        self.buffer.flush_idx.store(len, atomic::Ordering::Relaxed);
        Ok(())
    }

    fn check_write(&mut self) -> Result<usize, StreamError> {
        let consumed = self.buffer.buf.lock().unwrap().len();
        Ok(ERR_CAPACITY.saturating_sub(consumed))
    }
}

impl AsyncWrite for StdErr {
    fn poll_write(
        mut self: Pin<&mut Self>,
        _cx: &mut Context,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.as_mut().write(buf) {
            Ok(()) => Poll::Ready(Ok(buf.len())),
            Err(e) => Poll::Ready(Err(io::Error::other(e))),
        }
    }
    fn poll_flush(mut self: Pin<&mut Self>, _cx: &mut Context) -> Poll<io::Result<()>> {
        Poll::Ready(self.as_mut().flush().map_err(io::Error::other))
    }
    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

#[async_trait::async_trait]
impl Pollable for StdErr {
    async fn ready(&mut self) {}
}

/// WASI with nothing behind it: no preopened folders, no environment
/// variables, no arguments, no network, stdin empty and stdout dropped.
/// Only stderr is kept, as log lines. Upstream mounts the whole filesystem
/// read-only at `/mnt`; this fork does not, which is the reason it exists.
pub fn build() -> (WasiP1Ctx, StdErr) {
    let mut wasi = WasiCtxBuilder::new();
    let stderr = StdErr::new();
    wasi.stderr(stderr.clone());
    wasi.allow_tcp(false);
    wasi.allow_udp(false);
    wasi.allow_ip_name_lookup(false);
    (wasi.build_p1(), stderr)
}
