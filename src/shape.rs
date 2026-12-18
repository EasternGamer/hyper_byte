//! Known-shape reads and writes: a safe transmute between bytes and plain data.
//!
//! A [`Shape`] is a type that is nothing but its bytes: every bit pattern is a
//! valid value, there are no padding bytes and no pointers. Numbers, arrays of
//! shapes and structs declared with [`#[shape]`](crate::shape) or [`shape_struct!`](crate::shape_struct!) are shapes. For
//! those types, bytes can become values (and values bytes) with a length check
//! and a copy, or with no copy at all, and nothing else.
//!
//! When the bytes don't fit the shape (wrong length, or for a zero-copy view,
//! wrong alignment) these functions panic, the same way the readers do.
//!
//! ```
//! use hyper_byte::shape::{self, Shape};
//!
//! hyper_byte::shape_struct! {
//!     #[derive(Clone, Copy, Debug, PartialEq)]
//!     pub struct Header {
//!         pub magic: [u8; 4],
//!         pub version: u16,
//!         pub flags: u16,
//!         pub length: u32,
//!     }
//! }
//!
//! let bytes = [b'H', b'Y', b'P', b'R', 1, 0, 0, 0, 16, 0, 0, 0];
//! let header: Header = shape::read_le(&bytes);
//! assert_eq!(header, Header { magic: *b"HYPR", version: 1, flags: 0, length: 16 });
//!
//! let points: Vec<[f32; 2]> = shape::read_vec_le(&[0u8; 32]);
//! assert_eq!(points.len(), 4);
//! ```
//!
//! # Which function
//! * [`read`] / [`read_le`] / [`read_be`]: one value, copied out. Any alignment.
//! * [`read_vec`] / [`read_vec_le`] / [`read_vec_be`]: a whole buffer as a `Vec`.
//! * [`view`] / [`view_slice`]: no copy at all, in native byte order. The bytes
//!   must be aligned for the type, which a struct of only `u8` fields (or a
//!   `#[repr(packed)]` one) always is.
//! * [`as_bytes`] / [`slice_as_bytes`]: the way back, also without copying.
//! * Readers and writers have `read_shape_*`, `read_shapes_*`, `write_shape_*`
//!   and `write_shapes_*` for reading and writing shapes in sequence.

use alloc::vec::Vec;
use core::any::type_name;
use core::mem::{align_of, size_of};
use core::ptr;
use core::slice;

use crate::readers::traits::ByteReader;

/// A type that is nothing but its bytes.
///
/// Implemented for every integer and float type, for arrays of shapes, for
/// `half::f16` with the `half` feature, and for structs declared with
/// [`#[shape]`](crate::shape) or [`shape_struct!`](crate::shape_struct!), which checks the rules below at compile time.
///
/// # Safety
/// An implementing type must:
/// * accept every bit pattern of its size as a valid value (no `bool`, `char`,
///   enums, references, `NonZero*`);
/// * have no padding bytes, so that every byte of a value is initialised;
/// * have no interior mutability.
///
/// `swap_endian` must only reverse the byte order of the numbers inside the value.
pub unsafe trait Shape: Copy + 'static {
    /// Checks the layout at compile time, wherever the type is turned into or
    /// out of bytes. `#[shape]` sets it for generic structs, whose padding can
    /// only be known once their type parameters are. Leave it alone when
    /// implementing `Shape` by hand.
    #[doc(hidden)]
    const __CHECK: () = ();

    /// Reverses the byte order of every number in the value, in place. Bytes
    /// (`u8`, `i8`) are left alone, so a byte-only shape is unchanged.
    fn swap_endian(&mut self);
}

macro_rules! int_shapes {
    ($($t:ty),*) => {$(
        // SAFETY: integers have no padding and accept every bit pattern.
        unsafe impl Shape for $t {
            #[inline(always)]
            fn swap_endian(&mut self) {
                *self = self.swap_bytes();
            }
        }
    )*};
}
int_shapes!(u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);

macro_rules! float_shapes {
    ($($t:ty),*) => {$(
        // SAFETY: floats have no padding and accept every bit pattern (some are NaN).
        unsafe impl Shape for $t {
            #[inline(always)]
            fn swap_endian(&mut self) {
                *self = <$t>::from_bits(self.to_bits().swap_bytes());
            }
        }
    )*};
}
float_shapes!(f32, f64);
#[cfg(feature = "half")]
float_shapes!(half::f16);

// SAFETY: an array has no padding between elements beyond the elements' own,
// which a shape has none of, and accepts every bit pattern its elements do.
unsafe impl<T: Shape, const N: usize> Shape for [T; N] {
    const __CHECK: () = T::__CHECK;

