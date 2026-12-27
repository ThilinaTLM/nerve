//! The memory limit and error texts both runtimes share.

use rquickjs::{
    CaughtError, Ctx, Value,
    allocator::{Allocator, RustAllocator},
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Enforces the memory limit at the allocator and records when it refuses, so an
/// out-of-memory failure is detected exactly instead of inferred from usage.
pub(crate) struct LimitedAllocator {
    pub(crate) limit: usize,
    pub(crate) used: usize,
    pub(crate) exhausted: Arc<AtomicBool>,
}

impl LimitedAllocator {
    fn admit(&self, released: usize, requested: usize) -> bool {
        let fits = self
            .used
            .saturating_sub(released)
            .checked_add(requested)
            .is_some_and(|total| total <= self.limit);
        if !fits {
            self.exhausted.store(true, Ordering::Release);
        }
        fits
    }
}

// SAFETY: every call delegates to `RustAllocator`; this wrapper only refuses requests
// (returning null, which QuickJS handles as OOM) and tracks usable sizes.
unsafe impl Allocator for LimitedAllocator {
    fn alloc(&mut self, size: usize) -> *mut u8 {
        if !self.admit(0, size) {
            return std::ptr::null_mut();
        }
        let ptr = RustAllocator.alloc(size);
        if !ptr.is_null() {
            self.used += unsafe { RustAllocator::usable_size(ptr) };
        }
        ptr
    }

    fn calloc(&mut self, count: usize, size: usize) -> *mut u8 {
        let Some(total) = count.checked_mul(size) else {
            return std::ptr::null_mut();
        };
        if !self.admit(0, total) {
            return std::ptr::null_mut();
        }
        let ptr = RustAllocator.calloc(count, size);
        if !ptr.is_null() {
            self.used += unsafe { RustAllocator::usable_size(ptr) };
        }
        ptr
    }

    unsafe fn dealloc(&mut self, ptr: *mut u8) {
        self.used = self
            .used
            .saturating_sub(unsafe { RustAllocator::usable_size(ptr) });
        unsafe { RustAllocator.dealloc(ptr) }
    }

    unsafe fn realloc(&mut self, ptr: *mut u8, new_size: usize) -> *mut u8 {
        let old_size = unsafe { RustAllocator::usable_size(ptr) };
        if !self.admit(old_size, new_size) {
            return std::ptr::null_mut();
        }
        let next = unsafe { RustAllocator.realloc(ptr, new_size) };
        if !next.is_null() {
            self.used = self.used - old_size + unsafe { RustAllocator::usable_size(next) };
        }
        next
    }

    unsafe fn usable_size(ptr: *mut u8) -> usize {
        unsafe { RustAllocator::usable_size(ptr) }
    }
}

pub(crate) fn describe(ctx: &Ctx<'_>, error: rquickjs::Error) -> String {
    CaughtError::from_error(ctx, error).to_string()
}

pub(crate) fn describe_value<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> String {
    if let Some(exception) = value
        .as_object()
        .and_then(|object| rquickjs::Exception::from_object(object.clone()))
    {
        let message = exception.message().unwrap_or_default();
        let name: String = exception
            .get::<_, String>("name")
            .unwrap_or_else(|_| "Error".into());
        return match exception.stack() {
            Some(stack) if !stack.is_empty() => format!("{name}: {message}\n{}", stack.trim_end()),
            _ => format!("{name}: {message}"),
        };
    }
    if let Some(string) = value.as_string() {
        return string.to_string().unwrap_or_default();
    }
    let _ = ctx;
    format!("{value:?}")
}
