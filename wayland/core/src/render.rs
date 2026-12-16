//! Vulkan renderer. Never blocks: one frame in flight, acquire with timeout 0, `render` returns `Busy`
//! while the previous frame is still on the GPU. shm pixels are copied into a staging buffer at commit,
//! so the client buffer can be released at once; the copy to the texture is recorded in the next frame.
//!
//! Targets: an offscreen image with CPU readback (host tests, lavapipe) or, on Android, a swapchain.

use ash::{khr, vk, Device, Entry, Instance};
use std::collections::HashMap;
use std::os::fd::{AsRawFd, BorrowedFd, AsFd, OwnedFd};

pub type R<T> = Result<T, String>;
fn e<E: std::fmt::Debug>(ctx: &'static str) -> impl FnOnce(E) -> String {
    move |x| format!("{ctx}: {x:?}")
}

const FORMAT: vk::Format = vk::Format::B8G8R8A8_UNORM;
const VERT: &[u8] = include_bytes!("../shaders/quad.vert.spv");
const FRAG: &[u8] = include_bytes!("../shaders/quad.frag.spv");

fn spv(b: &[u8]) -> Vec<u32> {
    b.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TexId(pub u32);

/// One textured rectangle: `rect` = x, y, w, h in output pixels; `uv` = u0, v0, du, dv.
pub struct Draw {
    pub tex: TexId,
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    /// surface opacity, 1.0 = as drawn (wp_alpha_modifier)
    pub alpha: f32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Frame {
    /// the previous frame is still on the GPU
    Busy,
    /// no target image available right now (swapchain not ready); try again
    Skipped,
    Submitted,
}

struct Tex {
    image: vk::Image,
    view: vk::ImageView,
    mem: vk::DeviceMemory,
    set: vk::DescriptorSet,
    w: u32,
    h: u32,
    has_data: bool,
    /// imported dma-buf: owned by a foreign queue family between frames
    external: bool,
    ext_layout: vk::ImageLayout,
    source: Source,
}

/// What it takes to make a texture again on a new device (after a GPU fault).
enum Source {
    /// the last pixels uploaded, tightly packed; empty before the first upload
    Pixels { opaque: bool, data: Vec<u8> },
    Dmabuf { fd: OwnedFd, fourcc: u32, offset: u32, stride: u32, modifier: u64 },
}

pub const DRM_FORMAT_ARGB8888: u32 = 0x3432_5241;
pub const DRM_FORMAT_XRGB8888: u32 = 0x3432_5258;
pub const DRM_FORMAT_ABGR8888: u32 = 0x3432_4241;
pub const DRM_FORMAT_XBGR8888: u32 = 0x3432_4258;
pub const DRM_FORMAT_ARGB2101010: u32 = 0x3033_5241;
pub const DRM_FORMAT_XRGB2101010: u32 = 0x3033_5258;
pub const DRM_FORMAT_ABGR2101010: u32 = 0x3033_4241;
pub const DRM_FORMAT_XBGR2101010: u32 = 0x3033_4258;
pub const DRM_FORMAT_ABGR16161616F: u32 = 0x4834_4241;
pub const DRM_FORMAT_MOD_LINEAR: u64 = 0;
pub const DRM_FORMAT_MOD_INVALID: u64 = 0x00ff_ffff_ffff_ffff;

/// Every dma-buf format the renderer knows: fourcc, the Vulkan format with the same memory layout, "alpha is not
/// used" (the X variants), bytes per pixel. A renderer offers those its device can import ([`Renderer::dmabuf_formats`]).
pub const DMABUF_FORMATS: [(u32, vk::Format, bool, u32); 9] = [
    (DRM_FORMAT_ARGB8888, vk::Format::B8G8R8A8_UNORM, false, 4),
    (DRM_FORMAT_XRGB8888, vk::Format::B8G8R8A8_UNORM, true, 4),
    (DRM_FORMAT_ABGR8888, vk::Format::R8G8B8A8_UNORM, false, 4),
    (DRM_FORMAT_XBGR8888, vk::Format::R8G8B8A8_UNORM, true, 4),
    (DRM_FORMAT_ARGB2101010, vk::Format::A2R10G10B10_UNORM_PACK32, false, 4),
    (DRM_FORMAT_XRGB2101010, vk::Format::A2R10G10B10_UNORM_PACK32, true, 4),
    (DRM_FORMAT_ABGR2101010, vk::Format::A2B10G10R10_UNORM_PACK32, false, 4),
    (DRM_FORMAT_XBGR2101010, vk::Format::A2B10G10R10_UNORM_PACK32, true, 4),
    (DRM_FORMAT_ABGR16161616F, vk::Format::R16G16B16A16_SFLOAT, false, 8),
];

/// Can the device sample a LINEAR dma-buf of this format?
unsafe fn can_import(instance: &Instance, pd: vk::PhysicalDevice, format: vk::Format) -> bool {
    let mut modifier = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default().drm_format_modifier(DRM_FORMAT_MOD_LINEAR).sharing_mode(vk::SharingMode::EXCLUSIVE);
    let mut external = vk::PhysicalDeviceExternalImageFormatInfo::default().handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
    let info = vk::PhysicalDeviceImageFormatInfo2::default()
        .format(format)
        .ty(vk::ImageType::TYPE_2D)
        .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
        .usage(vk::ImageUsageFlags::SAMPLED)
        .push_next(&mut external)
        .push_next(&mut modifier);
    let mut external_props = vk::ExternalImageFormatProperties::default();
    let mut props = vk::ImageFormatProperties2::default().push_next(&mut external_props);
    instance.get_physical_device_image_format_properties2(pd, &info, &mut props).is_ok()
        && external_props.external_memory_properties.external_memory_features.contains(vk::ExternalMemoryFeatureFlags::IMPORTABLE)
}

struct Staging {
    buf: vk::Buffer,
    mem: vk::DeviceMemory,
    tex: TexId,
}

struct Offscreen {
    image: vk::Image,
    view: vk::ImageView,
    mem: vk::DeviceMemory,
    readback: vk::Buffer,
    rmem: vk::DeviceMemory,
    w: u32,
    h: u32,
}

#[cfg(target_os = "android")]
struct Swap {
    surface: vk::SurfaceKHR,
    chain: vk::SwapchainKHR,
    views: Vec<vk::ImageView>,
    images: Vec<vk::Image>,
    done: Vec<vk::Semaphore>,
    extent: vk::Extent2D,
    window: *mut std::ffi::c_void,
}

enum Target {
    None,
    Offscreen(Offscreen),
    #[cfg(target_os = "android")]
    Swap(Swap),
}

/// The image a frame renders into.
#[derive(Clone, Copy)]
struct Dest {
    image: vk::Image,
    view: vk::ImageView,
    w: u32,
    h: u32,
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    index: u32,
}

pub struct Renderer {
    generation: u64,
    lost: bool,
    /// the Vulkan device's name (shown by `pave status`)
    pub device_name: String,
    /// the Vulkan API version the driver reports, "1.4"
    pub vulkan: String,
    _entry: Entry,
    instance: Instance,
    dev: Device,
    queue: vk::Queue,
    qf: u32,
    fd_d: Option<khr::external_memory_fd::Device>,
    dmabuf_formats: Vec<u32>,
    submitted: u64,
    completed: u64,
    mem_props: vk::PhysicalDeviceMemoryProperties,
    dr: khr::dynamic_rendering::Device,
    #[cfg(target_os = "android")]
    surf_i: khr::surface::Instance,
    #[cfg(target_os = "android")]
    android_i: khr::android_surface::Instance,
    #[cfg(target_os = "android")]
    sc: khr::swapchain::Device,
    #[cfg(target_os = "android")]
    pd: vk::PhysicalDevice,
    cmd_pool: vk::CommandPool,
    cb: vk::CommandBuffer,
    fence: vk::Fence,
    acquire: vk::Semaphore,
    sampler: vk::Sampler,
    dsl: vk::DescriptorSetLayout,
    dpool: vk::DescriptorPool,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    /// colour format the pipeline renders to (the swapchain's on Android, FORMAT offscreen)
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    target_fmt: vk::Format,
    texs: HashMap<TexId, Tex>,
    next_id: u32,
    pending: Vec<Staging>,
    inflight: Vec<Staging>,
    zombies: Vec<Tex>,
    in_flight: bool,
    /// swapchain image acquired by `ready()` for the next `render()`
    acquired: Option<Dest>,
    target: Target,
}

impl Renderer {
    /// A renderer drawing into an offscreen `w` x `h` image (host tests).
    pub fn offscreen(w: u32, h: u32) -> R<Self> {
        let mut r = unsafe { Self::new_inner()? };
        unsafe { r.create_offscreen(w, h)? };
        Ok(r)
    }

    /// A renderer without a target; `set_window` gives it one (Android).
    #[cfg(target_os = "android")]
    pub fn new() -> R<Self> {
        unsafe { Self::new_inner() }
    }

    /// Draws into `window` from now on. Takes over one reference of the `ANativeWindow`, released when the
    /// swapchain goes away. Also used on resize: the old swapchain is destroyed first.
    ///
    /// # Safety
    /// `window` must be a valid `ANativeWindow*` with one reference owned by the caller.
    #[cfg(target_os = "android")]
    pub unsafe fn set_window(&mut self, window: *mut std::ffi::c_void) -> R<()> {
        self.destroy_target();
        self.create_swapchain(window)
    }

    /// How many times the Vulkan device has been built anew.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The fourccs of [`DMABUF_FORMATS`] this device imports.
    pub fn dmabuf_formats(&self) -> &[u32] {
        &self.dmabuf_formats
    }

    /// The driver reported the device as lost (not every driver does: see the stderr watch in android.rs).
    pub fn lost(&self) -> bool {
        self.lost
    }

    /// After a GPU fault: a new Vulkan device, the same target and every texture under its old id. If the driver cannot make a new
    /// device the old one is kept and the error returned.
    pub fn recover(&mut self) -> R<()> {
        let mut new = unsafe { Self::new_inner()? };
        new.generation = self.generation + 1;
        match &self.target {
            Target::None => {}
            Target::Offscreen(o) => {
                let (w, h) = (o.w, o.h);
                unsafe { new.create_offscreen(w, h)? };
            }
            #[cfg(target_os = "android")]
            Target::Swap(s) => unsafe {
                // a window takes one swapchain: the old one goes first; its reference passes to the new one
                let window = s.window;
                ndk_sys::ANativeWindow_acquire(window as *mut _);
                self.destroy_target();
                new.create_swapchain(window)?;
            },
        }
        for (&id, tex) in &self.texs {
            new.next_id = id.0;
            let made = match &tex.source {
                Source::Pixels { opaque, data } => new.create_tex(tex.w, tex.h, *opaque).and_then(|id| if data.is_empty() { Ok(()) } else { new.upload(id, tex.w as usize * 4, data) }),
                Source::Dmabuf { fd, fourcc, offset, stride, modifier } => new.import_dmabuf(fd.as_fd(), tex.w, tex.h, *fourcc, *offset, *stride, *modifier).map(|_| ()),
            };
            if let Err(x) = made {
                log::error!("after the GPU fault a texture of {}x{} could not be restored: {x}", tex.w, tex.h);
            }
        }
        new.next_id = self.next_id;
        // whatever the old device was working on is over
        new.submitted = self.submitted;
        new.completed = self.submitted;
        *self = new;
        Ok(())
    }

    /// The window is going away: drop the swapchain (the compositor keeps all client textures).
    pub fn clear_window(&mut self) {
        unsafe { self.destroy_target() };
    }

    /// An offscreen target of `w` x `h` (host tests: the stand-in for a window coming back).
    pub fn set_offscreen(&mut self, w: u32, h: u32) -> R<()> {
        unsafe {
            self.destroy_target();
            self.create_offscreen(w, h)
        }
    }

    pub fn has_target(&self) -> bool {
        !matches!(self.target, Target::None)
    }

    /// Waits for the GPU, then destroys the render target.
    unsafe fn destroy_target(&mut self) {
        self.acquired = None;
        let _ = self.dev.device_wait_idle();
        if self.in_flight {
            self.reap();
        }
        match std::mem::replace(&mut self.target, Target::None) {
            Target::Offscreen(o) => {
                self.dev.destroy_buffer(o.readback, None);
                self.dev.free_memory(o.rmem, None);
                self.dev.destroy_image_view(o.view, None);
                self.dev.destroy_image(o.image, None);
                self.dev.free_memory(o.mem, None);
            }
            #[cfg(target_os = "android")]
            Target::Swap(s) => {
                for &v in &s.views {
                    self.dev.destroy_image_view(v, None);
                }
                for &d in &s.done {
                    self.dev.destroy_semaphore(d, None);
                }
                self.sc.destroy_swapchain(s.chain, None);
                self.surf_i.destroy_surface(s.surface, None);
                ndk_sys::ANativeWindow_release(s.window as *mut _);
            }
            Target::None => {}
        }
    }

    unsafe fn new_inner() -> R<Self> {
        let entry = Entry::load().map_err(e("load libvulkan"))?;
        let app = vk::ApplicationInfo::default().application_name(c"twl").api_version(vk::API_VERSION_1_1);
        #[allow(unused_mut)]
        let mut iexts: Vec<*const std::ffi::c_char> = vec![];
        #[cfg(target_os = "android")]
        iexts.extend([khr::surface::NAME.as_ptr(), khr::android_surface::NAME.as_ptr()]);
        let instance = entry
            .create_instance(&vk::InstanceCreateInfo::default().application_info(&app).enabled_extension_names(&iexts), None)
            .map_err(e("vkCreateInstance"))?;
        let pd = *instance.enumerate_physical_devices().map_err(e("devices"))?.first().ok_or("no vulkan device")?;
        let qf = instance
            .get_physical_device_queue_family_properties(pd)
            .iter()
            .position(|q| q.queue_flags.contains(vk::QueueFlags::GRAPHICS))
            .ok_or("no graphics queue")? as u32;

        let avail = instance.enumerate_device_extension_properties(pd).map_err(e("device extensions"))?;
        let has = |n: &std::ffi::CStr| avail.iter().any(|x| x.extension_name_as_c_str().map(|c| c == n).unwrap_or(false));
        if !has(khr::dynamic_rendering::NAME) {
            return Err("VK_KHR_dynamic_rendering missing".into());
        }
        let mut dexts: Vec<*const std::ffi::c_char> = vec![khr::dynamic_rendering::NAME.as_ptr()];
        #[cfg(target_os = "android")]
        dexts.push(khr::swapchain::NAME.as_ptr());
        // dependencies of dynamic rendering on a 1.1 device
        for n in [c"VK_KHR_depth_stencil_resolve", c"VK_KHR_create_renderpass2", c"VK_KHR_multiview", c"VK_KHR_maintenance2"] {
            if has(n) {
                dexts.push(n.as_ptr());
            }
        }
        let dmabuf_names = [
            c"VK_KHR_external_memory",
            c"VK_KHR_external_memory_fd",
            c"VK_EXT_external_memory_dma_buf",
            c"VK_EXT_image_drm_format_modifier",
            c"VK_EXT_queue_family_foreign",
        ];
        let dmabuf_ok = dmabuf_names.iter().all(|n| has(n));
        if dmabuf_ok {
            for n in dmabuf_names.iter().chain([c"VK_KHR_image_format_list", c"VK_KHR_bind_memory2", c"VK_KHR_sampler_ycbcr_conversion", c"VK_KHR_get_memory_requirements2", c"VK_KHR_maintenance1"].iter()) {
                if has(n) && !dexts.contains(&n.as_ptr()) {
                    dexts.push(n.as_ptr());
                }
            }
        }
        let mut dr_feat = vk::PhysicalDeviceDynamicRenderingFeaturesKHR::default().dynamic_rendering(true);
        let prio = [1.0f32];
        let qci = [vk::DeviceQueueCreateInfo::default().queue_family_index(qf).queue_priorities(&prio)];
        let dev = instance
            .create_device(pd, &vk::DeviceCreateInfo::default().queue_create_infos(&qci).enabled_extension_names(&dexts).push_next(&mut dr_feat), None)
            .map_err(e("vkCreateDevice"))?;
        let queue = dev.get_device_queue(qf, 0);

        let cmd_pool = dev
            .create_command_pool(&vk::CommandPoolCreateInfo::default().flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER).queue_family_index(qf), None)
            .map_err(e("command pool"))?;
        let cb = dev
            .allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(cmd_pool).level(vk::CommandBufferLevel::PRIMARY).command_buffer_count(1))
            .map_err(e("command buffer"))?[0];
        let fence = dev.create_fence(&vk::FenceCreateInfo::default(), None).map_err(e("fence"))?;
        let acquire = dev.create_semaphore(&vk::SemaphoreCreateInfo::default(), None).map_err(e("semaphore"))?;

        let sampler = dev
            .create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                None,
            )
            .map_err(e("sampler"))?;
        let samplers = [sampler];
        let binding = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)
            .immutable_samplers(&samplers)];
        let dsl = dev.create_descriptor_set_layout(&vk::DescriptorSetLayoutCreateInfo::default().bindings(&binding), None).map_err(e("set layout"))?;
        let sizes = [vk::DescriptorPoolSize::default().ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER).descriptor_count(1024)];
        let dpool = dev
            .create_descriptor_pool(&vk::DescriptorPoolCreateInfo::default().flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET).max_sets(1024).pool_sizes(&sizes), None)
            .map_err(e("descriptor pool"))?;
        let dsls = [dsl];
        let pcr = [vk::PushConstantRange::default().stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT).offset(0).size(48)];
        let layout = dev
            .create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&dsls).push_constant_ranges(&pcr), None)
            .map_err(e("pipeline layout"))?;
        let pipeline = Self::make_pipeline(&dev, layout, FORMAT)?;

        let fd_d = dmabuf_ok.then(|| khr::external_memory_fd::Device::new(&instance, &dev));
        // the 8-bit formats are what every client needs and are taken as given; the rest must be importable
        let dmabuf_formats: Vec<u32> = DMABUF_FORMATS
            .iter()
            .enumerate()
            .filter(|&(i, &(_, vk_format, _, _))| i < 4 || (dmabuf_ok && can_import(&instance, pd, vk_format)))
            .map(|(_, f)| f.0)
            .collect();
        log::info!("dma-buf formats: {}", dmabuf_formats.iter().map(|f| String::from_utf8_lossy(&f.to_le_bytes()).into_owned()).collect::<Vec<_>>().join(" "));
        Ok(Renderer {
            dr: khr::dynamic_rendering::Device::new(&instance, &dev),
            #[cfg(target_os = "android")]
            surf_i: khr::surface::Instance::new(&entry, &instance),
            #[cfg(target_os = "android")]
            android_i: khr::android_surface::Instance::new(&entry, &instance),
            #[cfg(target_os = "android")]
            sc: khr::swapchain::Device::new(&instance, &dev),
            #[cfg(target_os = "android")]
            pd,
            mem_props: instance.get_physical_device_memory_properties(pd),
            device_name: unsafe { std::ffi::CStr::from_ptr(instance.get_physical_device_properties(pd).device_name.as_ptr()) }.to_string_lossy().into_owned(),
            vulkan: { let v = instance.get_physical_device_properties(pd).api_version; format!("{}.{}", vk::api_version_major(v), vk::api_version_minor(v)) },
            _entry: entry,
            instance,
            dev,
            queue,
            qf,
            fd_d,
            dmabuf_formats,
            submitted: 0,
            completed: 0,
            cmd_pool,
            cb,
            fence,
            acquire,
            sampler,
            dsl,
            dpool,
            layout,
            pipeline,
            target_fmt: FORMAT,
            texs: HashMap::new(),
            generation: 0,
            lost: false,
            next_id: 1,
            pending: vec![],
            inflight: vec![],
            zombies: vec![],
            in_flight: false,
            acquired: None,
            target: Target::None,
        })
    }

    unsafe fn make_pipeline(dev: &Device, layout: vk::PipelineLayout, target_fmt: vk::Format) -> R<vk::Pipeline> {
        let (vc, fc) = (spv(VERT), spv(FRAG));
        let vs = dev.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&vc), None).map_err(e("vertex shader"))?;
        let fs = dev.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&fc), None).map_err(e("fragment shader"))?;
        let stages = [
            vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(vs).name(c"main"),
            vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::FRAGMENT).module(fs).name(c"main"),
        ];
        let vi = vk::PipelineVertexInputStateCreateInfo::default();
        let ia = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_STRIP);
        let vp = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
        let rs = vk::PipelineRasterizationStateCreateInfo::default().polygon_mode(vk::PolygonMode::FILL).cull_mode(vk::CullModeFlags::NONE).line_width(1.0);
        let ms = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
        // Wayland ARGB buffers are premultiplied
        let att = [vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(true)
            .src_color_blend_factor(vk::BlendFactor::ONE)
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .alpha_blend_op(vk::BlendOp::ADD)
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let cbs = vk::PipelineColorBlendStateCreateInfo::default().attachments(&att);
        let dyns = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let ds = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyns);
        let fmts = [target_fmt];
        let mut pr = vk::PipelineRenderingCreateInfoKHR::default().color_attachment_formats(&fmts);
        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&vi)
            .input_assembly_state(&ia)
            .viewport_state(&vp)
            .rasterization_state(&rs)
            .multisample_state(&ms)
            .color_blend_state(&cbs)
            .dynamic_state(&ds)
            .layout(layout)
            .push_next(&mut pr);
        let p = dev.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None).map_err(|(_, x)| format!("pipeline: {x:?}"))?;
        dev.destroy_shader_module(vs, None);
        dev.destroy_shader_module(fs, None);
        Ok(p[0])
    }

    fn find_mem(&self, bits: u32, want: vk::MemoryPropertyFlags) -> R<u32> {
        (0..self.mem_props.memory_type_count)
            .find(|&i| bits & (1 << i) != 0 && self.mem_props.memory_types[i as usize].property_flags.contains(want))
            .ok_or_else(|| "no suitable memory type".into())
    }

    unsafe fn buffer(&self, size: u64, usage: vk::BufferUsageFlags) -> R<(vk::Buffer, vk::DeviceMemory)> {
        let buf = self.dev.create_buffer(&vk::BufferCreateInfo::default().size(size).usage(usage), None).map_err(e("buffer"))?;
        let req = self.dev.get_buffer_memory_requirements(buf);
        let ty = self.find_mem(req.memory_type_bits, vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT)?;
        let mem = self.dev.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(ty), None).map_err(e("buffer memory"))?;
        self.dev.bind_buffer_memory(buf, mem, 0).map_err(e("bind buffer"))?;
        Ok((buf, mem))
    }

    unsafe fn image(&self, w: u32, h: u32, usage: vk::ImageUsageFlags) -> R<(vk::Image, vk::DeviceMemory)> {
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(FORMAT)
            .extent(vk::Extent3D { width: w, height: h, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        let image = self.dev.create_image(&info, None).map_err(e("image"))?;
        let req = self.dev.get_image_memory_requirements(image);
        let ty = self.find_mem(req.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
        let mem = self.dev.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(ty), None).map_err(e("image memory"))?;
        self.dev.bind_image_memory(image, mem, 0).map_err(e("bind image"))?;
        Ok((image, mem))
    }

    unsafe fn view(&self, image: vk::Image, fmt: vk::Format, opaque: bool) -> R<vk::ImageView> {
        let mut comp = vk::ComponentMapping::default();
        if opaque {
            comp.a = vk::ComponentSwizzle::ONE;
        }
        self.dev
            .create_image_view(
                &vk::ImageViewCreateInfo::default().image(image).view_type(vk::ImageViewType::TYPE_2D).format(fmt).components(comp).subresource_range(color_range()),
                None,
            )
            .map_err(e("image view"))
    }

    unsafe fn create_offscreen(&mut self, w: u32, h: u32) -> R<()> {
        let (image, mem) = self.image(w, h, vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC)?;
        let view = self.view(image, FORMAT, false)?;
        let (readback, rmem) = self.buffer(w as u64 * h as u64 * 4, vk::BufferUsageFlags::TRANSFER_DST)?;
        self.target = Target::Offscreen(Offscreen { image, view, mem, readback, rmem, w, h });
        Ok(())
    }

    #[cfg(target_os = "android")]
    unsafe fn create_swapchain(&mut self, window: *mut std::ffi::c_void) -> R<()> {
        let surface = self.android_i.create_android_surface(&vk::AndroidSurfaceCreateInfoKHR::default().window(window), None).map_err(e("android surface"))?;
        let caps = self.surf_i.get_physical_device_surface_capabilities(self.pd, surface).map_err(e("surface caps"))?;
        let formats = self.surf_i.get_physical_device_surface_formats(self.pd, surface).map_err(e("surface formats"))?;
        // the window decides the byte order; sampling client textures is independent of it
        // only sRGB-encoded surfaces: a wide-gamut colour space (Display P3 ...) would shift every colour
        let srgb = |f: &&vk::SurfaceFormatKHR| f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR;
        let chosen = [vk::Format::B8G8R8A8_UNORM, vk::Format::R8G8B8A8_UNORM].iter().find_map(|w| formats.iter().filter(srgb).find(|f| f.format == *w));
        let Some(chosen) = chosen else {
            self.surf_i.destroy_surface(surface, None);
            return Err(format!("no sRGB UNORM surface format, the window offers (format, colour space) {:?}", formats.iter().map(|f| (f.format.as_raw(), f.color_space.as_raw())).collect::<Vec<_>>()));
        };
        let (fmt, color_space) = (chosen.format, chosen.color_space);
        log::info!("swapchain format {} colour space {}", fmt.as_raw(), color_space.as_raw());
        if fmt != self.target_fmt {
            self.dev.destroy_pipeline(self.pipeline, None);
            self.pipeline = Self::make_pipeline(&self.dev, self.layout, fmt)?;
            self.target_fmt = fmt;
        }
        let modes = self.surf_i.get_physical_device_surface_present_modes(self.pd, surface).map_err(e("present modes"))?;
        // paced by the display (120 Hz here): the compositor draws once per refresh, not once per client commit, which
        // keeps the GPU and the per-frame dma-buf imports free for the clients. TWL_PRESENT=mailbox overrides it.
        let want_mailbox = std::env::var("TWL_PRESENT").is_ok_and(|v| v == "mailbox");
        let mode = if want_mailbox && modes.contains(&vk::PresentModeKHR::MAILBOX) { vk::PresentModeKHR::MAILBOX } else { vk::PresentModeKHR::FIFO };
        let count = (caps.min_image_count + 1).min(if caps.max_image_count == 0 { u32::MAX } else { caps.max_image_count });
        let chain = self
            .sc
            .create_swapchain(
                &vk::SwapchainCreateInfoKHR::default()
                    .surface(surface)
                    .min_image_count(count)
                    .image_format(fmt)
                    .image_color_space(color_space)
                    .image_extent(caps.current_extent)
                    .image_array_layers(1)
                    .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
                    // Render upright and let the system rotate (the window may be rotated): claiming the current transform
                    // would promise pre-rotated content. The resulting SUBOPTIMAL results are ignored on purpose.
                    .pre_transform(if caps.supported_transforms.contains(vk::SurfaceTransformFlagsKHR::IDENTITY) { vk::SurfaceTransformFlagsKHR::IDENTITY } else { caps.current_transform })
                    .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
                    .present_mode(mode)
                    .clipped(true),
                None,
            )
            .map_err(e("swapchain"))?;
        let images = self.sc.get_swapchain_images(chain).map_err(e("swapchain images"))?;
        let mut views = vec![];
        let mut done = vec![];
        for &i in &images {
            views.push(self.view(i, fmt, false)?);
            done.push(self.dev.create_semaphore(&vk::SemaphoreCreateInfo::default(), None).map_err(e("semaphore"))?);
        }
        self.target = Target::Swap(Swap { surface, chain, views, images, done, extent: caps.current_extent, window });
        Ok(())
    }

    // ---- textures -------------------------------------------------------------------------------

    /// Creates an empty `w` x `h` texture. `opaque` forces alpha to 1 (XRGB buffers).
    pub fn create_tex(&mut self, w: u32, h: u32, opaque: bool) -> R<TexId> {
        unsafe {
            let (image, mem) = self.image(w, h, vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)?;
            let view = self.view(image, FORMAT, opaque)?;
            let layouts = [self.dsl];
            let set = self.dev.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default().descriptor_pool(self.dpool).set_layouts(&layouts)).map_err(e("descriptor set"))?[0];
            let info = [vk::DescriptorImageInfo::default().image_view(view).image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            self.dev.update_descriptor_sets(
                &[vk::WriteDescriptorSet::default().dst_set(set).dst_binding(0).descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER).image_info(&info)],
                &[],
            );
            let id = TexId(self.next_id);
            self.next_id += 1;
            let source = Source::Pixels { opaque, data: Vec::new() };
            self.texs.insert(id, Tex { image, view, mem, set, w, h, has_data: false, external: false, ext_layout: vk::ImageLayout::UNDEFINED, source });
            Ok(id)
        }
    }

    pub fn dmabuf_supported(&self) -> bool {
        self.fd_d.is_some()
    }

    /// Serial of the frame still on the GPU, or 0 when idle: anything used so far is safe once `completed()` reaches it.
    pub fn busy_serial(&self) -> u64 {
        if self.in_flight { self.submitted } else { 0 }
    }

    /// True when a frame can be recorded now: there is a target and the previous frame is done.
    ///
    /// Acquires the swapchain image now (kept for `render`), so the caller only does per-frame work (dma-buf imports)
    /// when a frame will really be drawn.
    pub fn ready(&mut self) -> bool {
        self.poll();
        if !self.has_target() || self.in_flight {
            return false;
        }
        if self.acquired.is_none() {
            self.acquired = match unsafe { self.acquire_dest() } {
                Ok(d) => d,
                Err(e) => {
                    log::error!("acquire: {e}");
                    self.lost |= e.contains("DEVICE_LOST");
                    None
                }
            };
        }
        self.acquired.is_some()
    }

    pub fn completed(&self) -> u64 {
        self.completed
    }

    /// Notices a finished frame without waiting.
    pub fn poll(&mut self) {
        if !self.in_flight {
            return;
        }
        match unsafe { self.dev.get_fence_status(self.fence) } {
            Ok(true) => unsafe { self.reap() },
            Err(vk::Result::ERROR_DEVICE_LOST) => self.lost = true,
            _ => {}
        }
    }

    /// Imports a client dma-buf (single plane, explicit LINEAR layout) as a sampled texture. `fd` is duplicated.
    /// A fresh import per committed buffer is deliberate: the Mali driver keeps stale cache lines for a re-sampled image.
    pub fn import_dmabuf(&mut self, fd: BorrowedFd<'_>, w: u32, h: u32, fourcc: u32, offset: u32, stride: u32, modifier: u64) -> R<TexId> {
        let fd_d = self.fd_d.as_ref().ok_or("dma-buf import not supported by this device")?;
        let Some(&(_, fmt, opaque, _)) = DMABUF_FORMATS.iter().find(|f| f.0 == fourcc) else { return Err(format!("unsupported fourcc {fourcc:#x}")) };
        let modifier = if modifier == DRM_FORMAT_MOD_INVALID { DRM_FORMAT_MOD_LINEAR } else { modifier };
        let own = fd.try_clone_to_owned().map_err(e("keep dmabuf fd"))?;
        unsafe {
            let layouts = [vk::SubresourceLayout { offset: offset as u64, size: 0, row_pitch: stride as u64, array_pitch: 0, depth_pitch: 0 }];
            let mut mi = vk::ImageDrmFormatModifierExplicitCreateInfoEXT::default().drm_format_modifier(modifier).plane_layouts(&layouts);
            let mut ei = vk::ExternalMemoryImageCreateInfo::default().handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
            let image = self
                .dev
                .create_image(
                    &vk::ImageCreateInfo::default()
                        .image_type(vk::ImageType::TYPE_2D)
                        .format(fmt)
                        .extent(vk::Extent3D { width: w, height: h, depth: 1 })
                        .mip_levels(1)
                        .array_layers(1)
                        .samples(vk::SampleCountFlags::TYPE_1)
                        .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
                        .usage(vk::ImageUsageFlags::SAMPLED)
                        .initial_layout(vk::ImageLayout::UNDEFINED)
                        .push_next(&mut ei)
                        .push_next(&mut mi),
                    None,
                )
                .map_err(e("dmabuf image"))?;
            let fail = |s: &Self, err: String| -> String {
                s.dev.destroy_image(image, None);
                err
            };
            let req = self.dev.get_image_memory_requirements(image);
            let mut fp = vk::MemoryFdPropertiesKHR::default();
            if let Err(x) = fd_d.get_memory_fd_properties(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT, fd.as_raw_fd(), &mut fp) {
                return Err(fail(self, format!("memory fd properties: {x:?}")));
            }
            let ty = match self.find_mem(req.memory_type_bits & fp.memory_type_bits, vk::MemoryPropertyFlags::empty()) {
                Ok(t) => t,
                Err(x) => return Err(fail(self, x)),
            };
            let dfd = libc::dup(fd.as_raw_fd());
            if dfd < 0 {
                return Err(fail(self, "dup failed".into()));
            }
            let mut imp = vk::ImportMemoryFdInfoKHR::default().handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT).fd(dfd);
            let mut ded = vk::MemoryDedicatedAllocateInfo::default().image(image);
            let mem = match self.dev.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(ty).push_next(&mut ded).push_next(&mut imp), None) {
                Ok(m) => m,
                Err(x) => {
                    libc::close(dfd); // ownership only moves to Vulkan on success
                    return Err(fail(self, format!("import memory: {x:?}")));
                }
            };
            if let Err(x) = self.dev.bind_image_memory(image, mem, 0) {
                self.dev.free_memory(mem, None);
                return Err(fail(self, format!("bind dmabuf image: {x:?}")));
            }
            let view = match self.view(image, fmt, opaque) {
                Ok(v) => v,
                Err(x) => {
                    self.dev.free_memory(mem, None);
                    return Err(fail(self, x));
                }
            };
            let layouts = [self.dsl];
            let set = self.dev.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default().descriptor_pool(self.dpool).set_layouts(&layouts)).map_err(e("descriptor set"))?[0];
            let info = [vk::DescriptorImageInfo::default().image_view(view).image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            self.dev.update_descriptor_sets(&[vk::WriteDescriptorSet::default().dst_set(set).dst_binding(0).descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER).image_info(&info)], &[]);
            let id = TexId(self.next_id);
            self.next_id += 1;
            let source = Source::Dmabuf { fd: own, fourcc, offset, stride, modifier };
            self.texs.insert(id, Tex { image, view, mem, set, w, h, has_data: true, external: true, ext_layout: vk::ImageLayout::UNDEFINED, source });
            Ok(id)
        }
    }

    pub fn tex_size(&self, id: TexId) -> Option<(u32, u32)> {
        self.texs.get(&id).map(|t| (t.w, t.h))
    }

    /// Queues the whole texture content (`data` has `stride` bytes per row, 4 bytes per pixel). The copy is
    /// recorded in the next frame; the caller may reuse `data` immediately.
    pub fn upload(&mut self, id: TexId, stride: usize, data: &[u8]) -> R<()> {
        let (w, h) = self.tex_size(id).ok_or("unknown texture")?;
        let (w, h) = (w as usize, h as usize);
        if stride < w * 4 || data.len() < stride * (h - 1) + w * 4 {
            return Err("upload: buffer too small".into());
        }
        unsafe {
            if let Some(i) = self.pending.iter().position(|s| s.tex == id) {
                let s = self.pending.remove(i);
                self.free_staging(s); // superseded before it was ever submitted
            }
            let (buf, mem) = self.buffer((w * h * 4) as u64, vk::BufferUsageFlags::TRANSFER_SRC)?;
            let ptr = self.dev.map_memory(mem, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty()).map_err(e("map staging"))? as *mut u8;
            for y in 0..h {
                std::ptr::copy_nonoverlapping(data.as_ptr().add(y * stride), ptr.add(y * w * 4), w * 4);
            }
            self.dev.unmap_memory(mem);
            self.pending.push(Staging { buf, mem, tex: id });
        }
        if let Some(Tex { source: Source::Pixels { data: keep, .. }, .. }) = self.texs.get_mut(&id) {
            keep.clear();
            keep.reserve_exact(w * h * 4);
            for row in data.chunks(stride).take(h) {
                keep.extend_from_slice(&row[..w * 4]);
            }
        }
        Ok(())
    }

    /// Frees the texture once the GPU is done with it.
    pub fn destroy_tex(&mut self, id: TexId) {
        if let Some(i) = self.pending.iter().position(|s| s.tex == id) {
            let s = self.pending.remove(i);
            unsafe { self.free_staging(s) };
        }
        if let Some(t) = self.texs.remove(&id) {
            if self.in_flight {
                self.zombies.push(t);
            } else {
                unsafe { self.free_tex(t) };
            }
        }
    }

    unsafe fn free_tex(&self, t: Tex) {
        let _ = self.dev.free_descriptor_sets(self.dpool, &[t.set]);
        self.dev.destroy_image_view(t.view, None);
        self.dev.destroy_image(t.image, None);
        self.dev.free_memory(t.mem, None);
    }

    unsafe fn free_staging(&self, s: Staging) {
        self.dev.destroy_buffer(s.buf, None);
        self.dev.free_memory(s.mem, None);
    }

    /// The submitted frame finished: release what only it used.
    unsafe fn reap(&mut self) {
        self.in_flight = false;
        self.completed = self.submitted;
        for s in std::mem::take(&mut self.inflight) {
            self.free_staging(s);
        }
        for t in std::mem::take(&mut self.zombies) {
            self.free_tex(t);
        }
    }

    // ---- frames ---------------------------------------------------------------------------------

    /// Records and submits one frame. Returns immediately.
    pub fn render(&mut self, draws: &[Draw]) -> R<Frame> {
        let r = unsafe { self.render_inner(draws) };
        self.lost |= r.as_ref().is_err_and(|e| e.contains("DEVICE_LOST"));
        r
    }

    /// Records the uploads of pending textures, the dma-buf ownership barriers and one render pass of `draws` into `dest`
    /// (cleared to black) into `cb`, which is already recording. The image is left in COLOR_ATTACHMENT_OPTIMAL.
    unsafe fn record_draws(&mut self, cb: vk::CommandBuffer, dest: Dest, draws: &[Draw]) {
        let dev = &self.dev;
        for s in &self.pending {
            let Some(t) = self.texs.get_mut(&s.tex) else { continue };
            let old = if t.has_data { vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL } else { vk::ImageLayout::UNDEFINED };
            barrier(dev, cb, t.image, old, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::PipelineStageFlags::FRAGMENT_SHADER, vk::PipelineStageFlags::TRANSFER, vk::AccessFlags::SHADER_READ, vk::AccessFlags::TRANSFER_WRITE);
            let region = vk::BufferImageCopy::default()
                .image_subresource(vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1))
                .image_extent(vk::Extent3D { width: t.w, height: t.h, depth: 1 });
            dev.cmd_copy_buffer_to_image(cb, s.buf, t.image, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &[region]);
            barrier(dev, cb, t.image, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::PipelineStageFlags::TRANSFER, vk::PipelineStageFlags::FRAGMENT_SHADER, vk::AccessFlags::TRANSFER_WRITE, vk::AccessFlags::SHADER_READ);
            t.has_data = true;
        }

        // dma-bufs come from a foreign owner; declare a write so the driver invalidates its caches before sampling
        for d in draws {
            if let Some(t) = self.texs.get(&d.tex).filter(|t| t.external) {
                qbarrier(dev, cb, t.image, t.ext_layout, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    vk::AccessFlags::MEMORY_WRITE | vk::AccessFlags::SHADER_WRITE | vk::AccessFlags::COLOR_ATTACHMENT_WRITE, vk::AccessFlags::SHADER_READ | vk::AccessFlags::MEMORY_READ,
                    vk::PipelineStageFlags::ALL_COMMANDS, vk::PipelineStageFlags::FRAGMENT_SHADER, vk::QUEUE_FAMILY_FOREIGN_EXT, self.qf);
            }
        }
        barrier(dev, cb, dest.image, vk::ImageLayout::UNDEFINED, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL, vk::PipelineStageFlags::TOP_OF_PIPE, vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT, vk::AccessFlags::empty(), vk::AccessFlags::COLOR_ATTACHMENT_WRITE);
        let ext = vk::Extent2D { width: dest.w, height: dest.h };
        let att = [vk::RenderingAttachmentInfoKHR::default()
            .image_view(dest.view)
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .clear_value(vk::ClearValue { color: vk::ClearColorValue { float32: [0.0, 0.0, 0.0, 1.0] } })];
        self.dr.cmd_begin_rendering(cb, &vk::RenderingInfoKHR::default().render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent: ext }).layer_count(1).color_attachments(&att));
        dev.cmd_bind_pipeline(cb, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
        dev.cmd_set_viewport(cb, 0, &[vk::Viewport { x: 0.0, y: 0.0, width: dest.w as f32, height: dest.h as f32, min_depth: 0.0, max_depth: 1.0 }]);
        dev.cmd_set_scissor(cb, 0, &[vk::Rect2D { offset: vk::Offset2D::default(), extent: ext }]);
        for d in draws {
            let Some(t) = self.texs.get(&d.tex).filter(|t| t.has_data) else { continue };
            let pc: [f32; 12] = [d.rect[0], d.rect[1], d.rect[2], d.rect[3], d.uv[0], d.uv[1], d.uv[2], d.uv[3], dest.w as f32, dest.h as f32, d.alpha, 0.0];
            dev.cmd_bind_descriptor_sets(cb, vk::PipelineBindPoint::GRAPHICS, self.layout, 0, &[t.set], &[]);
            dev.cmd_push_constants(cb, self.layout, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, 0, std::slice::from_raw_parts(pc.as_ptr().cast(), 48));
            dev.cmd_draw(cb, 4, 1, 0, 0);
        }
        self.dr.cmd_end_rendering(cb);
        for d in draws {
            if let Some(t) = self.texs.get_mut(&d.tex).filter(|t| t.external) {
                qbarrier(dev, cb, t.image, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    vk::AccessFlags::SHADER_READ, vk::AccessFlags::empty(), vk::PipelineStageFlags::FRAGMENT_SHADER, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.qf, vk::QUEUE_FAMILY_FOREIGN_EXT);
                t.ext_layout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
            }
        }

    }

    unsafe fn render_inner(&mut self, draws: &[Draw]) -> R<Frame> {
        if self.in_flight {
            if !self.dev.get_fence_status(self.fence).map_err(e("fence status"))? {
                return Ok(Frame::Busy);
            }
            self.reap();
        }
        let dest = match self.acquired.take() {
            Some(d) => d,
            None => match self.acquire_dest()? {
                Some(d) => d,
                None => return Ok(Frame::Skipped),
            },
        };
        let cb = self.cb;
        self.dev.reset_command_buffer(cb, vk::CommandBufferResetFlags::empty()).map_err(e("reset cb"))?;
        self.dev.begin_command_buffer(cb, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT)).map_err(e("begin cb"))?;

        self.record_draws(cb, dest, draws);
        let dev = &self.dev;

        match &self.target {
            Target::Offscreen(o) => {
                barrier(dev, cb, dest.image, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT, vk::PipelineStageFlags::TRANSFER, vk::AccessFlags::COLOR_ATTACHMENT_WRITE, vk::AccessFlags::TRANSFER_READ);
                let region = vk::BufferImageCopy::default()
                    .image_subresource(vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1))
                    .image_extent(vk::Extent3D { width: o.w, height: o.h, depth: 1 });
                dev.cmd_copy_image_to_buffer(cb, dest.image, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, o.readback, &[region]);
            }
            #[cfg(target_os = "android")]
            Target::Swap(_) => barrier(dev, cb, dest.image, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL, vk::ImageLayout::PRESENT_SRC_KHR, vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT, vk::PipelineStageFlags::BOTTOM_OF_PIPE, vk::AccessFlags::COLOR_ATTACHMENT_WRITE, vk::AccessFlags::empty()),
            Target::None => {}
        }
        dev.end_command_buffer(cb).map_err(e("end cb"))?;

        dev.reset_fences(&[self.fence]).map_err(e("reset fence"))?;
        let cbs = [cb];
        #[allow(unused_mut)]
        let mut submit = vk::SubmitInfo::default().command_buffers(&cbs);
        #[cfg(target_os = "android")]
        let (wait, wait_stage, signal);
        #[cfg(target_os = "android")]
        if let Target::Swap(s) = &self.target {
            wait = [self.acquire];
            wait_stage = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
            signal = [s.done[dest.index as usize]];
            submit = submit.wait_semaphores(&wait).wait_dst_stage_mask(&wait_stage).signal_semaphores(&signal);
        }
        dev.queue_submit(self.queue, &[submit], self.fence).map_err(e("queue submit"))?;
        self.in_flight = true;
        self.submitted += 1;
        self.inflight = std::mem::take(&mut self.pending);

        #[cfg(target_os = "android")]
        if let Target::Swap(s) = &self.target {
            let (sems, chains, idx) = ([s.done[dest.index as usize]], [s.chain], [dest.index]);
            match self.sc.queue_present(self.queue, &vk::PresentInfoKHR::default().wait_semaphores(&sems).swapchains(&chains).image_indices(&idx)) {
                Ok(_) | Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {}
                Err(x) => return Err(format!("present: {x:?}")),
            }
        }
        Ok(Frame::Submitted)
    }

    /// Renders `draws` once into a separate `w` x `h` image and returns its pixels as tightly packed BGRA, waiting for the GPU
    /// (a screenshot: rare, so it may stall a frame). The window or offscreen target is not touched.
    pub fn capture(&mut self, draws: &[Draw], w: u32, h: u32) -> R<Vec<u8>> {
        unsafe { self.capture_inner(draws, w, h) }
    }

    unsafe fn capture_inner(&mut self, draws: &[Draw], w: u32, h: u32) -> R<Vec<u8>> {
        if w == 0 || h == 0 {
            return Err("empty capture".into());
        }
        // anything still on the GPU first: the textures and the command buffer are shared
        let _ = self.dev.device_wait_idle();
        if self.in_flight {
            self.reap();
        }
        let fmt = self.target_fmt;
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(fmt)
            .extent(vk::Extent3D { width: w, height: h, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        let image = self.dev.create_image(&info, None).map_err(e("capture image"))?;
        let req = self.dev.get_image_memory_requirements(image);
        let ty = self.find_mem(req.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
        let mem = self.dev.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(ty), None).map_err(e("capture memory"))?;
        self.dev.bind_image_memory(image, mem, 0).map_err(e("bind capture image"))?;
        let view = self.view(image, fmt, false)?;
        let (buf, bmem) = self.buffer(w as u64 * h as u64 * 4, vk::BufferUsageFlags::TRANSFER_DST)?;
        let result = (|| -> R<Vec<u8>> {
            let cb = self.cb;
            self.dev.reset_command_buffer(cb, vk::CommandBufferResetFlags::empty()).map_err(e("reset cb"))?;
            self.dev.begin_command_buffer(cb, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT)).map_err(e("begin cb"))?;
            self.record_draws(cb, Dest { image, view, w, h, index: 0 }, draws);
            let dev = &self.dev;
            barrier(dev, cb, image, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT, vk::PipelineStageFlags::TRANSFER, vk::AccessFlags::COLOR_ATTACHMENT_WRITE, vk::AccessFlags::TRANSFER_READ);
            let region = vk::BufferImageCopy::default()
                .image_subresource(vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1))
                .image_extent(vk::Extent3D { width: w, height: h, depth: 1 });
            dev.cmd_copy_image_to_buffer(cb, image, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, buf, &[region]);
            dev.end_command_buffer(cb).map_err(e("end cb"))?;
            dev.reset_fences(&[self.fence]).map_err(e("reset fence"))?;
            let cbs = [cb];
            dev.queue_submit(self.queue, &[vk::SubmitInfo::default().command_buffers(&cbs)], self.fence).map_err(e("capture submit"))?;
            dev.wait_for_fences(&[self.fence], true, 5_000_000_000).map_err(e("capture wait"))?;
            // the uploads of this pass are done: their staging buffers can go
            for s in std::mem::take(&mut self.pending) {
                self.free_staging(s);
            }
            let n = w as usize * h as usize * 4;
            let p = dev.map_memory(bmem, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty()).map_err(e("map capture"))? as *const u8;
            let mut v = std::slice::from_raw_parts(p, n).to_vec();
            dev.unmap_memory(bmem);
            if fmt == vk::Format::R8G8B8A8_UNORM {
                for px in v.chunks_exact_mut(4) {
                    px.swap(0, 2);
                }
            }
            Ok(v)
        })();
        self.dev.destroy_buffer(buf, None);
        self.dev.free_memory(bmem, None);
        self.dev.destroy_image_view(view, None);
        self.dev.destroy_image(image, None);
        self.dev.free_memory(mem, None);
        result
    }

    unsafe fn acquire_dest(&mut self) -> R<Option<Dest>> {
        match &self.target {
            Target::None => Ok(None),
            Target::Offscreen(o) => Ok(Some(Dest { image: o.image, view: o.view, w: o.w, h: o.h, index: 0 })),
            #[cfg(target_os = "android")]
            Target::Swap(s) => match self.sc.acquire_next_image(s.chain, 0, self.acquire, vk::Fence::null()) {
                Ok((i, _)) => Ok(Some(Dest { image: s.images[i as usize], view: s.views[i as usize], w: s.extent.width, h: s.extent.height, index: i })),
                // not ready yet, or the window changed (swapchain rebuild on resize comes with the app step)
                Err(vk::Result::NOT_READY | vk::Result::TIMEOUT | vk::Result::ERROR_OUT_OF_DATE_KHR) => Ok(None),
                Err(x) => Err(format!("acquire: {x:?}")),
            },
        }
    }

    /// Blocks until the GPU is idle. Tests only.
    pub fn wait_idle(&mut self) {
        unsafe {
            let _ = self.dev.device_wait_idle();
            if self.in_flight {
                self.reap();
            }
        }
    }

    /// Offscreen target: the pixels of the last finished frame, BGRA, tightly packed. Call `wait_idle` first.
    pub fn offscreen_pixels(&self) -> Option<(u32, u32, Vec<u8>)> {
        let Target::Offscreen(o) = &self.target else { return None };
        unsafe {
            let n = o.w as usize * o.h as usize * 4;
            let p = self.dev.map_memory(o.rmem, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty()).ok()? as *const u8;
            let v = std::slice::from_raw_parts(p, n).to_vec();
            self.dev.unmap_memory(o.rmem);
            Some((o.w, o.h, v))
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            let _ = self.dev.device_wait_idle();
            if self.in_flight {
                self.reap();
            }
            for s in std::mem::take(&mut self.pending) {
                self.free_staging(s);
            }
            for (_, t) in std::mem::take(&mut self.texs) {
                self.free_tex(t);
            }
            self.destroy_target();
            self.dev.destroy_pipeline(self.pipeline, None);
            self.dev.destroy_pipeline_layout(self.layout, None);
            self.dev.destroy_descriptor_pool(self.dpool, None);
            self.dev.destroy_descriptor_set_layout(self.dsl, None);
            self.dev.destroy_sampler(self.sampler, None);
            self.dev.destroy_semaphore(self.acquire, None);
            self.dev.destroy_fence(self.fence, None);
            self.dev.destroy_command_pool(self.cmd_pool, None);
            self.dev.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

fn color_range() -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1)
}