    #[inline(always)]
    fn swap_endian(&mut self) {
        for value in self {
            value.swap_endian();
        }
    }
}

/// Converts a little-endian value to native order (or back: it is the same
/// operation). Does nothing on little-endian machines.
#[inline(always)]
pub fn from_le<T: Shape>(mut value: T) -> T {
    if cfg!(target_endian = "big") {
        value.swap_endian();
    }
    value
}

/// Converts a big-endian value to native order (or back: it is the same
/// operation). Does nothing on big-endian machines.
#[inline(always)]
pub fn from_be<T: Shape>(mut value: T) -> T {
    if cfg!(target_endian = "little") {
        value.swap_endian();
    }
    value
}

/// Converts a native-order value to little-endian. The same as [`from_le`].
#[inline(always)]
pub fn to_le<T: Shape>(value: T) -> T {
    from_le(value)
}

/// Converts a native-order value to big-endian. The same as [`from_be`].
#[inline(always)]
pub fn to_be<T: Shape>(value: T) -> T {
    from_be(value)
}

#[inline(always)]
fn all_from_le<T: Shape>(values: &mut [T]) {
    if cfg!(target_endian = "big") {
        values.iter_mut().for_each(T::swap_endian);
    }
}

#[inline(always)]
fn all_from_be<T: Shape>(values: &mut [T]) {
    if cfg!(target_endian = "little") {
        values.iter_mut().for_each(T::swap_endian);
    }
}

/// Evaluates a shape's layout check (a compile error if it fails).
#[inline(always)]
const fn checked<T: Shape>() {
    const { T::__CHECK }
}

// The panics live out of line so the checks inline to a compare and a branch.

#[cold]
#[inline(never)]
#[track_caller]
fn wrong_size<T>(given: usize) -> ! {
    panic!("`{}` is {} bytes, but {} bytes were given", type_name::<T>(), size_of::<T>(), given)
}

#[cold]
#[inline(never)]
#[track_caller]
fn not_a_multiple<T>(given: usize) -> ! {
    panic!("{} bytes is not a whole number of `{}` ({} bytes each)", given, type_name::<T>(), size_of::<T>())
}

#[cold]
#[inline(never)]
#[track_caller]
fn misaligned<T>() -> ! {
    panic!(
        "the bytes are not aligned for `{}` ({}-byte alignment); read it instead of viewing it",
        type_name::<T>(),
        align_of::<T>()
    )
}

#[cold]
#[inline(never)]
#[track_caller]
pub(crate) fn too_short<T>(needed: Option<usize>, left: usize) -> ! {
    match needed {
        Some(needed) => panic!("Attempted to read `{}` ({} bytes) with only {} bytes left", type_name::<T>(), needed, left),
        None => panic!("Attempted to read more `{}` than fit in memory", type_name::<T>()),
    }
}

/// The size of a `T`, refusing zero-sized types at compile time where a
/// count of them would be meaningless.
#[inline(always)]
const fn element_size<T>() -> usize {
    const { assert!(size_of::<T>() != 0, "a slice of zero-sized values has no length in bytes") };
    size_of::<T>()
}

/// Reads a `T` from exactly `size_of::<T>()` bytes in native byte order.
/// The bytes may have any alignment.
///
/// Panics if the length is not `size_of::<T>()`.
#[inline(always)]
#[track_caller]
pub fn read<T: Shape>(bytes: &[u8]) -> T {
    checked::<T>();
    if bytes.len() != size_of::<T>() {
        wrong_size::<T>(bytes.len());
    }
    // SAFETY: there are exactly size_of::<T>() bytes, read without assuming
    // alignment, and every bit pattern is a valid T.
    unsafe { bytes.as_ptr().cast::<T>().read_unaligned() }
}

/// Reads a little-endian `T` from exactly `size_of::<T>()` bytes. See [`read`].
#[inline(always)]
#[track_caller]
pub fn read_le<T: Shape>(bytes: &[u8]) -> T {
    from_le(read(bytes))
}

/// Reads a big-endian `T` from exactly `size_of::<T>()` bytes. See [`read`].
#[inline(always)]
#[track_caller]
pub fn read_be<T: Shape>(bytes: &[u8]) -> T {
    from_be(read(bytes))
}

