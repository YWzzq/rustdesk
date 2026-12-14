use std::{io, ops, ptr, slice};

use super::ffi::*;

pub struct Frame {
    surface: IOSurfaceRef,
    locked: bool,
    bgra: *const u8,
    len: usize,
    bgra_stride: usize,
}

fn bgra_len(width: usize, height: usize, stride: usize, capacity: usize) -> Option<usize> {
    if width == 0 || height == 0 || stride < width.checked_mul(4)? {
        return None;
    }
    let len = stride.checked_mul(height)?;
    (len <= capacity && len <= isize::MAX as usize).then_some(len)
}

impl Frame {
    /// # Safety
    /// `surface` must be a live, non-null IOSurface delivered by CGDisplayStream.
    pub unsafe fn new(surface: IOSurfaceRef) -> Frame {
        CFRetain(surface);
        IOSurfaceIncrementUseCount(surface);
        Frame {
            surface,
            locked: false,
            bgra: ptr::null(),
            len: 0,
            bgra_stride: 0,
        }
    }

    pub fn stride(&self) -> usize {
        self.bgra_stride
    }

    pub(crate) fn lock_bgra(&mut self, width: usize, height: usize) -> io::Result<()> {
        unsafe {
            let surface = self.surface;
            if !self.locked {
                let result = IOSurfaceLock(surface, SURFACE_LOCK_READ_ONLY, ptr::null_mut());
                if result != 0 {
                    return Err(io::Error::other(format!("IOSurfaceLock failed: {result}")));
                }
                self.locked = true;
            }
            // Plane zero also addresses non-planar surfaces. Check the actual plane
            // geometry, since a display change can invalidate the capture dimensions.
            let base = IOSurfaceGetBaseAddress(surface);
            let pixels = IOSurfaceGetBaseAddressOfPlane(surface, 0);
            if base.is_null()
                || pixels.is_null()
                || IOSurfaceGetPixelFormat(surface) != PixelFormat::Argb8888 as u32
                || IOSurfaceGetPlaneCount(surface) > 1
                || IOSurfaceGetWidthOfPlane(surface, 0) != width
                || IOSurfaceGetHeightOfPlane(surface, 0) != height
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let capacity = (pixels as usize)
                .checked_sub(base as usize)
                .and_then(|offset| IOSurfaceGetAllocSize(surface).checked_sub(offset))
                .ok_or(io::ErrorKind::InvalidData)?;
            let stride = IOSurfaceGetBytesPerRowOfPlane(surface, 0);
            let len =
                bgra_len(width, height, stride, capacity).ok_or(io::ErrorKind::InvalidData)?;
            self.bgra = pixels.cast();
            self.len = len;
            self.bgra_stride = stride;
        }
        Ok(())
    }
}

impl ops::Deref for Frame {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        if self.len == 0 {
            return &[];
        }
        // lock_bgra validates this range. Drop unlocks it after the last borrow ends.
        unsafe { slice::from_raw_parts(self.bgra, self.len) }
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

#[cfg(test)]
mod tests {
    use super::bgra_len;

    #[test]
    fn packed_bgra_respects_padding_and_rejects_short_or_overflowing_surfaces() {
        assert_eq!(bgra_len(1512, 982, 6080, 6080 * 982), Some(6080 * 982));
        assert_eq!(bgra_len(1512, 982, 6080, 6080 * 982 - 1), None);
        assert_eq!(bgra_len(1512, 982, 6047, usize::MAX), None);
        assert_eq!(bgra_len(0, 1, 4, 4), None);
        assert_eq!(bgra_len(usize::MAX, 1, 4, 4), None);
        assert_eq!(bgra_len(1, 2, usize::MAX, usize::MAX), None);
        assert_eq!(bgra_len(1, 1, usize::MAX, usize::MAX), None);
    }
}
