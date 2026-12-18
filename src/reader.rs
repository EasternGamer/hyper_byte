use core::ptr::slice_from_raw_parts;
use crate::readers::traits::*;
use crate::shape::Shape;

/// Cheap byte readers, which does not hold your hand. If you mess up, it will panic.
///
/// # Examples
/// ```
/// use hyper_byte::reader::FastByteReader;
/// use hyper_byte::readers::traits::NativeEndianByteReader;
///
/// let slice = [0u8; 32];
/// let mut readers = FastByteReader::new(&slice);
/// let x = readers.read_f64_ne();
/// let y = readers.read_f64_ne();
/// ```
pub struct FastByteReader<'reader> {
    byte_array: &'reader [u8],
}

impl ByteReader for FastByteReader<'_> {
    #[inline(always)]
    fn byte_array(&mut self) -> &[u8] {
        self.byte_array
    }

    #[inline(always)]
    unsafe fn advance(&mut self, advancement: usize, new_size: usize) {
        unsafe {
            self.byte_array =
                &*slice_from_raw_parts(self.byte_array.as_ptr().add(advancement), new_size);
        }
    }
}

impl BigEndianByteReader for FastByteReader<'_> {}
impl LittleEndianByteReader for FastByteReader<'_> {}
impl NativeEndianByteReader for FastByteReader<'_> {}

impl<'reader> FastByteReader<'reader> {
    /// Cheap byte readers, which does not hold your hand. If you mess up, it will panic.
    ///
    /// # Examples
    /// ```
    /// use hyper_byte::reader::FastByteReader;
    /// use hyper_byte::readers::traits::NativeEndianByteReader;
    ///
    /// let slice = [0u8; 32];
    /// let mut readers = FastByteReader::new(&slice);
    /// let x = readers.read_f64_ne();
    /// let y = readers.read_f64_ne();
    /// ```
    pub const fn new(byte_array: &'reader [u8]) -> Self {
        Self { byte_array }
    }
}

/// Cheap network-focused (big-endian) byte reader, which does not hold your hand. If you mess up, it will panic.
///
/// # Examples
/// ```
/// use hyper_byte::reader::NetworkReader;
/// use hyper_byte::readers::traits::BigEndianByteReader;
///
/// let slice = [0u8; 32];
/// let mut readers = NetworkReader::new(&slice);
/// let x = readers.read_f64_be();
/// let y = readers.read_f64_be();
/// ```
pub struct NetworkReader<'reader> {
    byte_array: &'reader [u8],
}

impl ByteReader for NetworkReader<'_> {
    #[inline(always)]
    fn byte_array(&mut self) -> &[u8] {
        self.byte_array
    }

    #[inline(always)]
    unsafe fn advance(&mut self, advancement: usize, new_size: usize) {
        unsafe {
            self.byte_array =
                &*slice_from_raw_parts(self.byte_array.as_ptr().add(advancement), new_size);
        }
    }
}

impl BigEndianByteReader for NetworkReader<'_> {}

impl<'reader> NetworkReader<'reader> {
    /// Cheap byte readers, which does not hold your hand. If you mess up, it will panic.
    ///
    /// # Examples
    /// ```
    /// use hyper_byte::reader::NetworkReader;
    /// use hyper_byte::readers::traits::BigEndianByteReader;
    ///
    /// let slice = [0u8; 32];
    /// let mut readers = NetworkReader::new(&slice);
    /// let x = readers.read_f64_be();
    /// let y = readers.read_f64_be();
    /// ```
    pub const fn new(byte_array: &'reader [u8]) -> Self {
        Self { byte_array }
    }
}

/// Cheap little-endian byte reader, which does not hold your hand. If you mess up, it will panic.
///
/// # Examples
/// ```
/// use hyper_byte::reader::NetworkReader;
/// use hyper_byte::readers::traits::BigEndianByteReader;
///
/// let slice = [0u8; 32];
/// let mut readers = NetworkReader::new(&slice);
/// let x = readers.read_f64_be();
/// let y = readers.read_f64_be();
/// ```
pub struct LittleReader<'reader> {
    byte_array: &'reader [u8],
}

impl ByteReader for LittleReader<'_> {
    #[inline(always)]
    fn byte_array(&mut self) -> &[u8] {
        self.byte_array
    }

    #[inline(always)]
    unsafe fn advance(&mut self, advancement: usize, new_size: usize) {
        unsafe {
            self.byte_array =
                &*slice_from_raw_parts(self.byte_array.as_ptr().add(advancement), new_size);
        }
    }
}