/// Copies `count` values out of `src` into a new vector.
///
/// # Safety
/// `src` must be valid for reads of `count * size_of::<T>()` bytes.
#[inline(always)]
unsafe fn copy_to_vec<T: Shape>(src: *const u8, count: usize) -> Vec<T> {
    checked::<T>();
    let mut out = Vec::<T>::with_capacity(count);
    // SAFETY: the vector has room for `count` values; the caller vouches for
    // the source; byte copies need no alignment; every bit pattern is a valid T.
    unsafe {
        ptr::copy_nonoverlapping(src, out.as_mut_ptr().cast::<u8>(), count * size_of::<T>());
        out.set_len(count);
    }
    out
}

/// Reads the whole of `bytes` as values of `T` in native byte order, copying
/// them into a vector. The bytes may have any alignment.
///
/// Panics if the length is not a whole number of `T`.
#[inline]
#[track_caller]
pub fn read_vec<T: Shape>(bytes: &[u8]) -> Vec<T> {
    let size = element_size::<T>();
    if !bytes.len().is_multiple_of(size) {
        not_a_multiple::<T>(bytes.len());
    }
    // SAFETY: `bytes` holds exactly len / size values.
    unsafe { copy_to_vec(bytes.as_ptr(), bytes.len() / size) }
}

/// Reads the whole of `bytes` as little-endian values of `T`. See [`read_vec`].
#[inline]
#[track_caller]
pub fn read_vec_le<T: Shape>(bytes: &[u8]) -> Vec<T> {
    let mut values = read_vec(bytes);
    all_from_le(&mut values);
    values
}

/// Reads the whole of `bytes` as big-endian values of `T`. See [`read_vec`].
#[inline]
#[track_caller]
pub fn read_vec_be<T: Shape>(bytes: &[u8]) -> Vec<T> {
    let mut values = read_vec(bytes);
    all_from_be(&mut values);
    values
}

/// Views exactly `size_of::<T>()` bytes as a `T`, without copying, in native
/// byte order.
///
/// Panics if the length is not `size_of::<T>()` or the bytes are not aligned
/// for `T`. Use [`read`] for bytes of any alignment.
#[inline(always)]
#[track_caller]
pub fn view<T: Shape>(bytes: &[u8]) -> &T {
    checked::<T>();
    if bytes.len() != size_of::<T>() {
        wrong_size::<T>(bytes.len());
    }
    let p = bytes.as_ptr().cast::<T>();
    if !p.is_aligned() {
        misaligned::<T>();
    }
    // SAFETY: the bytes are the right size and alignment for a T, every bit
    // pattern is a valid T, and the borrow keeps them alive and unchanged.
    unsafe { &*p }
}

/// Views exactly `size_of::<T>()` bytes as a mutable `T`, without copying.
/// Writing to the `T` writes the bytes. See [`view`].
#[inline(always)]
#[track_caller]
pub fn view_mut<T: Shape>(bytes: &mut [u8]) -> &mut T {
    checked::<T>();
    if bytes.len() != size_of::<T>() {
        wrong_size::<T>(bytes.len());
    }
    let p = bytes.as_mut_ptr().cast::<T>();
    if !p.is_aligned() {
        misaligned::<T>();
    }
    // SAFETY: as in `view`; and any T written back is all initialised bytes,
    // since a shape has no padding.
    unsafe { &mut *p }
}

/// Views the whole of `bytes` as a slice of `T`, without copying, in native
/// byte order.
///
/// Panics if the length is not a whole number of `T` or the bytes are not
/// aligned for `T`. Use [`read_vec`] for bytes of any alignment.
#[inline(always)]
#[track_caller]
pub fn view_slice<T: Shape>(bytes: &[u8]) -> &[T] {
    checked::<T>();
    let size = element_size::<T>();
    if !bytes.len().is_multiple_of(size) {
        not_a_multiple::<T>(bytes.len());
    }
    let p = bytes.as_ptr().cast::<T>();
    if !p.is_aligned() {
        misaligned::<T>();
    }
    // SAFETY: as in `view`, for len / size values.
    unsafe { slice::from_raw_parts(p, bytes.len() / size) }
}

/// Views the whole of `bytes` as a mutable slice of `T`, without copying.
/// See [`view_slice`].
#[inline(always)]
#[track_caller]
pub fn view_slice_mut<T: Shape>(bytes: &mut [u8]) -> &mut [T] {
    checked::<T>();
    let size = element_size::<T>();
    if !bytes.len().is_multiple_of(size) {
        not_a_multiple::<T>(bytes.len());
    }
    let p = bytes.as_mut_ptr().cast::<T>();
    if !p.is_aligned() {
        misaligned::<T>();
    }
    // SAFETY: as in `view_mut`, for len / size values.
    unsafe { slice::from_raw_parts_mut(p, bytes.len() / size) }
}