#[allow(clippy::too_many_arguments)]
unsafe fn barrier(dev: &Device, cb: vk::CommandBuffer, image: vk::Image, old: vk::ImageLayout, new: vk::ImageLayout, src: vk::PipelineStageFlags, dst: vk::PipelineStageFlags, sa: vk::AccessFlags, da: vk::AccessFlags) {
    let b = vk::ImageMemoryBarrier::default()
        .old_layout(old)
        .new_layout(new)
        .src_access_mask(sa)
        .dst_access_mask(da)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(image)
        .subresource_range(color_range());
    dev.cmd_pipeline_barrier(cb, src, dst, vk::DependencyFlags::empty(), &[], &[], &[b]);
}

#[allow(clippy::too_many_arguments)]
unsafe fn qbarrier(dev: &Device, cb: vk::CommandBuffer, image: vk::Image, old: vk::ImageLayout, new: vk::ImageLayout, sa: vk::AccessFlags, da: vk::AccessFlags, src: vk::PipelineStageFlags, dst: vk::PipelineStageFlags, sq: u32, dq: u32) {
    let b = vk::ImageMemoryBarrier::default()
        .old_layout(old)
        .new_layout(new)
        .src_access_mask(sa)
        .dst_access_mask(da)
        .src_queue_family_index(sq)
        .dst_queue_family_index(dq)
        .image(image)
        .subresource_range(color_range());
    dev.cmd_pipeline_barrier(cb, src, dst, vk::DependencyFlags::empty(), &[], &[], &[b]);
}
