//! What the generated calls are made of: reading the arguments, writing the
//! results, and the form of a failure. The rules a caller sees are at the head
//! of `include/skpwright_api.h`.

use std::alloc::{alloc, dealloc, handle_alloc_error, Layout};
use std::ffi::{c_char, c_int, CStr, CString};
use std::slice::Iter;
use std::str::FromStr;

use serde_json::Value;
use skpwright::ErrorKind;

pub(crate) use skpwright::glue::Parts;

use crate::generated::calls::{handle_parts, handle_text};
use crate::generated::values::{parse, At, Failure};
use crate::{c_string, guard, new_handle, set_error_of, SkpwrightModel, LAST_KIND};

// ---- failures

/// A variant of an enum and its number in C, which the overlay fixes.
pub(crate) trait Numbered: Copy {
    /// `None` for a variant newer than the table.
    fn number(self) -> Option<c_int>;
    fn of_number(n: c_int) -> Option<Self>;
}

/// The number of a kind of error.
pub(crate) fn kind_number(kind: ErrorKind) -> c_int {
    const INTERNAL: c_int = 10;
    kind.number().unwrap_or(INTERNAL)
}

/// What a call that fails returns, less the number of the kind.
const FAILED: c_int = 100;

/// Run a call: 0, or 100 and the kind of the failure, which is recorded.
pub(crate) fn call(f: impl FnOnce() -> Result<(), Failure>) -> c_int {
    guard(FAILED + kind_number(ErrorKind::Internal), || match f() {
        Ok(()) => 0,
        Err(e) => FAILED + set_error_of(e.kind, &e.message),
    })
}

// ---- the model

/// The model of a handle, to read.
///
/// # Safety
/// `m` must be NULL or a handle that has not been freed.
pub(crate) unsafe fn model_ref<'a>(
    m: *const SkpwrightModel,
) -> Result<&'a skpwright::Model, Failure> {
    let handle = m
        .as_ref()
        .ok_or_else(|| Failure::missing("the model handle"))?;
    Ok(&handle.model)
}

/// Change the model of a handle by `f`, then free the JSON texts made of it.
/// They last until `f` is done, because its arguments can point into them.
///
/// A refused change leaves the texts, with two exceptions: one refused for
/// [`ErrorKind::Limit`] may have given out persistent ids, and one that ends
/// in [`ErrorKind::Internal`] may be half made. A panic can leave a change
/// half made too, so that it frees them as well.
///
/// # Safety
/// As [`model_ref`].
pub(crate) unsafe fn change<T>(
    m: *mut SkpwrightModel,
    f: impl FnOnce(&mut skpwright::Model) -> Result<T, Failure>,
) -> Result<T, Failure> {
    /// Frees the texts when dropped, unless they are to stay.
    struct Texts<'a> {
        json: &'a mut Option<CString>,
        mesh_json: &'a mut Option<CString>,
        stay: bool,
    }
    impl Drop for Texts<'_> {
        fn drop(&mut self) {
            if !self.stay {
                *self.json = None;
                *self.mesh_json = None;
            }
        }
    }
    let handle = m
        .as_mut()
        .ok_or_else(|| Failure::missing("the model handle"))?;
    let mut texts = Texts {
        json: &mut handle.json,
        mesh_json: &mut handle.mesh_json,
        stay: false,
    };
    let result = f(&mut handle.model);
    texts.stay =
        matches!(&result, Err(e) if !matches!(e.kind, ErrorKind::Limit | ErrorKind::Internal));
    result
}

// ---- arguments
//
// Each takes a pointer that is NULL or points to what the header says, and
// the argument's name for the message.

pub(crate) unsafe fn maybe_read_text<'a>(
    p: *const c_char,
    name: &str,
) -> Result<Option<&'a str>, Failure> {
    if p.is_null() {
        return Ok(None);
    }
    CStr::from_ptr(p)
        .to_str()
        .map(Some)
        .map_err(|_| Failure::invalid(format!("{name} is not UTF-8")))
}

pub(crate) unsafe fn read_text<'a>(p: *const c_char, name: &str) -> Result<&'a str, Failure> {
    maybe_read_text(p, name)?.ok_or_else(|| Failure::missing(name))
}

pub(crate) unsafe fn maybe_read_json(
    p: *const c_char,
    name: &str,
) -> Result<Option<Value>, Failure> {
    let Some(text) = maybe_read_text(p, name)? else {
        return Ok(None);
    };
    serde_json::from_str(text)
        .map(Some)
        .map_err(|e| Failure::invalid(format!("{name}: {e}")))
}