/// The bytes of a value in native byte order, without copying.
#[inline(always)]
pub fn as_bytes<T: Shape>(value: &T) -> &[u8] {
    checked::<T>();
    // SAFETY: a shape has no padding, so all size_of::<T>() bytes are
    // initialised, and u8 needs no alignment.
    unsafe { slice::from_raw_parts((value as *const T).cast::<u8>(), size_of::<T>()) }
}

/// The bytes of a value, mutably, without copying. Any bytes written leave a
/// valid value, since every bit pattern is one.
#[inline(always)]
pub fn as_bytes_mut<T: Shape>(value: &mut T) -> &mut [u8] {
    checked::<T>();
    // SAFETY: as in `as_bytes`; and every bit pattern written is a valid T.
    unsafe { slice::from_raw_parts_mut((value as *mut T).cast::<u8>(), size_of::<T>()) }
}

/// The bytes of a slice of values in native byte order, without copying.
#[inline(always)]
pub fn slice_as_bytes<T: Shape>(values: &[T]) -> &[u8] {
    checked::<T>();
    // SAFETY: as in `as_bytes`; a slice's size in bytes always fits in isize.
    unsafe { slice::from_raw_parts(values.as_ptr().cast::<u8>(), size_of_val(values)) }
}

/// The bytes of a slice of values, mutably, without copying.
#[inline(always)]
pub fn slice_as_bytes_mut<T: Shape>(values: &mut [T]) -> &mut [u8] {
    checked::<T>();
    // SAFETY: as in `as_bytes_mut`.
    unsafe { slice::from_raw_parts_mut(values.as_mut_ptr().cast::<u8>(), size_of_val(values)) }
}

/// Reads one `T` in native order from the front of a reader and moves past it.
#[inline(always)]
#[track_caller]
pub(crate) fn take<T: Shape, R: ByteReader>(reader: &mut R) -> T {
    checked::<T>();
    let size = size_of::<T>();
    let bytes = reader.byte_array();
    let Some(rest) = bytes.len().checked_sub(size) else {
        too_short::<T>(Some(size), bytes.len());
    };
    // SAFETY: at least size_of::<T>() bytes are left, read without assuming
    // alignment, and every bit pattern is a valid T. The advance stays inside
    // the bytes just checked.
    unsafe {
        let value = bytes.as_ptr().cast::<T>().read_unaligned();
        reader.advance(size, rest);
        value
    }
}

/// Reads `count` values of `T` in native order from the front of a reader
/// and moves past them.
#[inline]
#[track_caller]
pub(crate) fn take_vec<T: Shape, R: ByteReader>(reader: &mut R, count: usize) -> Vec<T> {
    let bytes = reader.byte_array();
    let left = bytes.len();
    let wanted = count.checked_mul(size_of::<T>());
    let Some(size) = wanted.filter(|&size| size <= left) else {
        too_short::<T>(wanted, left);
    };
    // SAFETY: at least count * size_of::<T>() bytes are left; the advance
    // stays inside them.
    unsafe {
        let values = copy_to_vec(bytes.as_ptr(), count);
        reader.advance(size, left - size);
        values
    }
}

#[inline(always)]
#[track_caller]
pub(crate) fn take_vec_le<T: Shape, R: ByteReader>(reader: &mut R, count: usize) -> Vec<T> {
    let mut values = take_vec(reader, count);
    all_from_le(&mut values);
    values
}

#[inline(always)]
#[track_caller]
pub(crate) fn take_vec_be<T: Shape, R: ByteReader>(reader: &mut R, count: usize) -> Vec<T> {
    let mut values = take_vec(reader, count);
    all_from_be(&mut values);
    values
}

/// Appends one value to a byte vector in little-endian order.
#[inline(always)]
pub(crate) fn put_le<T: Shape>(out: &mut Vec<u8>, value: &T) {
    out.extend_from_slice(as_bytes(&to_le(*value)));
}

/// Appends one value to a byte vector in big-endian order.
#[inline(always)]
pub(crate) fn put_be<T: Shape>(out: &mut Vec<u8>, value: &T) {
    out.extend_from_slice(as_bytes(&to_be(*value)));
}

/// Appends values to a byte vector in little-endian order: one copy when
/// that is the native order, else value by value into reserved space.
#[inline]
pub(crate) fn put_all_le<T: Shape>(out: &mut Vec<u8>, values: &[T]) {
    if cfg!(target_endian = "little") {
        out.extend_from_slice(slice_as_bytes(values));
    } else {
        out.reserve(size_of_val(values));
        values.iter().for_each(|value| put_le(out, value));
    }
}

