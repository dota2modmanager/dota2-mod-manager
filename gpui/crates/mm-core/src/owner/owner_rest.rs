//! The app in the tray, beside a running game: what it can read again is let go. The game's pak01
//! index, its item table and everything worked out of the table are a few hundred megabytes that
//! only a window on the screen asks for; each comes back with the first ask, in a fraction of a
//! second.

use crate::owner::Owner;

/// Let go of what can be read again. False, and nothing done, while something is being written or
/// built: it reads those very things.
pub fn rest(o: &Owner) -> bool {
    if o.busy() {
        return false;
    }
    o.core().schema.rest();
    crate::fx_in_use::let_go();
    crate::schema::stock_files::let_go();
    crate::vpk_shared::let_go();
    crate::memo::let_go();
    crate::worn_mods::let_go();
    give_back();
    leave_memory();
    true
}

/// The pages of a window nobody sees leave the memory: the game beside it has them, and what the
/// window needs when it comes back is brought in as it is touched.
fn leave_memory() {
    #[cfg(windows)]
    // SAFETY: this process's own handle; both sizes at -1 is the documented way to ask for it
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// Freed memory handed back to the system: Windows' heap keeps it for itself otherwise.
#[cfg(windows)]
pub fn give_back() {
    use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapOptimizeResources, HeapSetInformation};
    // HEAP_OPTIMIZE_RESOURCES_INFORMATION, which windows-sys leaves out: its version, and no flags
    let ask: [u32; 2] = [1, 0];
    // SAFETY: this process's own heap; the call only reads the struct it is given
    unsafe {
        HeapSetInformation(
            GetProcessHeap(),
            HeapOptimizeResources,
            std::ptr::from_ref(&ask).cast(),
            std::mem::size_of_val(&ask),
        );
    }
}

#[cfg(not(windows))]
pub fn give_back() {}