pub(crate) unsafe fn read_json(p: *const c_char, name: &str) -> Result<Value, Failure> {
    maybe_read_json(p, name)?.ok_or_else(|| Failure::missing(name))
}

/// `None` for NULL, which with a count is a mistake.
pub(crate) unsafe fn maybe_slice<'a, T>(
    p: *const T,
    count: usize,
    name: &str,
) -> Result<Option<&'a [T]>, Failure> {
    match (p.is_null(), count) {
        (true, 0) => Ok(None),
        (true, _) => Err(Failure::invalid(format!(
            "{name} is NULL and its count is {count}"
        ))),
        // A caller's pointer to nothing need not be one a slice can have.
        (false, 0) => Ok(Some(&[])),
        (false, _) if count > isize::MAX as usize / size_of::<T>().max(1) => Err(Failure::invalid(
            format!("the count of {name} is too large"),
        )),
        (false, _) => Ok(Some(std::slice::from_raw_parts(p, count))),
    }
}

/// NULL without a count is an empty list.
pub(crate) unsafe fn slice<'a, T>(
    p: *const T,
    count: usize,
    name: &str,
) -> Result<&'a [T], Failure> {
    Ok(maybe_slice(p, count, name)?.unwrap_or_default())
}

pub(crate) unsafe fn maybe_handles<C: Copy, T: From<C>>(
    p: *const C,
    count: usize,
    name: &str,
) -> Result<Option<Vec<T>>, Failure> {
    let held = maybe_slice(p, count, name)?;
    Ok(held.map(|h| h.iter().map(|&id| id.into()).collect()))
}

pub(crate) unsafe fn handles<C: Copy, T: From<C>>(
    p: *const C,
    count: usize,
    name: &str,
) -> Result<Vec<T>, Failure> {
    Ok(maybe_handles(p, count, name)?.unwrap_or_default())
}

/// A list of texts that name something each.
pub(crate) unsafe fn maybe_parsed<T: FromStr<Err = skpwright::Error>>(
    p: *const *const c_char,
    count: usize,
    name: &str,
) -> Result<Option<Vec<T>>, Failure> {
    let Some(texts) = maybe_slice(p, count, name)? else {
        return Ok(None);
    };
    let mut out = Vec::with_capacity(texts.len());
    for (i, &p) in texts.iter().enumerate() {
        let at = At::Argument(name);
        let at = At::Item(&at, i);
        out.push(parse(read_text(p, &at.to_string())?, &at)?);
    }
    Ok(Some(out))
}

/// The variant of a number.
pub(crate) fn numbered<T: Numbered>(n: c_int, name: &str) -> Result<T, Failure> {
    T::of_number(n).ok_or_else(|| Failure::invalid(format!("{name}: {n} is no value of its enum")))
}

/// The number of a variant.
pub(crate) fn number_of(v: impl Numbered) -> Result<c_int, Failure> {
    v.number()
        .ok_or_else(|| Failure::new(ErrorKind::Internal, "the value has no number"))
}

// ---- numbers in a row