/// Appends values to a byte vector in big-endian order. See [`put_all_le`].
#[inline]
pub(crate) fn put_all_be<T: Shape>(out: &mut Vec<u8>, values: &[T]) {
    if cfg!(target_endian = "big") {
        out.extend_from_slice(slice_as_bytes(values));
    } else {
        out.reserve(size_of_val(values));
        values.iter().for_each(|value| put_be(out, value));
    }
}

/// Declares a struct that is a [`Shape`](crate::shape::Shape), so it can be
/// read from and written as bytes directly.
///
/// The struct is laid out as written (the macro adds `#[repr(C)]`), every
/// field must itself be a shape, and there must be no padding: a field that
/// would sit at a misaligned offset (a `u32` after a single `u8`, say) is a
/// compile error. Reorder the fields, add explicit `[u8; N]` filler fields,
/// or put `#[repr(packed)]` on the struct to fix it.
///
/// The struct must also derive (or implement) `Clone` and `Copy`. Named-field
/// structs without generics are supported.
///
/// ```
/// hyper_byte::shape_struct! {
///     /// One record of a log file.
///     #[derive(Clone, Copy, Debug, PartialEq)]
///     pub struct Record {
///         pub time: u64,
///         pub position: [f32; 3],
///         pub id: u16,
///         pub kind: u8,
///         pub flags: u8,
///     }
/// }
///
/// let bytes = [0u8; 24];
/// let record: Record = hyper_byte::shape::read_le(&bytes);
/// assert_eq!(record.position, [0.0; 3]);
/// ```
///
/// Padding is refused:
/// ```compile_fail
/// hyper_byte::shape_struct! {
///     #[derive(Clone, Copy)]
///     struct Gappy { a: u8, b: u32 }
/// }
/// ```
///
/// So is a field that isn't a shape:
/// ```compile_fail
/// hyper_byte::shape_struct! {
///     #[derive(Clone, Copy)]
///     struct Flagged { ok: bool }
/// }
/// ```
///
/// A packed struct has no padding by definition:
/// ```
/// hyper_byte::shape_struct! {
///     #[derive(Clone, Copy)]
///     #[repr(packed)]
///     struct Wire { kind: u8, length: u32 }
/// }
/// let wire: Wire = hyper_byte::shape::read_be(&[7, 0, 0, 1, 0]);
/// assert_eq!({ wire.length }, 256);
/// ```
#[macro_export]
macro_rules! shape_struct {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            $(
                $(#[$field_meta:meta])*
                $field_vis:vis $field:ident : $ty:ty
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[repr(C)]
        $vis struct $name {
            $(
                $(#[$field_meta])*
                $field_vis $field: $ty,
            )*
        }

        const _: () = {
            const fn field_is_a_shape<T: $crate::shape::Shape>() {}
            $( field_is_a_shape::<$ty>(); )*
            ::core::assert!(
                ::core::mem::size_of::<$name>() == 0 $( + ::core::mem::size_of::<$ty>() )*,
                ::core::concat!(
                    "`", ::core::stringify!($name), "` has padding between or after its fields: ",
                    "reorder them, add [u8; N] filler fields, or add #[repr(packed)]"
                )
            );
        };

        // SAFETY: repr(C), every field is a shape, and the fields add up to
        // the whole size, so there is no padding and every bit pattern is a
        // valid value. Fields are copied out and back rather than borrowed so
        // that packed structs work too.
        unsafe impl $crate::shape::Shape for $name {
            #[inline(always)]
            fn swap_endian(&mut self) {
                $(
                    let mut field = self.$field;
                    <$ty as $crate::shape::Shape>::swap_endian(&mut field);
                    self.$field = field;
                )*
            }
        }
    };
}

#[cfg(all(test, feature = "std"))]
mod tests {
    use super::*;
    use crate::hyper_stream::HyperStream;
    use crate::reader::{FastByteReader, LittleReader, NetworkReader};
    use crate::readers::traits::*;
    use crate::writer::{FastByteWriter, NetworkWriter};
    use crate::writers::traits::*;
    use alloc::vec;

    crate::shape_struct! {
        /// A header as a file format might have it.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Header {
            pub magic: [u8; 4],
            pub version: u16,
            pub flags: u16,
            pub length: u32,
            pub scale: f32,
        }
    }

    crate::shape_struct! {
        #[derive(Clone, Copy, Debug, PartialEq)]
        struct Nested {
            header: Header,
            grid: [[i16; 2]; 2],
            id: u64,
        }
    }

    crate::shape_struct! {
        #[derive(Clone, Copy, Debug)]
        #[repr(packed)]
        struct Packed {
            kind: u8,
            length: u32,
        }
    }

    crate::shape_struct! {
        #[derive(Clone, Copy, Debug, PartialEq)]
        struct Bytes { tag: [u8; 3], kind: u8 }
    }

    const HEADER: Header = Header { magic: *b"HYPR", version: 0x0102, flags: 0x0304, length: 0x0506_0708, scale: 1.5 };

    fn header_le() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"HYPR");
        b.extend_from_slice(&0x0102u16.to_le_bytes());
        b.extend_from_slice(&0x0304u16.to_le_bytes());
        b.extend_from_slice(&0x0506_0708u32.to_le_bytes());
        b.extend_from_slice(&1.5f32.to_le_bytes());
        b
    }

    fn header_be() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"HYPR");
        b.extend_from_slice(&0x0102u16.to_be_bytes());
        b.extend_from_slice(&0x0304u16.to_be_bytes());
        b.extend_from_slice(&0x0506_0708u32.to_be_bytes());
        b.extend_from_slice(&1.5f32.to_be_bytes());
        b
    }

    #[test]
    fn numbers_read_like_from_bytes() {
        let b = 0x0102_0304_0506_0708u64.to_be_bytes();
        assert_eq!(read_be::<u64>(&b), 0x0102_0304_0506_0708);
        assert_eq!(read_le::<u64>(&b), u64::from_le_bytes(b));
        assert_eq!(read::<u64>(&b), u64::from_ne_bytes(b));
        assert_eq!(read_be::<f64>(&2.25f64.to_be_bytes()), 2.25);
        assert_eq!(read_le::<i16>(&(-2i16).to_le_bytes()), -2);
        assert_eq!(read_be::<u8>(&[7]), 7);
    }

    #[test]
    fn a_struct_reads_field_by_field_in_either_order() {
        assert_eq!(read_le::<Header>(&header_le()), HEADER);
        assert_eq!(read_be::<Header>(&header_be()), HEADER);
        assert_eq!(size_of::<Header>(), 16);
    }

    #[test]
    fn a_struct_writes_back_to_the_same_bytes() {
        let mut w = FastByteWriter::new();
        w.write_shape_le(&HEADER);
        assert_eq!(w.as_slice(), &header_le()[..]);
        let mut w = NetworkWriter::new();
        w.write_shape_be(&HEADER);
        assert_eq!(w.as_slice(), &header_be()[..]);
        assert_eq!(as_bytes(&to_le(HEADER)), &header_le()[..]);
    }

    #[test]
    fn nested_structs_and_arrays_round_trip() {
        let n = Nested { header: HEADER, grid: [[1, -2], [3, -4]], id: u64::MAX - 5 };
        let mut w = FastByteWriter::new();
        w.write_shape_be(&n);
        assert_eq!(w.len(), size_of::<Nested>());
        assert_eq!(&w[..16], &header_be()[..]);
        assert_eq!(&w[16..18], &1i16.to_be_bytes());
        assert_eq!(read_be::<Nested>(&w), n);
        let mut r = FastByteReader::new(&w);
        assert_eq!(r.read_shape_be::<Nested>(), n);
        assert!(r.remaining().is_empty());
    }

    #[test]
    fn swap_endian_turns_every_number_but_not_bytes() {
        let mut h = HEADER;
        h.swap_endian();
        assert_eq!(h.magic, *b"HYPR");
        assert_eq!(h.version, 0x0201);
        assert_eq!(h.length, 0x0807_0605);
        assert_eq!(h.scale.to_bits(), 1.5f32.to_bits().swap_bytes());
        h.swap_endian();
        assert_eq!(h, HEADER);
    }

    #[test]
    fn a_packed_struct_has_no_padding_and_any_alignment() {
        assert_eq!(size_of::<Packed>(), 5);
        let p: Packed = read_be(&[9, 0, 0, 1, 0]);
        assert_eq!(({ p.kind }, { p.length }), (9, 256));
        let mut w = NetworkWriter::new();
        w.write_shape_be(&p);
        assert_eq!(w.as_slice(), &[9, 0, 0, 1, 0]);
        // Alignment 1, so a view works at any offset.
        let buf = [0u8, 9, 1, 0, 0, 0];
        let v: &Packed = view(&buf[1..]);
        assert_eq!({ v.length }, u32::from_ne_bytes([1, 0, 0, 0]));
    }

    #[test]
    fn vectors_read_and_write_whole() {
        let values: Vec<u32> = (0..100).map(|i| i * 0x0101_0101).collect();
        let mut w = NetworkWriter::new();
        w.write_shapes_be(&values);
        assert_eq!(w.len(), 400);
        assert_eq!(&w[4..8], &0x0101_0101u32.to_be_bytes());
        assert_eq!(read_vec_be::<u32>(&w), values);
        let mut r = NetworkReader::new(&w);
        assert_eq!(r.read_shapes_be::<u32>(100), values);

        let headers = vec![HEADER; 3];
        let mut w = FastByteWriter::new();
        w.write_shapes_le(&headers);
        assert_eq!(&w[16..32], &header_le()[..]);
        assert_eq!(read_vec_le::<Header>(&w), headers);
        // Starting one byte in: unaligned, still fine for a copy.
        let mut shifted = vec![0u8];
        shifted.extend_from_slice(&w);
        assert_eq!(read_vec_le::<Header>(&shifted[1..]), headers);
    }

    #[test]
    fn streams_read_back_what_they_wrote() {
        let mut s = HyperStream::new(Vec::new());
        s.write_shape_le(&HEADER);
        s.write_shapes_be(&[1u16, 2, 3]);
        s.write_shape_ne(&[0.5f64; 2]);
        assert_eq!(s.read_shape_le::<Header>(), HEADER);
        assert_eq!(s.read_shapes_be::<u16>(3), vec![1, 2, 3]);
        assert_eq!(s.read_shape_ne::<[f64; 2]>(), [0.5; 2]);
    }

    #[test]
    fn readers_mix_shapes_with_plain_reads() {
        let mut b = vec![0xAAu8];
        b.extend_from_slice(&header_le());
        b.extend_from_slice(&7u32.to_le_bytes());
        let mut r = LittleReader::new(&b);
        assert_eq!(r.read_u8_le(), 0xAA);
        assert_eq!(r.read_shape_le::<Header>(), HEADER);
        assert_eq!(r.read_u32_le(), 7);
    }

    #[test]
    fn views_borrow_the_bytes_without_copying() {
        let backing = [HEADER; 2];
        let bytes = slice_as_bytes(&backing);
        let one: &Header = view(&bytes[..16]);
        assert!(core::ptr::eq(one, &backing[0]));
        assert_eq!(view_slice::<Header>(bytes), &backing);

        let mut r = FastByteReader::new(bytes);
        let first: &Header = r.view_shape();
        let rest: &[Header] = r.view_shapes(1);
        assert_eq!((first, rest), (&backing[0], &backing[1..]));
        assert!(r.remaining().is_empty());

        // A byte-only struct is aligned anywhere.
        let raw = [1u8, 2, 3, 4, 5, 6, 7, 8, 9];
        let bs: &[Bytes] = view_slice(&raw[1..]);
        assert_eq!(bs[1], Bytes { tag: [6, 7, 8], kind: 9 });
    }

    #[test]
    fn mutable_views_write_through() {
        let mut backing = [0u32; 2];
        let bytes = slice_as_bytes_mut(&mut backing);
        view_mut::<u32>(&mut bytes[4..]).clone_from(&0xDEAD_BEEF);
        view_slice_mut::<u16>(bytes)[0] = 0x1234;
        assert_eq!(backing[1], 0xDEAD_BEEF);
        assert_eq!(backing[0] as u16, 0x1234);
        let mut h = HEADER;
        as_bytes_mut(&mut h)[..4].copy_from_slice(b"ABCD");
        assert_eq!(h.magic, *b"ABCD");
    }

    fn panics(f: impl FnOnce() + core::panic::UnwindSafe) -> std::string::String {
        let err = std::panic::catch_unwind(f).expect_err("it should panic");
        err.downcast_ref::<std::string::String>().cloned().unwrap_or_default()
    }

    #[test]
    fn shapes_that_do_not_match_panic() {
        let b = header_le();
        assert!(panics(|| { read::<Header>(&b[..15]); }).contains("16 bytes"));
        assert!(panics(|| { read::<u32>(&[0u8; 5]); }).contains("5 bytes were given"));
        assert!(panics(|| { read_vec::<u32>(&[0u8; 6]); }).contains("not a whole number"));
        let backing = [0u32; 4];
        let bytes = slice_as_bytes(&backing);
        assert!(panics(|| { view::<u32>(&bytes[1..5]); }).contains("not aligned"));
        assert!(panics(|| { view_slice::<u32>(&bytes[1..13]); }).contains("not aligned"));
        assert!(panics(|| { FastByteReader::new(&bytes[1..9]).view_shape::<u32>(); }).contains("not aligned"));
    }

    #[test]
    fn readers_panic_instead_of_reading_past_the_end() {
        let b = [0u8; 10];
        assert!(panics(|| { FastByteReader::new(&b).read_shape_le::<Header>(); }).contains("only 10 bytes left"));
        assert!(panics(|| { FastByteReader::new(&b).read_shapes_le::<u32>(3); }).contains("only 10 bytes left"));
        // A count whose size overflows is refused, not wrapped.
        assert!(panics(|| { FastByteReader::new(&b).read_shapes_le::<u32>(usize::MAX / 2); }).contains("than fit"));
        assert!(panics(|| { FastByteReader::new(&b).view_shapes::<u16>(usize::MAX); }).contains("than fit"));
        let mut r = FastByteReader::new(&b);
        assert_eq!(r.read_shapes_le::<u16>(5).len(), 5);
        assert!(panics(move || { r.read_shape_le::<u8>(); }).contains("only 0 bytes left"));
    }
}

