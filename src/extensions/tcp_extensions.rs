#![cfg(feature = "std")]
use std::io::{Error, ErrorKind, Read};
use std::vec::Vec;

use crate::writers::traits::ByteWriter;
#[cfg(feature = "tokio")]
use tokio::io::AsyncReadExt;

/// Grows `inner` by `amount` zeroed bytes and returns the old length.
/// The bytes are zeroed because a reader may read the buffer it is given:
/// handing it uninitialised memory as `&mut [u8]` is undefined behaviour.
/// Fails instead of aborting when `amount` can't be allocated.
#[inline(always)]
fn grow(inner: &mut Vec<u8>, amount: usize) -> Result<usize, Error> {
    inner.try_reserve(amount).map_err(|e| Error::new(ErrorKind::OutOfMemory, e))?;
    let old_length = inner.len();
    inner.resize(old_length + amount, 0);
    Ok(old_length)
}

pub trait HyperReadExactExt {
    /// Reads exactly `amount` bytes onto the end of `buffer`.
    /// On error the buffer is left as it was.
    fn read_into_exact<T: ByteWriter>(&mut self, buffer: &mut T, amount: usize) -> Result<(), Error>;
}

impl<R: Read> HyperReadExactExt for R {
    fn read_into_exact<T: ByteWriter>(&mut self, buffer: &mut T, amount: usize) -> Result<(), Error> {
        let inner = buffer.as_mut_vec();
        let old_length = grow(inner, amount)?;
        let result = self.read_exact(&mut inner[old_length..]);
        if result.is_err() {
            inner.truncate(old_length);
        }
        result
    }
}

#[cfg(feature = "tokio")]
pub trait AsyncHyperReadExactExt {
    /// Reads exactly `amount` bytes onto the end of `buffer`.
    /// On error the buffer is left as it was.
    ///
    /// The future is `Send` whenever the reader and the buffer are: the one implementation is the blanket one
    /// below, and its future's auto traits follow from what it holds.
    fn read_into_exact<T: ByteWriter>(
        &mut self,
        buffer: &mut T,
        amount: usize,
    ) -> impl core::future::Future<Output = Result<usize, Error>>;
}

#[cfg(feature = "tokio")]
impl<R: AsyncReadExt + Unpin> AsyncHyperReadExactExt for R {
    async fn read_into_exact<T: ByteWriter>(&mut self, buffer: &mut T, amount: usize) -> Result<usize, Error> {
        let inner = buffer.as_mut_vec();
        let old_length = grow(inner, amount)?;
        let result = self.read_exact(&mut inner[old_length..]).await;
        if result.is_err() {
            inner.truncate(old_length);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::FastByteWriter;

    #[test]
    fn read_into_exact_appends_and_leaves_the_buffer_on_error() {
        let mut reader: &[u8] = &[1, 2, 3, 4, 5];
        let mut buffer = FastByteWriter::from(std::vec![9]);
        HyperReadExactExt::read_into_exact(&mut reader, &mut buffer, 3).unwrap();
        assert_eq!(buffer.as_slice(), &[9, 1, 2, 3]);
        assert!(HyperReadExactExt::read_into_exact(&mut reader, &mut buffer, 3).is_err());
        assert_eq!(buffer.as_slice(), &[9, 1, 2, 3]);
    }

    #[cfg(feature = "tokio")]
    #[test]
    fn async_read_into_exact_appends_and_its_future_is_send() {
        use core::pin::pin;
        use core::task::{Context, Poll, Waker};

        fn send<F: Send>(future: F) -> F {
            future
        }
        let mut reader: &[u8] = &[1, 2, 3, 4, 5];
        let mut buffer = FastByteWriter::new();
        // A byte slice is always ready, so one poll finishes the read.
        let polled = {
            let mut future = pin!(send(AsyncHyperReadExactExt::read_into_exact(&mut reader, &mut buffer, 4)));
            future.as_mut().poll(&mut Context::from_waker(Waker::noop()))
        };
        assert!(matches!(polled, Poll::Ready(Ok(4))));
        assert_eq!(buffer.as_slice(), &[1, 2, 3, 4]);
    }
}
