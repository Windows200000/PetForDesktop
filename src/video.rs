//! Reads video files with Windows' own decoder (Media Foundation): used only by the one-off test
//! modes that replay a screen recording against the follow code.

use windows::core::HSTRING;
use windows::Win32::Media::MediaFoundation::*;

thread_local! {
    /// How the last decode read its buffers (for the info file).
    pub static LAST_INFO: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// One decoded frame: time in seconds and 0x00RRGGBB pixels, top row first.
pub struct Frame {
    pub t: f64,
    pub px: Vec<u32>,
}

/// Decodes every frame of `path` (calling `each` per frame so not all must be kept).
/// Returns the frame size.
pub fn decode(path: &str, mut each: impl FnMut(Frame, i32, i32)) -> Result<(i32, i32), String> {
    unsafe {
        MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|e| format!("MFStartup: {e}"))?;
        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 1).map_err(|e| format!("attributes: {e}"))?;
        let attrs = attrs.ok_or("no attributes")?;
        attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).map_err(|e| e.to_string())?;
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), &attrs).map_err(|e| format!("open {path}: {e}"))?;
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let mt = MFCreateMediaType().map_err(|e| e.to_string())?;
        mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| e.to_string())?;
        mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(|e| e.to_string())?;
        reader.SetCurrentMediaType(stream, None, &mt).map_err(|e| format!("RGB32: {e}"))?;
        let cur = reader.GetCurrentMediaType(stream).map_err(|e| e.to_string())?;
        let size = cur.GetUINT64(&MF_MT_FRAME_SIZE).map_err(|e| e.to_string())?;
        let (w, h) = ((size >> 32) as i32, (size & 0xFFFF_FFFF) as i32);
        let mut dbg = String::new();
        let stride = cur.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|s| s as i32).unwrap_or(w * 4);
        loop {
            let (mut flags, mut ts) = (0u32, 0i64);
            let mut sample: Option<IMFSample> = None;
            reader
                .ReadSample(stream, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample))
                .map_err(|e| format!("read: {e}"))?;
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
            let Some(s) = sample else { continue };
            let buf = s.ConvertToContiguousBuffer().map_err(|e| e.to_string())?;
            // the decoder pads frames to whole 16 px blocks: derive the row pitch from the buffer size
            let mut p: *mut u8 = std::ptr::null_mut();
            let mut len = 0u32;
            buf.Lock(&mut p, None, Some(&mut len)).map_err(|e| e.to_string())?;
            let (wa, ha) = ((w + 15) / 16 * 16, (h + 15) / 16 * 16);
            let len = len as i32;
            let stride = if len == wa * ha * 4 || len == wa * h * 4 { wa * 4 } else if len == w * h * 4 { w * 4 } else { stride };
            if dbg.is_empty() {
                dbg = format!("buffer {len} bytes, frame {w}x{h}, row pitch {stride}");
            }
            let mut px = Vec::with_capacity((w * h) as usize);
            for y in 0..h {
                // Lock2D points at the top row (a negative pitch walks up through memory)
                let src = std::slice::from_raw_parts(p.offset((y * stride) as isize) as *const u32, w as usize);
                px.extend(src.iter().map(|c| c & 0x00FF_FFFF));
            }
            let _ = buf.Unlock();
            each(Frame { t: ts as f64 / 1e7, px }, w, h);
        }
        let _ = MFShutdown();
        eprintln!("{dbg}");
        LAST_INFO.with(|i| *i.borrow_mut() = dbg);
        Ok((w, h))
    }
}