#[cfg(all(test, feature = "std", feature = "derive"))]
mod attribute_tests {
    use crate::reader::FastByteReader;
    use crate::readers::traits::*;
    use crate::shape::{self, Shape, as_bytes};
    use crate::writer::FastByteWriter;
    use crate::writers::traits::*;
    use alloc::vec;
    use alloc::vec::Vec;

    #[crate::shape]
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Header {
        /// Doc comments and visibility are kept.
        pub magic: [u8; 4],
        version: u16,
        flags: u16,
        length: u32,
    }

    #[crate::shape]
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Rgb(u8, u8, u8);

    #[crate::shape]
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Pair<T> {
        a: T,
        b: T,
    }

    #[crate::shape]
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Tagged<T, const N: usize>
    where
        T: Copy,
    {
        tag: [u8; N],
        value: T,
    }

    #[crate::shape]
    #[derive(Clone, Copy, Debug)]
    #[repr(packed)]
    struct Wire {
        kind: u8,
        length: u32,
    }

    #[crate::shape]
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Unit;

    #[crate::shape(crate = crate)]
    #[derive(Clone, Copy, Debug, PartialEq)]
    #[repr(C)]
    struct Explicit {
        nested: Pair<Header>,
        colours: [Rgb; 2],
        pad: [u8; 2],
    }