/// A value that is doubles in a row in C.
pub(crate) trait Flat: Sized {
    /// How many.
    const N: usize;
    fn read(from: &mut Iter<'_, f64>) -> Option<Self>;
    fn write(&self, to: &mut Vec<f64>);
}

impl Flat for f64 {
    const N: usize = 1;
    fn read(from: &mut Iter<'_, f64>) -> Option<f64> {
        from.next().copied()
    }
    fn write(&self, to: &mut Vec<f64>) {
        to.push(*self);
    }
}

impl<T: Flat, const M: usize> Flat for [T; M] {
    const N: usize = T::N * M;
    fn read(from: &mut Iter<'_, f64>) -> Option<[T; M]> {
        let items: Option<Vec<T>> = (0..M).map(|_| T::read(from)).collect();
        items?.try_into().ok()
    }
    fn write(&self, to: &mut Vec<f64>) {
        self.iter().for_each(|v| v.write(to));
    }
}

impl<A: Flat, B: Flat> Flat for (A, B) {
    const N: usize = A::N + B::N;
    fn read(from: &mut Iter<'_, f64>) -> Option<(A, B)> {
        Some((A::read(from)?, B::read(from)?))
    }
    fn write(&self, to: &mut Vec<f64>) {
        self.0.write(to);
        self.1.write(to);
    }
}

impl Flat for skpwright::Transform {
    const N: usize = 13;
    fn read(from: &mut Iter<'_, f64>) -> Option<skpwright::Transform> {
        Flat::read(from).map(skpwright::Transform)
    }
    fn write(&self, to: &mut Vec<f64>) {
        self.0.write(to);
    }
}

pub(crate) unsafe fn flats<T: Flat>(
    p: *const f64,
    count: usize,
    name: &str,
) -> Result<Vec<T>, Failure> {
    let numbers = count
        .checked_mul(T::N)
        .ok_or_else(|| Failure::invalid(format!("the count of {name} is too large")))?;
    let mut numbers = slice(p, numbers, name)?.iter();
    Ok(std::iter::from_fn(|| T::read(&mut numbers)).collect())
}

pub(crate) unsafe fn maybe_flat<T: Flat>(p: *const f64, name: &str) -> Result<Option<T>, Failure> {
    match p.is_null() {
        true => Ok(None),
        false => Ok(flats(p, 1, name)?.pop()),
    }
}

pub(crate) unsafe fn flat<T: Flat>(p: *const f64, name: &str) -> Result<T, Failure> {
    maybe_flat(p, name)?.ok_or_else(|| Failure::missing(name))
}

/// Lists of points in one row, and the number of points of each.
pub(crate) unsafe fn rings<T: Flat>(
    p: *const f64,
    lengths: *const usize,
    count: usize,
    name: &str,
) -> Result<Vec<Vec<T>>, Failure> {
    let lengths = slice(lengths, count, &format!("{name}_lengths"))?;
    let total = lengths.iter().try_fold(0usize, |n, &l| n.checked_add(l));
    let total = total.ok_or_else(|| Failure::invalid(format!("{name} is too long")))?;
    let mut points = flats::<T>(p, total, name)?.into_iter();
    Ok(lengths
        .iter()
        .map(|&n| points.by_ref().take(n).collect())
        .collect())
}

// ---- results
//
// Each takes an out parameter, which is NULL for a value nobody wants.

pub(crate) unsafe fn clear<T>(out: *mut T) {
    clear_all(out, 1);
}

pub(crate) unsafe fn clear_all<T>(out: *mut T, n: usize) {
    if !out.is_null() {
        out.write_bytes(0, n);
    }
}

pub(crate) unsafe fn put<T>(out: *mut T, v: T) {
    if !out.is_null() {
        out.write(v);
    }
}

pub(crate) unsafe fn put_all<T: Copy, const N: usize>(out: *mut T, v: [T; N]) {
    if !out.is_null() {
        out.copy_from_nonoverlapping(v.as_ptr(), N);
    }
}

pub(crate) unsafe fn put_flat(out: *mut f64, v: &impl Flat) {
    if !out.is_null() {
        let mut numbers = Vec::new();
        v.write(&mut numbers);
        out.copy_from_nonoverlapping(numbers.as_ptr(), numbers.len());
    }
}

pub(crate) unsafe fn put_text(out: *mut *mut c_char, v: &str) {
    if !out.is_null() {
        out.write(c_string(v).into_raw());
    }
}

/// A structured value as text; null leaves NULL.
pub(crate) unsafe fn put_json(out: *mut *mut c_char, v: &Value) {
    if !v.is_null() {
        put_text(out, &v.to_string());
    }
}

/// Bytes that `skpwright_buffer_free` frees.
pub(crate) unsafe fn put_bytes(out: *mut *mut u8, len: *mut usize, v: Vec<u8>) {
    // Without the length they could not be freed.
    if !out.is_null() && !len.is_null() {
        len.write(v.len());
        out.write(Box::into_raw(v.into_boxed_slice()).cast());
    }
}

pub(crate) unsafe fn put_model(out: *mut *mut SkpwrightModel, v: skpwright::Model) {
    if !out.is_null() {
        out.write(new_handle(v));
    }
}

/// The space before a list, which holds the size of the block.
const HEAD: usize = 16;

/// The layout of a list with `size` bytes, its head included.
fn block(size: usize) -> Option<Layout> {
    Layout::from_size_align(size, HEAD).ok()
}

/// A list that [`free_list`] frees: `size` bytes, not written yet.
unsafe fn new_list(size: usize) -> Result<*mut u8, Failure> {
    let layout = size.checked_add(HEAD).and_then(block);
    let layout = layout.ok_or_else(|| Failure::new(ErrorKind::Limit, "the list is too large"))?;
    let head = alloc(layout);
    if head.is_null() {
        handle_alloc_error(layout);
    }
    head.cast::<usize>().write(layout.size());
    Ok(head.add(HEAD))
}

unsafe fn free_list(list: *mut u8) {
    let head = list.sub(HEAD);
    if let Some(layout) = block(head.cast::<usize>().read()) {
        dealloc(head, layout);
    }
}

pub(crate) unsafe fn put_list<T: Copy>(
    out: *mut *mut T,
    count: *mut usize,
    items: impl Iterator<Item = Result<T, Failure>>,
) -> Result<(), Failure> {
    let items = items.collect::<Result<Vec<T>, _>>()?;
    if !out.is_null() {
        let list = new_list(size_of_val(items.as_slice()))?.cast::<T>();
        list.copy_from_nonoverlapping(items.as_ptr(), items.len());
        out.write(list);
    }
    put(count, items.len());
    Ok(())
}

pub(crate) unsafe fn put_flats<T: Flat>(out: *mut *mut f64, count: *mut usize, v: &[T]) {
    let mut numbers = Vec::with_capacity(v.len() * T::N);
    v.iter().for_each(|v| v.write(&mut numbers));
    // A list this long is in memory already.
    if put_list(out, std::ptr::null_mut(), numbers.into_iter().map(Ok)).is_ok() {
        put(count, v.len());
    }
}

/// A list of strings in one block: the pointers, then the texts.
pub(crate) unsafe fn put_texts(
    out: *mut *mut *mut c_char,
    count: *mut usize,
    texts: impl Iterator<Item = String>,
) {
    let texts: Vec<CString> = texts.map(|t| c_string(&t)).collect();
    if !out.is_null() {
        let pointers = texts.len() * size_of::<*mut c_char>();
        let bytes: usize = texts.iter().map(|t| t.as_bytes_with_nul().len()).sum();
        let Ok(list) = new_list(pointers + bytes) else {
            return;
        };
        let mut at = list.add(pointers);
        for (i, text) in texts.iter().enumerate() {
            let text = text.as_bytes_with_nul();
            at.copy_from_nonoverlapping(text.as_ptr(), text.len());
            list.cast::<*mut c_char>().add(i).write(at.cast());
            at = at.add(text.len());
        }
        out.write(list.cast());
    }
    put(count, texts.len());
}

// ---- the functions beside the calls

/// The number of the kind of the most recent failed call on this thread; 0
/// before any.
#[no_mangle]
pub extern "C" fn skpwright_last_error_kind() -> c_int {
    LAST_KIND.try_with(|k| k.get()).unwrap_or(0)
}

/// Free a string an out parameter gave.
///
/// # Safety
/// `text` must be NULL or such a string, not freed already.
#[no_mangle]
pub unsafe extern "C" fn skpwright_string_free(text: *mut c_char) {
    guard((), || {
        if !text.is_null() {
            drop(CString::from_raw(text));
        }
    });
}

/// Free a list an out parameter gave.
///
/// # Safety
/// `list` must be NULL or such a list, not freed already.
#[no_mangle]
pub unsafe extern "C" fn skpwright_list_free(list: *mut u8) {
    guard((), || {
        if !list.is_null() {
            free_list(list);
        }
    });
}

fn known<T>(kind: &str, v: Option<T>) -> Result<T, Failure> {
    v.ok_or_else(|| Failure::invalid(format!("{kind:?} is no kind of handle")))
}

/// The text of a handle.
///
/// # Safety
/// `kind` must be NULL or a NUL-terminated string, and `out` NULL or
/// writable.
#[no_mangle]
pub unsafe extern "C" fn skpwright_id_format(
    kind: *const c_char,
    within: u32,
    n: u32,
    out: *mut *mut c_char,
) -> c_int {
    call(|| {
        clear(out);
        let kind = read_text(kind, "kind")?;
        put_text(out, &known(kind, handle_text(kind, within, n))?);
        Ok(())
    })
}

/// The numbers of the handle of `kind` that a text names.
///
/// # Safety
/// `kind` and `handle` must be NULL or NUL-terminated strings, and the out
/// parameters NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn skpwright_id_parse(
    kind: *const c_char,
    handle: *const c_char,
    out_within: *mut u32,
    out_n: *mut u32,
) -> c_int {
    call(|| {
        clear(out_within);
        clear(out_n);
        let kind = read_text(kind, "kind")?;
        let handle = read_text(handle, "text")?;
        let (within, n) = known(kind, handle_parts(kind, handle))??;
        put(out_within, within);
        put(out_n, n);
        Ok(())
    })
}