impl LittleEndianByteReader for LittleReader<'_> {}

impl<'reader> LittleReader<'reader> {
    /// Cheap byte readers, which does not hold your hand. If you mess up, it will panic.
    ///
    /// # Examples
    /// ```
    /// use hyper_byte::reader::LittleReader;
    /// use hyper_byte::readers::traits::LittleEndianByteReader;
    ///
    /// let slice = [0u8; 32];
    /// let mut readers = LittleReader::new(&slice);
    /// let x = readers.read_f64_le();
    /// let y = readers.read_f64_le();
    /// ```
    pub const fn new(byte_array: &'reader [u8]) -> Self {
        Self { byte_array }
    }
}

/// Cheap native-endian byte reader, which does not hold your hand. If you mess up, it will panic.
///
/// # Examples
/// ```
/// use hyper_byte::reader::NativeReader;
/// use hyper_byte::readers::traits::NativeEndianByteReader;
///
/// let slice = [0u8; 32];
/// let mut readers = NativeReader::new(&slice);
/// let x = readers.read_f64_ne();
/// let y = readers.read_f64_ne();
/// ```
pub struct NativeReader<'reader> {
    byte_array: &'reader [u8],
}

impl ByteReader for NativeReader<'_> {
    #[inline(always)]
    fn byte_array(&mut self) -> &[u8] {
        self.byte_array
    }

    #[inline(always)]
    unsafe fn advance(&mut self, advancement: usize, new_size: usize) {
        unsafe {
            self.byte_array =
                &*slice_from_raw_parts(self.byte_array.as_ptr().add(advancement), new_size);
        }
    }
}

impl NativeEndianByteReader for NativeReader<'_> {}

    impl<'reader> NativeReader<'reader> {
        /// Cheap byte readers, which does not hold your hand. If you mess up, it will panic.
        ///
        /// # Examples
        /// ```
        /// use hyper_byte::reader::LittleReader;
        /// use hyper_byte::readers::traits::LittleEndianByteReader;
        ///
        /// let slice = [0u8; 32];
        /// let mut readers = LittleReader::new(&slice);
        /// let x = readers.read_f64_le();
        /// let y = readers.read_f64_le();
        /// ```
        pub const fn new(byte_array: &'reader [u8]) -> Self {
            Self { byte_array }
        }
    }

macro_rules! zero_copy_views {
    ($($reader:ident),*) => {$(
        impl<'reader> $reader<'reader> {
            /// Views the next [`Shape`] in place, without copying, in native byte
            /// order, and advances past it. The view borrows the original bytes,
            /// not the reader.<br/>
            /// Panics if there is not enough space, or if the bytes are not aligned
            /// for `T` (a struct of only bytes, or a packed one, always is). Use
            /// `read_shape_ne` to copy a value out at any alignment.
            #[inline(always)]
            #[track_caller]
            pub fn view_shape<T: Shape>(&mut self) -> &'reader T {
                let size = size_of::<T>();
                let Some((head, rest)) = self.byte_array.split_at_checked(size) else {
                    crate::shape::too_short::<T>(Some(size), self.byte_array.len());
                };
                let value = crate::shape::view(head);
                self.byte_array = rest;
                value
            }

            /// Views the next `count` [`Shape`]s in place as a slice, without
            /// copying, in native byte order, and advances past them.<br/>
            /// Panics if there is not enough space or the bytes are not aligned
            /// for `T`. Use `read_shapes_ne` to copy them out at any alignment.
            #[inline(always)]
            #[track_caller]
            pub fn view_shapes<T: Shape>(&mut self, count: usize) -> &'reader [T] {
                let wanted = count.checked_mul(size_of::<T>());
                let Some((head, rest)) = wanted.and_then(|size| self.byte_array.split_at_checked(size)) else {
                    crate::shape::too_short::<T>(wanted, self.byte_array.len());
                };
                let values = crate::shape::view_slice(head);
                self.byte_array = rest;
                values
            }

            /// The bytes not read yet.
            #[inline(always)]
            pub const fn remaining(&self) -> &'reader [u8] {
                self.byte_array
            }
        }
    )*};
}
zero_copy_views!(FastByteReader, NativeReader);
