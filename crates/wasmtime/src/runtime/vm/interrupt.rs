//! Interrupting wasm by revoking access to a page that it polls.
//!
//! See [`Config::interrupt_page`](crate::Config::interrupt_page).

use crate::prelude::*;
use alloc::sync::Arc;
use core::ptr::NonNull;

/// Whether this build can revoke access to a page and turn the resulting fault
/// into a trap.
pub const INTERRUPT_PAGE_SUPPORTED: bool = cfg!(all(unix, has_native_signals, has_virtual_memory));

/// A handle which interrupts the WebAssembly running in a [`Store`](crate::Store)
/// from any thread.
///
/// Handles are acquired with
/// [`Store::interrupt_handle`](crate::Store::interrupt_handle) when
/// [`Config::interrupt_page`](crate::Config::interrupt_page) is enabled. A
/// handle may outlive its store, in which case its methods have no effect on
/// any WebAssembly.
#[derive(Clone)]
pub struct InterruptHandle {
    page: Arc<imp::InterruptPage>,
}

impl InterruptHandle {
    pub(crate) fn new() -> Result<Self> {
        Ok(Self {
            page: try_new::<Arc<_>>(imp::InterruptPage::new()?)?,
        })
    }

    /// The address which compiled code loads from to check for interruption.
    pub(crate) fn page(&self) -> NonNull<u8> {
        self.page.as_non_null()
    }

    /// Interrupts the store's WebAssembly with
    /// [`Trap::Interrupt`](crate::Trap::Interrupt).
    ///
    /// WebAssembly that is currently executing traps at the next function entry
    /// or loop iteration. Host functions are not interrupted, but WebAssembly
    /// traps at its next check after they return.
    ///
    /// The request is sticky: if no WebAssembly is executing then the next call
    /// into it traps, and so does every call after that, until
    /// [`InterruptHandle::clear`] is called.
    ///
    /// # Errors
    ///
    /// Returns an error if the operating system refuses to change the
    /// protection of the page, in which case WebAssembly is not interrupted.
    pub fn interrupt(&self) -> Result<()> {
        self.page.revoke()
    }

    /// Withdraws a previous [`InterruptHandle::interrupt`], allowing the store
    /// to execute WebAssembly again.
    ///
    /// # Errors
    ///
    /// Returns an error if the operating system refuses to change the
    /// protection of the page, in which case WebAssembly keeps trapping.
    pub fn clear(&self) -> Result<()> {
        self.page.restore()
    }
}

#[cfg(all(unix, has_native_signals, has_virtual_memory))]
mod imp {
    use crate::prelude::*;
    use crate::runtime::vm::HostAlignedByteCount;
    use crate::runtime::vm::sys::mmap::Mmap;
    use core::ptr::NonNull;
    use rustix::mm::{MprotectFlags, mprotect};

    /// A page that is accessible unless an interrupt is requested.
    ///
    /// It is followed by a page that is never accessible. Revoking access then
    /// extends that inaccessible mapping instead of splitting a mapping that the
    /// kernel merged with its neighbors, so an interrupt does not need another
    /// mapping and cannot fail when the process has reached its limit of them.
    pub struct InterruptPage(Mmap);

    impl InterruptPage {
        pub fn new() -> Result<Self> {
            let page = HostAlignedByteCount::host_page_size();
            let page = Self(Mmap::reserve(page.checked_add(page)?)?);
            page.restore()?;
            Ok(page)
        }

        pub fn as_non_null(&self) -> NonNull<u8> {
            self.0.as_send_sync_ptr().as_non_null()
        }

        pub fn revoke(&self) -> Result<()> {
            // SAFETY: this page is owned by `self` and only ever accessed by
            // compiled code, whose faults on it are registered as traps.
            unsafe {
                mprotect(
                    self.as_non_null().as_ptr().cast(),
                    HostAlignedByteCount::host_page_size().byte_count(),
                    MprotectFlags::empty(),
                )?;
            }
            Ok(())
        }

        pub fn restore(&self) -> Result<()> {
            // SAFETY: the range is in bounds of this mapping.
            unsafe {
                self.0.make_accessible(
                    HostAlignedByteCount::ZERO,
                    HostAlignedByteCount::host_page_size(),
                )
            }
        }
    }
}

#[cfg(not(all(unix, has_native_signals, has_virtual_memory)))]
mod imp {
    use crate::prelude::*;
    use core::ptr::NonNull;

    pub enum InterruptPage {}

    impl InterruptPage {
        pub fn new() -> Result<Self> {
            bail!("interrupt pages are not supported on this platform")
        }

        pub fn as_non_null(&self) -> NonNull<u8> {
            match *self {}
        }

        pub fn revoke(&self) -> Result<()> {
            match *self {}
        }

        pub fn restore(&self) -> Result<()> {
            match *self {}
        }
    }
}