    #[test]
    fn named_tuple_and_unit_structs_are_shapes() {
        let h = Header { magic: *b"HYPR", version: 1, flags: 2, length: 3 };
        let mut w = FastByteWriter::new();
        w.write_shape_be(&h);
        assert_eq!(&w[4..6], &[0, 1]);
        assert_eq!(shape::read_be::<Header>(&w), h);
        assert_eq!(shape::read::<Rgb>(&[1, 2, 3]), Rgb(1, 2, 3));
        assert_eq!(size_of::<Unit>(), 0);
        assert_eq!(shape::read::<Unit>(&[]), Unit);
    }

    #[test]
    fn generic_structs_swap_each_field() {
        let p: Pair<u16> = shape::read_be(&[0, 1, 0, 2]);
        assert_eq!(p, Pair { a: 1, b: 2 });
        let t: Tagged<u32, 4> = shape::read_le(&[b'a', b'b', b'c', b'd', 5, 0, 0, 0]);
        assert_eq!(t, Tagged { tag: *b"abcd", value: 5 });
        let mut r = FastByteReader::new(&[0, 0, 0, 7, 0, 0, 0, 9]);
        assert_eq!(r.read_shape_be::<Pair<u32>>(), Pair { a: 7, b: 9 });
    }

    #[test]
    fn packed_and_nested_structs_round_trip() {
        let wire: Wire = shape::read_be(&[9, 0, 0, 1, 0]);
        assert_eq!(({ wire.kind }, { wire.length }), (9, 256));
        let h = Header { magic: *b"ABCD", version: 0x0102, flags: 0x0304, length: 0x0506_0708 };
        let e = Explicit { nested: Pair { a: h, b: h }, colours: [Rgb(1, 2, 3), Rgb(4, 5, 6)], pad: [0; 2] };
        assert_eq!(size_of::<Explicit>(), 32);
        let mut w = FastByteWriter::new();
        w.write_shapes_be(&[e, e]);
        let back: Vec<Explicit> = shape::read_vec_be(&w);
        assert_eq!(back, vec![e, e]);
        assert_eq!(as_bytes(&shape::to_be(e)), &w[..32]);
        let mut swapped = e;
        swapped.swap_endian();
        assert_eq!(swapped.nested.a.version, 0x0201);
        assert_eq!(swapped.colours, e.colours);
    }
}
