//! Local extension for GPU-produced atlas tiles. The editor has one window per
//! process. Keep registration local to its UI thread, without retaining a device.
use crate::{DeviceErrorState, WgpuContext};
use gpui::{DevicePixels, ImageId, Size};
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{Arc, Weak},
};

#[derive(Clone)]
pub struct Context {
    pub device: Arc<wgpu::Device>,
    pub queue: Arc<wgpu::Queue>,
    pub errors: Arc<DeviceErrorState>,
    pub format: wgpu::TextureFormat,
    pub adapter: wgpu::AdapterInfo,
}
impl Context {
    pub fn current() -> Option<Self> {
        CURRENT.with(|c| {
            let guard = c.borrow();
            let v = guard.as_ref()?;
            let errors = v.errors.upgrade()?;
            if errors.device_lost() {
                return None;
            }
            Some(Self {
                device: v.device.upgrade()?,
                queue: v.queue.upgrade()?,
                errors,
                format: v.format,
                adapter: v.adapter.clone(),
            })
        })
    }
}
struct Current {
    device: Weak<wgpu::Device>,
    queue: Weak<wgpu::Queue>,
    errors: Weak<DeviceErrorState>,
    format: wgpu::TextureFormat,
    adapter: wgpu::AdapterInfo,
}
pub(crate) fn publish(c: &WgpuContext) {
    CURRENT.with(|slot| {
        slot.replace(Some(Current {
            device: Arc::downgrade(&c.device),
            queue: Arc::downgrade(&c.queue),
            errors: Arc::downgrade(c.errors()),
            format: c.color_texture_format(),
            adapter: c.adapter.get_info(),
        }))
    });
}
thread_local! {
 static CURRENT: RefCell<Option<Current>>=const{RefCell::new(None)};
 static FRAMES: RefCell<HashMap<ImageId,Weak<Frame>>>=RefCell::new(HashMap::new());
}
type CopyFrame =
    dyn Fn(&wgpu::Device, &wgpu::Queue, &wgpu::Texture) -> anyhow::Result<()> + Send + Sync;
pub struct Frame {
    pub(crate) size: Size<DevicePixels>,
    pub(crate) device: Arc<wgpu::Device>,
    pub(crate) copy: Box<CopyFrame>,
}
impl Frame {
    pub fn new(
        width: u32,
        height: u32,
        device: Arc<wgpu::Device>,
        copy: impl Fn(&wgpu::Device, &wgpu::Queue, &wgpu::Texture) -> anyhow::Result<()>
        + Send
        + Sync
        + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            size: gpui::size(width.into(), height.into()),
            device,
            copy: Box::new(copy),
        })
    }
    pub fn register(self: &Arc<Self>, id: ImageId) -> Registration {
        FRAMES.with(|m| {
            m.borrow_mut().insert(id, Arc::downgrade(self));
        });
        Registration(id, self.clone())
    }
}
pub struct Registration(ImageId, #[allow(dead_code)] Arc<Frame>);
impl Drop for Registration {
    fn drop(&mut self) {
        let _ = FRAMES.try_with(|m| m.borrow_mut().remove(&self.0));
    }
}
pub(crate) fn lookup(id: ImageId) -> Option<Arc<Frame>> {
    FRAMES.with(|m| m.borrow().get(&id).and_then(Weak::upgrade))
}
