//! wl_shm, wl_shm_pool, wl_buffer (shm-backed).

use crate::state::State;
use memmap2::{MmapOptions, MmapRaw};
use std::fs::File;
use std::sync::{Arc, Mutex};
use wayland_server::protocol::{
    wl_buffer::{self, WlBuffer},
    wl_shm::{self, Format, WlShm},
    wl_shm_pool::{self, WlShmPool},
};
use wayland_server::{Dispatch, DisplayHandle, GlobalDispatch, New, DataInit, Client, Resource};

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<State, WlShm, ()>(1, ());
}

struct Pool {
    file: File,
    map: Mutex<MmapRaw>,
}

/// Geometry of an shm buffer inside its pool; the pixels are read with `ShmBuffer::with_data`.
pub struct ShmBuffer {
    pool: Arc<Pool>,
    pub offset: usize,
    pub width: i32,
    pub height: i32,
    pub stride: i32,
    pub format: Format,
}

impl ShmBuffer {
    /// Calls `f` with the buffer bytes, or `None` if the pool is smaller than the buffer (client shrank it).
    pub fn with_data<R>(&self, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
        let map = self.pool.map.lock().unwrap();
        let len = self.stride as usize * self.height as usize;
        if self.offset + len > map.len() {
            return None;
        }
        // Safety: the range is inside the mapping; the client may write concurrently, which is inherent to shm.
        Some(f(unsafe { std::slice::from_raw_parts(map.as_ptr().add(self.offset), len) }))
    }
}

impl ShmBuffer {
    /// Calls `f` with the buffer bytes for writing (a screenshot lands here), or `None` if the pool is smaller than the buffer.
    pub fn with_data_mut<R>(&self, f: impl FnOnce(&mut [u8]) -> R) -> Option<R> {
        let map = self.pool.map.lock().unwrap();
        let len = self.stride as usize * self.height as usize;
        if self.offset + len > map.len() {
            return None;
        }
        // Safety: as in `with_data`; the mapping is read-write and the pool lock is held.
        Some(f(unsafe { std::slice::from_raw_parts_mut(map.as_mut_ptr().add(self.offset), len) }))
    }
}

impl GlobalDispatch<WlShm, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, res: New<WlShm>, _: &(), init: &mut DataInit<'_, Self>) {
        let shm = init.init(res, ());
        shm.format(Format::Argb8888);
        shm.format(Format::Xrgb8888);
    }
}

impl Dispatch<WlShm, ()> for State {
    fn request(_: &mut Self, _: &Client, shm: &WlShm, req: wl_shm::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        let wl_shm::Request::CreatePool { id, fd, size } = req else { return };
        let file = File::from(fd);
        match (size > 0).then(|| MmapOptions::new().len(size as usize).map_raw(&file)) {
            Some(Ok(map)) => {
                init.init(id, Arc::new(Pool { file, map: Mutex::new(map) }));
            }
            _ => shm.post_error(wl_shm::Error::InvalidFd, "cannot map pool"),
        }
    }
}

impl Dispatch<WlShmPool, Arc<Pool>> for State {
    fn request(_: &mut Self, _: &Client, pool: &WlShmPool, req: wl_shm_pool::Request, data: &Arc<Pool>, _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match req {
            wl_shm_pool::Request::CreateBuffer { id, offset, width, height, stride, format } => {
                let Ok(format) = format.into_result() else { return pool.post_error(wl_shm::Error::InvalidFormat, "unknown format") };
                if !matches!(format, Format::Argb8888 | Format::Xrgb8888) {
                    return pool.post_error(wl_shm::Error::InvalidFormat, "format not advertised");
                }
                if offset < 0 || width <= 0 || height <= 0 || stride < width * 4 {
                    return pool.post_error(wl_shm::Error::InvalidStride, "bad buffer geometry");
                }
                init.init(id, ShmBuffer { pool: data.clone(), offset: offset as usize, width, height, stride, format });
            }
            wl_shm_pool::Request::Resize { size } => {
                let mut map = data.map.lock().unwrap();
                if size < 0 || (size as usize) < map.len() {
                    return pool.post_error(wl_shm::Error::InvalidStride, "pools only grow");
                }
                match MmapOptions::new().len(size as usize).map_raw(&data.file) {
                    Ok(m) => *map = m,
                    Err(_) => pool.post_error(wl_shm::Error::InvalidFd, "cannot remap pool"),
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WlBuffer, ShmBuffer> for State {
    fn request(_: &mut Self, _: &Client, _: &WlBuffer, _: wl_buffer::Request, _: &ShmBuffer, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}
