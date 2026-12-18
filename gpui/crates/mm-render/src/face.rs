//! Faces: how far each vertex of a mesh moves for a smile, a raised brow, an open jaw. The reader
//! lives in mm-core (`source2::face`); the renderer's own picture is what it adds up over.

pub use mm_core::source2::face::*;

use crate::scene::Image;

impl Picture for Image {
    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn top(&self) -> Option<&[u8]> {
        self.mips.first().map(Vec::as_slice)
    }
}
