use std::{ops, ptr, slice};

use super::ffi::*;

pub struct Frame {
    surface: IOSurfaceRef,
    locked: bool,
    bgra: &'static [u8],
    bgra_stride: usize,
}

impl Frame {
    pub unsafe fn new(surface: IOSurfaceRef) -> Frame {
        CFRetain(surface);
        IOSurfaceIncrementUseCount(surface);

        Frame {
            surface,
            locked: false,
            bgra: &[],
            bgra_stride: 0,
        }
    }

    pub fn stride(&self) -> usize {
        self.bgra_stride
    }

    pub fn surface_to_bgra(&mut self, h: usize) {
        unsafe {
            if !self.locked {
                IOSurfaceLock(self.surface, SURFACE_LOCK_READ_ONLY, ptr::null_mut());
                self.locked = true;
            }
            let plane0 = IOSurfaceGetBaseAddressOfPlane(self.surface, 0) as *const u8;
            self.bgra_stride = IOSurfaceGetBytesPerRowOfPlane(self.surface, 0);
            let len = self.bgra_stride.saturating_mul(h);
            self.bgra = if plane0.is_null() || len == 0 {
                &[]
            } else {
                slice::from_raw_parts(plane0, len)
            };
        }
    }
}

impl ops::Deref for Frame {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        self.bgra
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        unsafe {
            if self.locked {
                IOSurfaceUnlock(self.surface, SURFACE_LOCK_READ_ONLY, ptr::null_mut());
            }

            IOSurfaceDecrementUseCount(self.surface);
            CFRelease(self.surface);
        }
    }
}
