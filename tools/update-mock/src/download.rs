use std::convert::Infallible;
use std::io;
use std::ops::Range;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, ready};

use http_body_util::{BodyExt, Full, combinators::BoxBody};
use hyper::body::{Body, Bytes, Frame};
use hyper::header::{ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, HeaderMap};
use hyper::rt::{Read, ReadBufCursor, Write};
use hyper::{Response, StatusCode};

pub(crate) type HttpBody = BoxBody<Bytes, Infallible>;

pub(crate) fn download(
    data: &Bytes,
    headers: &HeaderMap,
    cut_percent: Option<usize>,
    cut: Arc<AtomicBool>,
) -> hyper::http::Result<Response<HttpBody>> {
    let len = data.len();
    let mut reply = Response::builder().header(ACCEPT_RANGES, "bytes");
    let span = if let Some(range) = headers.get(hyper::header::RANGE) {
        let Some(span) = range.to_str().ok().and_then(|value| byte_range(value, len)) else {
            return reply
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(CONTENT_RANGE, format!("bytes */{len}"))
                .body(Full::default().boxed());
        };
        reply = reply.status(StatusCode::PARTIAL_CONTENT).header(
            CONTENT_RANGE,
            format!("bytes {}-{}/{len}", span.start, span.end - 1),
        );
        span
    } else {
        0..len
    };
    let bytes = data.slice(span);
    let reply = reply.header(CONTENT_LENGTH, bytes.len());
    let body = if let Some(percent) = cut_percent {
        let prefix = bytes.len() / 100 * percent + bytes.len() % 100 * percent / 100;
        Truncated {
            bytes: Some(bytes.slice(..prefix)),
            cut,
        }
        .boxed()
    } else {
        Full::new(bytes).boxed()
    };
    reply.body(body)
}

fn byte_range(value: &str, len: usize) -> Option<Range<usize>> {
    let (unit, value) = value.split_once('=')?;
    if len == 0 || !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (start, end) = value.split_once('-')?;
    let number = |digits: &str| -> Option<usize> {
        if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok()
    };
    if start.is_empty() {
        let count = number(end)?;
        return (count > 0).then(|| len.saturating_sub(count)..len);
    }
    let start = number(start)?;
    let end = if end.is_empty() {
        len
    } else {
        number(end)?.saturating_add(1).min(len)
    };
    (start < end).then_some(start..end)
}

struct Truncated {
    bytes: Option<Bytes>,
    cut: Arc<AtomicBool>,
}

impl Body for Truncated {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        self.cut.store(true, Ordering::Relaxed);
        match self.bytes.take() {
            Some(bytes) if !bytes.is_empty() => Poll::Ready(Some(Ok(Frame::data(bytes)))),
            _ => Poll::Pending,
        }
    }
}

// Hyper flushes the response head and prefix before this transport drops the TCP
// socket. The declared length still describes the complete response.
pub(crate) struct CutTransport<T> {
    pub(crate) io: T,
    pub(crate) cut: Arc<AtomicBool>,
}

impl<T: Read + Unpin> Read for CutTransport<T> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: ReadBufCursor<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().io).poll_read(cx, buf)
    }
}

impl<T: Write + Unpin> Write for CutTransport<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.io).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        ready!(Pin::new(&mut self.io).poll_flush(cx))?;
        if self.cut.load(Ordering::Relaxed) {
            return Poll::Ready(Err(io::ErrorKind::ConnectionAborted.into()));
        }
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}
