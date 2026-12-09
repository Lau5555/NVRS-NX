//! Presentation through a deko3d swapchain on the Horizon NWindow.
use std::{
    any::Any,
    borrow::Borrow,
    ffi::c_void,
    ptr::NonNull,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

use wgpu_hal as hal;
use wgpu_types as wgt;

use super::{dk, ffi, Api, Context, Fence, Handle, NativeTexture, Texture};

const FORMATS: [wgt::TextureFormat; 2] = [wgt::TextureFormat::Rgba8UnormSrgb, wgt::TextureFormat::Rgba8Unorm];

/// The vblank interval the swap chain presents at, set by the settings panel's frame limit
/// (`frame_rate::panel`): 2 waits two vblanks (30 Hz on the console's 60), 1 one (60 Hz). deko3d
/// takes 1 to 3.
static INTERVAL: AtomicU32 = AtomicU32::new(2);

/// The swap chain presents at `interval` vblanks from the next acquired image on; a chain made
/// after this uses it too. Called from the panel, once per change of the frame limit.
pub fn set_present_interval(interval: u32) {
    INTERVAL.store(interval.clamp(1, 3), Ordering::Relaxed);
}

/// The interval the next presented image waits for ([`set_present_interval`]).
pub fn present_interval() -> u32 {
    INTERVAL.load(Ordering::Relaxed)
}

#[derive(Debug)]
struct Swapchain {
    handle: Handle,
    textures: Vec<Texture>,
    /// The interval the chain was last told ([`set_present_interval`]), so a change reaches a chain
    /// already running without making it again.
    interval: u32,
    _ctx: Context,
}

impl Drop for Swapchain {
    fn drop(&mut self) {
        // Waits for the queue to go idle, so no submitted work still renders to the images.
        unsafe { ffi::dkp_swapchain_free(self.handle.ptr()) };
    }
}

#[derive(Debug)]
pub struct Surface {
    window: NonNull<c_void>,
    swapchain: Mutex<Option<Swapchain>>,
    /// The configuration last taken and the context it was taken on: a frame that finds no swap
    /// chain makes one from these ([`Surface::remake`]), so presenting comes back without wgpu
    /// configuring the surface again. Run 51 counted 79 configures and not one reached deko3d.
    again: Mutex<Option<(Context, hal::SurfaceConfiguration)>>,
}

// The NWindow is the process's default window; libnx serializes access to it.
unsafe impl Send for Surface {}
unsafe impl Sync for Surface {}

#[derive(Debug)]
pub struct SurfaceTexture {
    texture: Texture,
    slot: i32,
    swapchain: NonNull<c_void>,
}

unsafe impl Send for SurfaceTexture {}
unsafe impl Sync for SurfaceTexture {}

impl hal::DynResource for SurfaceTexture {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

impl hal::DynSurfaceTexture for SurfaceTexture {}

impl Borrow<Texture> for SurfaceTexture {
    fn borrow(&self) -> &Texture {
        &self.texture
    }
}

impl Borrow<dyn hal::DynTexture> for SurfaceTexture {
    fn borrow(&self) -> &dyn hal::DynTexture {
        &self.texture
    }
}

impl Surface {
    pub(super) fn new(window: NonNull<c_void>) -> Self {
        Self { window, swapchain: Mutex::new(None), again: Mutex::new(None) }
    }

    pub(super) fn capabilities(&self) -> hal::SurfaceCapabilities {
        let (mut width, mut height) = (0, 0);
        let rc = unsafe { ffi::nwindowGetDimensions(self.window.as_ptr(), &mut width, &mut height) };
        hal::SurfaceCapabilities {
            #[cfg(not(feature = "wgpu-30"))]
            formats: FORMATS.to_vec(),
            // wgpu-hal 30 lists each format's color spaces; the compositor shows sRGB.
            #[cfg(feature = "wgpu-30")]
            formats: FORMATS
                .iter()
                .map(|&format| wgt::SurfaceFormatCapabilities { format, color_spaces: wgt::SurfaceColorSpaces::SRGB })
                .collect(),
            maximum_frame_latency: 1..=2,
            current_extent: (rc == 0 && width > 0).then_some(wgt::Extent3d { width, height, depth_or_array_layers: 1 }),
            usage: wgt::TextureUses::COLOR_TARGET | wgt::TextureUses::COPY_SRC | wgt::TextureUses::COPY_DST,
            present_modes: vec![wgt::PresentMode::Fifo],
            composite_alpha_modes: vec![wgt::CompositeAlphaMode::Opaque],
        }
    }

    pub(super) fn present(&self, texture: SurfaceTexture) -> Result<(), hal::SurfaceError> {
        if unsafe { ffi::dkp_present(texture.swapchain.as_ptr(), texture.slot) } {
            // Marked once: the first image that actually reaches the screen is the milestone after
            // the shader compiles.
            static FIRST_PRESENT: AtomicBool = AtomicBool::new(true);
            if FIRST_PRESENT.swap(false, Ordering::Relaxed) {
                super::shader::mark("[deko3d] frame 0 presentado");
            }
            Ok(())
        } else {
            // The image never reached the screen, and the chain's images are gone with it: the swap
            // chain is dropped here, so the next frame makes it again ([`Surface::remake`]) and the
            // picture comes back instead of staying frozen on the last frame shown (run 51).
            *self.swapchain.lock().unwrap() = None;
            // An image the compositor no longer gives: said on the first and every 300th, which is
            // what tells a frozen screen (fails every time) from one lost image.
            static FAILED: AtomicU32 = AtomicU32::new(0);
            let n = FAILED.fetch_add(1, Ordering::Relaxed) + 1;
            if n == 1 || n % 300 == 0 {
                super::shader::mark(&format!(
                    "[deko3d] present #{n} falló: la imagen no llega a la pantalla"
                ));
            }
            Err(hal::SurfaceError::Lost)
        }
    }
}

impl Surface {
    /// The swap chain `config` asks for, made now: the one it replaces goes first (its free waits
    /// for the queue, so no image is freed under a submit). Why not when deko3d refuses an image or
    /// the chain.
    fn make(&self, device: &Context, config: &hal::SurfaceConfiguration) -> Result<(), hal::SurfaceError> {
        let mut swapchain = self.swapchain.lock().unwrap();
        *swapchain = None;
        let format = match config.format {
            wgt::TextureFormat::Rgba8UnormSrgb => dk::DkImageFormat_RGBA8_Unorm_sRGB,
            wgt::TextureFormat::Rgba8Unorm => dk::DkImageFormat_RGBA8_Unorm,
            _ => return Err(hal::SurfaceError::Other("deko3d swapchains are RGBA8")),
        };
        let size = wgt::Extent3d { width: config.extent.width, height: config.extent.height, depth_or_array_layers: 1 };
        let count = (config.maximum_frame_latency + 1).clamp(2, 3);
        let mut textures = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let desc = ffi::TextureDesc {
                ty: dk::DkImageType_2D,
                format,
                flags: dk::DkImageFlags_UsageRender | dk::DkImageFlags_UsagePresent | dk::DkImageFlags_HwCompression,
                width: size.width,
                height: size.height,
                depth: 1,
                mips: 1,
                samples: 1,
            };
            let handle = Handle::new(unsafe { ffi::dkp_texture(device.ptr(), &desc) })
                .ok_or(hal::SurfaceError::Device(hal::DeviceError::OutOfMemory))?;
            textures.push(Texture(Arc::new(NativeTexture {
                handle, format: config.format, dimension: wgt::TextureDimension::D2, size, mips: 1, samples: 1,
            })));
        }
        let raw: Vec<*mut c_void> = textures.iter().map(Texture::ptr).collect();
        // Cleared to black first: Bevy presents its first frame before drawing to it.
        let handle = Handle::new(unsafe { ffi::dkp_swapchain(device.ptr(), self.window.as_ptr(), raw.as_ptr(), count, size.width, size.height) })
            .ok_or(hal::SurfaceError::Lost)?;
        // El intervalo lo pide el límite de frames del panel: dos vblanks (33,33 ms a 60 Hz) a 30
        // FPS, que es lo que dejó el present sin pelear con el juego por el mismo vblank en el # 55,
        // y uno en 40, 60 o sin límite. Uno menos que dos vblanks duplica el trabajo del juego por
        // frame y a 30 FPS no cambia nada.
        let interval = present_interval();
        unsafe { ffi::dkp_swapchain_interval(handle.ptr(), interval) };
        *swapchain = Some(Swapchain { handle, textures, interval, _ctx: device.clone() });
        Ok(())
    }

    /// The swap chain made again from the last configuration, without wgpu asking for it, and why.
    /// A frame that finds none makes one here instead of answering `Outdated` until wgpu configures
    /// the surface again — which, in run 51, it never did: the picture stayed on the loading screen
    /// with the game, the audio and the pads alive.
    fn remake(&self, why: &str) {
        let taken = self.again.lock().unwrap().clone();
        let Some((device, config)) = taken else {
            return;
        };
        let (width, height) = (config.extent.width, config.extent.height);
        super::shader::mark(&format!(
            "[deko3d] swapchain {width}x{height}: hecha de nuevo ({why})"
        ));
        if let Err(error) = self.make(&device, &config) {
            super::shader::mark(&format!(
                "[deko3d] swapchain {width}x{height} no se pudo hacer de nuevo ({why}): {error:?}"
            ));
        }
    }

    /// An image of the swap chain now: its slot, or `-1` when the compositor gives none; `None`
    /// when there is no swap chain to ask.
    fn acquire_slot(&self) -> Option<i32> {
        let mut guard = self.swapchain.lock().unwrap();
        let swapchain = guard.as_mut()?;
        // El límite de frames cambió desde el último frame: la cadena en marcha lo aprende aquí, en
        // vez de esperar a que wgpu la haga de nuevo (que no lo hace: `configure` es raro).
        let wanted = present_interval();
        if swapchain.interval != wanted {
            unsafe { ffi::dkp_swapchain_interval(swapchain.handle.ptr(), wanted) };
            swapchain.interval = wanted;
            super::shader::mark(&format!("[deko3d] swapchain: {wanted} vblank(s) por frame"));
        }
        Some(unsafe { ffi::dkp_acquire(swapchain.handle.ptr()) })
    }
}

impl hal::Surface for Surface {
    type A = Api;

    unsafe fn configure(&self, device: &Context, config: &hal::SurfaceConfiguration) -> Result<(), hal::SurfaceError> {
        // The one step that can leave the screen frozen with the game running: a swapchain that
        // fails loses the surface for good (every later present answers Lost, which the game's
        // D3D9 layer drops). It is marked before, after and when it fails.
        let started = std::time::Instant::now();
        let (width, height) = (config.extent.width, config.extent.height);
        super::shader::mark(&format!("[deko3d] swapchain {width}x{height}: empieza"));
        // Kept for the frames that find none: the configuration wgpu took, and the context that
        // has to make it.
        *self.again.lock().unwrap() = Some((device.clone(), config.clone()));
        let done = self.make(device, config);
        match &done {
            Ok(()) => super::shader::mark(&format!(
                "[deko3d] swapchain {width}x{height}: hecha en {} ms",
                started.elapsed().as_millis()
            )),
            Err(error) => super::shader::mark(&format!(
                "[deko3d] swapchain {width}x{height} falló: {error:?}"
            )),
        }
        done
    }

    unsafe fn unconfigure(&self, _: &Context) {
        *self.swapchain.lock().unwrap() = None;
        // A surface wgpu drops keeps no configuration: nothing is made again for it.
        *self.again.lock().unwrap() = None;
    }

    unsafe fn acquire_texture(&self, _timeout: Option<std::time::Duration>, _fence: &Fence) -> Result<hal::AcquiredSurfaceTexture<Api>, hal::SurfaceError> {
        // Blocks until the compositor releases an image (vsync pacing); the queue waits for it on the GPU.
        let started = std::time::Instant::now();
        let mut asked = self.acquire_slot();
        if !matches!(asked, Some(slot) if slot >= 0) {
            // No swap chain at all, or the compositor gave no image (a chain whose images were
            // never given back, e.g. a present that failed): made again from the last
            // configuration and asked once more, in this same frame.
            self.remake(if asked.is_none() {
                "no había swap chain"
            } else {
                "el compositor no dio imagen"
            });
            asked = self.acquire_slot();
        }
        let Some(slot) = asked.filter(|&slot| slot >= 0) else {
            return Err(if asked.is_some() {
                hal::SurfaceError::Lost
            } else {
                hal::SurfaceError::Outdated
            });
        };
        // Seconds here are the drawing side stopped, not the game: the wait says so in the log.
        let waited = started.elapsed();
        if waited >= std::time::Duration::from_millis(2000) {
            super::shader::mark(&format!(
                "[deko3d] esperé {} ms por una imagen del compositor",
                waited.as_millis()
            ));
        }
        let guard = self.swapchain.lock().unwrap();
        let swapchain = guard.as_ref().ok_or(hal::SurfaceError::Outdated)?;
        let texture = usize::try_from(slot).ok().and_then(|s| swapchain.textures.get(s)).ok_or(hal::SurfaceError::Lost)?;
        Ok(hal::AcquiredSurfaceTexture {
            texture: SurfaceTexture { texture: texture.clone(), slot, swapchain: swapchain.handle.0 },
            suboptimal: false,
        })
    }

    unsafe fn discard_texture(&self, texture: SurfaceTexture) {
        // NWindow needs the buffer back; queueing it shows the previous contents.
        let _ = self.present(texture);
    }
}
