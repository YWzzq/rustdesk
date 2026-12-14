use block::{Block, ConcreteBlock};
use hbb_common::libc::c_void;
use std::{
    ptr,
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};

use super::config::Config;
use super::display::Display;
use super::ffi::*;
use super::frame::Frame;

// If stop is delayed, the callback takes ownership of the two retained handles.
// Never release a started stream before CoreGraphics reports Stopped.
enum StopState {
    Running,
    Stopped,
    Deferred(CGDisplayStreamRef, DispatchQueue),
}

impl StopState {
    fn stopped(&mut self) -> Option<(CGDisplayStreamRef, DispatchQueue)> {
        match std::mem::replace(self, Self::Stopped) {
            Self::Deferred(stream, queue) => Some((stream, queue)),
            _ => None,
        }
    }

    fn defer_if_running(&mut self, stream: CGDisplayStreamRef, queue: DispatchQueue) -> bool {
        if matches!(self, Self::Stopped) {
            return false;
        }
        *self = Self::Deferred(stream, queue);
        true
    }
}

pub struct Capturer {
    stream: CGDisplayStreamRef,
    queue: DispatchQueue,

    width: usize,
    height: usize,
    format: PixelFormat,
    display: Display,
    stopped: Arc<(Mutex<StopState>, Condvar)>,
}

impl Capturer {
    pub fn new<F: Fn(Frame) + 'static>(
        display: Display,
        width: usize,
        height: usize,
        format: PixelFormat,
        config: Config,
        handler: F,
    ) -> Result<Capturer, CGError> {
        let stopped = Arc::new((Mutex::new(StopState::Running), Condvar::new()));
        let cloned_stopped = stopped.clone();
        let handler: FrameAvailableHandler =
            ConcreteBlock::new(move |status, _, surface: IOSurfaceRef, _| {
                use self::CGDisplayStreamFrameStatus::*;
                if status == Stopped {
                    let (lock, cvar) = &*cloned_stopped;
                    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                    let deferred = guard.stopped();
                    drop(guard);
                    cvar.notify_one();
                    if let Some((stream, queue)) = deferred {
                        unsafe {
                            CFRelease(stream);
                            dispatch_release(queue);
                        }
                    }
                    return;
                }
                if status == FrameComplete && !surface.is_null() {
                    handler(unsafe { Frame::new(surface) });
                }
            })
            .copy();

        let queue = unsafe {
            dispatch_queue_create(
                b"quadrupleslap.scrap\0".as_ptr() as *const i8,
                ptr::null_mut(),
            )
        };

        if queue.is_null() {
            return Err(CGError::Failure);
        }
        let stream = unsafe {
            let config = config.build();
            let stream = CGDisplayStreamCreateWithDispatchQueue(
                display.id(),
                width,
                height,
                format,
                config,
                queue,
                &*handler as *const Block<_, _> as *const c_void,
            );
            CFRelease(config);
            stream
        };

        if stream.is_null() {
            unsafe { dispatch_release(queue) };
            return Err(CGError::CannotComplete);
        }
        match unsafe { CGDisplayStreamStart(stream) } {
            CGError::Success => Ok(Capturer {
                stream,
                queue,
                width,
                height,
                format,
                display,
                stopped,
            }),
            x => {
                unsafe {
                    CFRelease(stream);
                    dispatch_release(queue);
                }
                Err(x)
            }
        }
    }

    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn format(&self) -> PixelFormat {
        self.format
    }
    pub fn display(&self) -> Display {
        self.display
    }
}

impl Drop for Capturer {
    fn drop(&mut self) {
        unsafe {
            let result = CGDisplayStreamStop(self.stream);
            let (lock, cvar) = &*self.stopped;
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            if result == CGError::Success {
                guard = cvar
                    .wait_timeout_while(guard, Duration::from_secs(1), |s| {
                        matches!(s, StopState::Running)
                    })
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
            }
            if guard.defer_if_running(self.stream, self.queue) {
                drop(guard);
                hbb_common::log::trace!("Deferring display stream cleanup: {:?}", result);
                return;
            }
            drop(guard);
            CFRelease(self.stream);
            dispatch_release(self.queue);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_side_gets_the_stream_and_queue_for_cleanup() {
        let mut handles = [0u8, 0u8];
        let stream = ptr::addr_of_mut!(handles[0]).cast();
        let queue = ptr::addr_of_mut!(handles[1]).cast();
        let mut normal = StopState::Running;
        assert_eq!(normal.stopped(), None);
        assert!(!normal.defer_if_running(stream, queue));

        let mut delayed = StopState::Running;
        assert!(delayed.defer_if_running(stream, queue));
        assert_eq!(delayed.stopped(), Some((stream, queue)));
        assert_eq!(delayed.stopped(), None);
    }
}
