use crate::{quartz, Frame, Pixfmt};
use std::{
    io,
    sync::{Arc, Condvar, Mutex},
};

pub struct Capturer {
    inner: quartz::Capturer,
    saved_raw_data: Vec<u8>,
    frame: Arc<(Mutex<Option<quartz::Frame>>, Condvar)>,
}

impl Capturer {
    pub fn new(display: Display) -> io::Result<Capturer> {
        let frame = Arc::new((Mutex::new(None), Condvar::new()));

        let f = frame.clone();
        let inner = quartz::Capturer::new(
            display.0,
            display.width(),
            display.height(),
            quartz::PixelFormat::Argb8888,
            Default::default(),
            move |inner| {
                let (lock, cvar) = &*f;
                let old = match lock.lock() {
                    Ok(mut guard) => guard.replace(inner),
                    Err(_) => None,
                };
                cvar.notify_one();
                drop(old);
            },
        )
        .map_err(|_| io::Error::from(io::ErrorKind::Other))?;

        Ok(Capturer {
            inner,
            frame,
            saved_raw_data: Vec::new(),
        })
    }

    pub fn width(&self) -> usize {
        self.inner.width()
    }

    pub fn height(&self) -> usize {
        self.inner.height()
    }
}

impl crate::TraitCapturer for Capturer {
    fn frame<'a>(&'a mut self, timeout_ms: std::time::Duration) -> io::Result<Frame<'a>> {
        let (lock, cvar) = &*self.frame;
        let mut guard = lock
            .lock()
            .map_err(|_| io::Error::from(io::ErrorKind::Other))?;
        if guard.is_none() && !timeout_ms.is_zero() {
            guard = cvar
                .wait_timeout_while(guard, timeout_ms, |f| f.is_none())
                .map_err(|_| io::Error::from(io::ErrorKind::Other))?
                .0;
        }
        let frame = guard.take();
        drop(guard);

        match frame {
            Some(mut frame) => {
                frame.lock_bgra(self.width(), self.height())?;
                // FrameComplete can also describe a redraw with identical pixels.
                crate::would_block_if_equal(&mut self.saved_raw_data, &frame)?;
                Ok(Frame::PixelBuffer(PixelBuffer {
                    source: PixelSource::Screen(frame),
                    width: self.width(),
                    height: self.height(),
                }))
            }
            None => Err(io::ErrorKind::WouldBlock.into()),
        }
    }
}

enum PixelSource<'a> {
    Screen(quartz::Frame),
    Bytes {
        data: &'a [u8],
        pixfmt: Pixfmt,
        stride: usize,
    },
}

pub struct PixelBuffer<'a> {
    source: PixelSource<'a>,
    width: usize,
    height: usize,
}

impl<'a> PixelBuffer<'a> {
    /// Wraps tightly packed data (e.g. RGBA from a camera).
    pub fn new(data: &'a [u8], pixfmt: Pixfmt, width: usize, height: usize) -> Self {
        let stride = width * pixfmt.bytes_per_pixel();
        PixelBuffer {
            source: PixelSource::Bytes {
                data,
                pixfmt,
                stride,
            },
            width,
            height,
        }
    }
}

impl<'a> crate::TraitPixelBuffer for PixelBuffer<'a> {
    fn data(&self) -> &[u8] {
        match &self.source {
            PixelSource::Screen(frame) => &**frame,
            PixelSource::Bytes { data, .. } => data,
        }
    }

    fn width(&self) -> usize {
        self.width
    }

    fn height(&self) -> usize {
        self.height
    }

    fn stride(&self) -> Vec<usize> {
        match &self.source {
            PixelSource::Screen(frame) => vec![frame.stride()],
            PixelSource::Bytes { stride, .. } => vec![*stride],
        }
    }

    fn pixfmt(&self) -> Pixfmt {
        match &self.source {
            PixelSource::Screen(_) => Pixfmt::BGRA,
            PixelSource::Bytes { pixfmt, .. } => *pixfmt,
        }
    }
}

pub struct Display(quartz::Display);

impl Display {
    pub fn primary() -> io::Result<Display> {
        Ok(Display(quartz::Display::primary()))
    }

    pub fn all() -> io::Result<Vec<Display>> {
        Ok(quartz::Display::online()
            .map_err(|_| io::Error::from(io::ErrorKind::Other))?
            .into_iter()
            .map(Display)
            .collect())
    }

    pub fn width(&self) -> usize {
        self.0.width()
    }

    pub fn height(&self) -> usize {
        self.0.height()
    }

    pub fn scale(&self) -> f64 {
        self.0.scale()
    }

    pub fn name(&self) -> String {
        self.0.id().to_string()
    }

    pub fn is_online(&self) -> bool {
        self.0.is_online()
    }

    pub fn origin(&self) -> (i32, i32) {
        let o = self.0.bounds().origin;
        (o.x as _, o.y as _)
    }

    pub fn is_primary(&self) -> bool {
        self.0.is_primary()
    }
}
