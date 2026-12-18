//! The `#[shape]` attribute for [hyper_byte](https://docs.rs/hyper_byte).
//!
//! Use it through hyper_byte with the `derive` feature, as `hyper_byte::shape`;
//! this crate on its own only generates code that names `::hyper_byte`.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Fields, Member, Path, parse_macro_input, parse_quote};

/// Makes a struct a `Shape`, so it can be read from and written as bytes
/// directly (see `hyper_byte::shape`).
///
/// * The struct is laid out as written: `#[repr(C)]` is added unless it has a
///   `repr(C)` or `repr(transparent)` already. `#[repr(packed)]` may be added.
/// * Every field must be a shape: a number, an array of shapes, or another
///   shape struct. `bool`, `char`, enums and references are refused.
/// * There must be no padding. Each field is checked against where the one
///   before it ends, so the error names the field that follows a gap.
/// * The struct must derive (or implement) `Clone` and `Copy`.
///
/// Named-field, tuple and unit structs are supported, and so are generic
/// ones: `Pair<T>` is a shape for every shape `T` that leaves no padding, and
/// a `T` that would is a compile error where the type is used as bytes.
///
/// `#[shape(crate = path::to::hyper_byte)]` names hyper_byte if it was
/// renamed in Cargo.toml.
///
/// ```
/// use hyper_byte::shape;
///
/// #[shape]
/// #[derive(Clone, Copy, Debug, PartialEq)]
/// struct Header {
///     magic: [u8; 4],
///     length: u32,
/// }
///
/// #[shape]
/// #[derive(Clone, Copy, Debug, PartialEq)]
/// struct Rgb(u8, u8, u8);
///
/// #[shape]
/// #[derive(Clone, Copy, Debug, PartialEq)]
/// struct Pair<T> {
///     a: T,
///     b: T,
/// }
///
/// let h: Header = shape::read_be(&[b'H', b'Y', b'P', b'R', 0, 0, 1, 0]);
/// assert_eq!(h.length, 256);
/// assert_eq!(shape::read::<Rgb>(&[1, 2, 3]), Rgb(1, 2, 3));
/// assert_eq!(shape::read_le::<Pair<u16>>(&[1, 0, 2, 0]), Pair { a: 1, b: 2 });
/// ```
///
/// A field after a gap is refused:
/// ```compile_fail
/// #[hyper_byte::shape]
/// #[derive(Clone, Copy)]
/// struct Gappy { a: u8, b: u32 }
/// ```
///
/// So is padding at the end:
/// ```compile_fail
/// #[hyper_byte::shape]
/// #[derive(Clone, Copy)]
/// struct Tail { a: u32, b: u8 }
/// ```
///
/// And a field that isn't a shape:
/// ```compile_fail
/// #[hyper_byte::shape]
/// #[derive(Clone, Copy)]
/// struct Flagged { ok: bool }
/// ```
///
/// A generic struct is checked for each type it is used with:
/// ```compile_fail
/// #[hyper_byte::shape]
/// #[derive(Clone, Copy)]
/// struct Mixed<A, B> { a: A, b: B }
///
/// let _ = hyper_byte::shape::read::<Mixed<u8, u32>>(&[0; 8]);
/// ```
#[proc_macro_attribute]
pub fn shape(args: TokenStream, item: TokenStream) -> TokenStream {
    let mut krate: Path = parse_quote!(::hyper_byte);
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("crate") {
            krate = meta.value()?.parse()?;
            Ok(())
        } else {
            Err(meta.error("the only option is `crate = path::to::hyper_byte`"))
        }
    });
    parse_macro_input!(args with parser);
    let input = parse_macro_input!(item as DeriveInput);
    expand(input, &krate).unwrap_or_else(Error::into_compile_error).into()
}

