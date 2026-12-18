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
    async fn read_into_exact<T: ByteWriter>(&mut self, buffer: &mut T, amount: usize) -> Result<usize, Error>;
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