fn expand(mut input: DeriveInput, krate: &Path) -> syn::Result<TokenStream2> {
    let fields = match &input.data {
        Data::Struct(s) => s.fields.clone(),
        Data::Enum(e) => return Err(Error::new(e.enum_token.span, "an enum is not a shape: not every byte value is one of its variants")),
        Data::Union(u) => return Err(Error::new(u.union_token.span, "#[shape] is for structs")),
    };
    if let Some(lifetime) = input.generics.lifetimes().next() {
        return Err(Error::new(lifetime.span(), "a shape holds no references, so it takes no lifetimes"));
    }
    if !has_layout_repr(&input)? {
        input.attrs.push(parse_quote!(#[repr(C)]));
    }

    let name = &input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    let members: Vec<Member> = match &fields {
        Fields::Named(f) => f.named.iter().map(|f| Member::Named(f.ident.clone().unwrap())).collect(),
        Fields::Unnamed(f) => (0..f.unnamed.len()).map(|i| Member::Unnamed(i.into())).collect(),
        Fields::Unit => Vec::new(),
    };
    let types: Vec<_> = fields.iter().map(|f| &f.ty).collect();

    // Every field type must be a shape; the bound sits on the field's span so
    // the error points at the field.
    let mut predicates: Vec<TokenStream2> = where_clause.map(|w| w.predicates.iter().map(|p| quote!(#p)).collect()).unwrap_or_default();
    predicates.extend(types.iter().map(|ty| quote_spanned!(ty.span()=> #ty: #krate::shape::Shape)));

    // Each field must start where the one before it ends, and the struct
    // must end where the last field does: no padding anywhere.
    let field_checks = members.iter().zip(&types).map(|(member, ty)| {
        let label = match member {
            Member::Named(ident) => format!("{name}.{ident}"),
            Member::Unnamed(index) => format!("{name}.{}", index.index),
        };
        let message = format!(
            "`{label}` would come after padding: the fields before it end at an offset a `{}` can't start at. \
             Reorder the fields, add a [u8; N] filler field before it, or add #[repr(packed)]",
            quote!(#ty).to_string().replace(' ', "")
        );
        quote_spanned! {ty.span()=>
            if ::core::mem::offset_of!(Self, #member) != end {
                ::core::panic!(#message);
            }
            end += ::core::mem::size_of::<#ty>();
        }
    });
    let tail_message = format!(
        "`{name}` has padding after its last field (its size is rounded up to its alignment). \
         Add a [u8; N] filler field at the end, reorder the fields, or add #[repr(packed)]"
    );

    // Fields are copied out and back rather than borrowed, so packed structs work.
    let swaps = members.iter().zip(&types).map(|(member, ty)| {
        quote! {
            let mut field = self.#member;
            <#ty as #krate::shape::Shape>::swap_endian(&mut field);
            self.#member = field;
        }
    });

    // A struct without type parameters is checked right where it is declared.
    let eager = input.generics.params.is_empty().then(|| {
        quote! { const _: () = <#name as #krate::shape::Shape>::__CHECK; }
    });

    Ok(quote! {
        #input

        // SAFETY: repr(C) (or packed/transparent), every field is a shape, and
        // __CHECK, which every byte conversion evaluates at compile time,
        // proves there is no padding. So every byte of a value is initialised
        // and every bit pattern is a valid value.
        unsafe impl #impl_generics #krate::shape::Shape for #name #type_generics
        where
            #(#predicates,)*
        {
            const __CHECK: () = {
                #[allow(unused_mut)]
                let mut end = 0usize;
                #(#field_checks)*
                if ::core::mem::size_of::<Self>() != end {
                    ::core::panic!(#tail_message);
                }
            };

            #[inline(always)]
            fn swap_endian(&mut self) {
                #(#swaps)*
            }
        }

        #eager
    })
}

/// Whether the struct already fixes its field order with repr(C) or
/// repr(transparent), so repr(C) must not be added again.
fn has_layout_repr(input: &DeriveInput) -> syn::Result<bool> {
    let mut found = false;
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("repr")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("C") || meta.path.is_ident("transparent") {
                found = true;
            } else if meta.path.is_ident("Rust") {
                return Err(meta.error("a shape needs a fixed layout: remove repr(Rust)"));
            }
            // packed(N) / align(N) carry a value; skip it.
            if meta.input.peek(syn::token::Paren) {
                let _ = meta.input.parse::<proc_macro2::Group>();
            }
            Ok(())
        })?;
    }
    Ok(found)
}
