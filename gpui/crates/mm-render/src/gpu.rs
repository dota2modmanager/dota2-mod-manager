//! The Vulkan device, and the memory and one-shot commands everything else asks it for.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

use ash::{khr, vk, Device, Entry, Instance};

use crate::{Error, Result};

pub struct Gpu {
    pub name: String,
    pub(crate) device: Device,
    pub(crate) queue: vk::Queue,
    pub(crate) pool: vk::CommandPool,
    pub(crate) max_anisotropy: f32,
    pub(crate) precise_occlusion: bool,
    pub(crate) limits: vk::PhysicalDeviceLimits,
    memory: vk::PhysicalDeviceMemoryProperties,
    alloc_count: AtomicUsize,
    alloc_bytes: AtomicU64,
}

/// The loader and the instance every device here is made of, kept until the program ends. Vulkan
/// unloads the driver with its last instance, and a thread the driver or an overlay still had running
/// then went on in code that was gone, which closed the app a moment after a 3D view did.
static KEPT: Mutex<Option<(Entry, Instance)>> = Mutex::new(None);

/// Vulkan as the system has it. macOS has none of its own: the app's bundle carries MoltenVK, which
/// answers as a loader does, beside the program (`Contents/Frameworks`).
fn load() -> Result<Entry> {
    #[cfg(target_os = "macos")]
    for beside in ["../Frameworks/libMoltenVK.dylib", "libMoltenVK.dylib"] {
        let path = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join(beside)));
        if let Some(path) = path.filter(|p| p.is_file()) {
            // SAFETY: the library is the one the app was built with.
            return unsafe { Entry::load_from(path) }.map_err(|e| Error::NoVulkan(e.to_string()));
        }
    }
    // SAFETY: the system's Vulkan loader is trusted as any graphics driver is.
    unsafe { Entry::load() }.map_err(|e| Error::NoVulkan(e.to_string()))
}

/// Overlays that put themselves into every Vulkan program, each with the variable its own manifest
/// gives for staying out. Nothing here is shown by Vulkan, so there is no picture to draw over, and
/// they close the app: RivaTuner's (MSI Afterburner) calls into Vulkan from the window's messages and
/// ends at address zero (reports 76F6JM, 7ETNCP, DMPJHU and seven more).
#[cfg(windows)]
const OVERLAYS: [&str; 2] = ["DISABLE_RTSS_LAYER", "DISABLE_VULKAN_OBS_CAPTURE"];

/// Runs `f` with the overlays told to stay out. The loader reads the variables while it makes an
/// instance; after that they go, or Steam and Dota started from the app would have them too.
#[cfg(windows)]
fn without_overlays<T>(f: impl FnOnce() -> T) -> T {
    let ours: Vec<_> = OVERLAYS.into_iter().filter(|name| std::env::var_os(name).is_none()).collect();
    // Windows lets the environment change with other threads running; elsewhere this would not do
    ours.iter().for_each(|name| std::env::set_var(name, "1"));
    let out = f();
    ours.iter().for_each(|name| std::env::remove_var(name));
    out
}

#[cfg(not(windows))]
fn without_overlays<T>(f: impl FnOnce() -> T) -> T {
    f()
}

impl Gpu {
    /// The fastest device that can run the game's shaders.
    pub fn open() -> Result<Gpu> {
        let mut kept = KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, instance)) = &*kept {
            // SAFETY: a kept instance is never destroyed, and neither is its loader.
            if let Ok(gpu) = unsafe { Self::on(instance) } {
                return Ok(gpu);
            }
            // a graphics card or a driver changed since: another instance sees it
        }
        let (entry, instance) = without_overlays(Self::instance)?;
        // SAFETY: the instance is live, and destroyed only when nothing was made of it.
        let gpu = unsafe { Self::on(&instance).inspect_err(|_| instance.destroy_instance(None)) }?;
        if let Some(old) = kept.replace((entry, instance)) {
            std::mem::forget(old);
        }
        Ok(gpu)
    }

    fn instance() -> Result<(Entry, Instance)> {
        let entry = load()?;
        // SAFETY: every pointer below is to a value that lives until the call returns.
        unsafe {
            let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_2);
            // MoltenVK is a portability driver, which the loader hides unless asked
            let known = entry.enumerate_instance_extension_properties(None)?;
            let portable = known.iter().any(|e| e.extension_name_as_c_str() == Ok(khr::portability_enumeration::NAME));
            let mut extensions = Vec::new();
            let mut flags = vk::InstanceCreateFlags::empty();
            if portable {
                extensions.push(khr::portability_enumeration::NAME.as_ptr());
                flags |= vk::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR;
            }
            let instance = entry
                .create_instance(
                    &vk::InstanceCreateInfo::default()
                        .application_info(&app)
                        .enabled_extension_names(&extensions)
                        .flags(flags),
                    None,
                )
                .map_err(|e| Error::NoVulkan(e.to_string()))?;
            Ok((entry, instance))
        }
    }

    /// SAFETY: `instance` is live.
    unsafe fn on(instance: &Instance) -> Result<Gpu> {
        let mut best: Option<(u32, vk::PhysicalDevice, u32, vk::PhysicalDeviceProperties, vk::PhysicalDeviceFeatures)> =
            None;
        for physical in instance.enumerate_physical_devices()? {
            let p = instance.get_physical_device_properties(physical);
            let families = instance.get_physical_device_queue_family_properties(physical);
            let family = families.iter().position(|f| f.queue_flags.contains(vk::QueueFlags::GRAPHICS));
            let mut v12 = vk::PhysicalDeviceVulkan12Features::default();
            let mut f = vk::PhysicalDeviceFeatures2::default().push_next(&mut v12);
            if p.api_version < vk::API_VERSION_1_2 {
                continue;
            }
            instance.get_physical_device_features2(physical, &mut f);
            let f = f.features;
            if f.texture_compression_bc == 0 || v12.scalar_block_layout == 0 {
                continue;
            }
            let rank = match p.device_type {
                vk::PhysicalDeviceType::DISCRETE_GPU => 3,
                vk::PhysicalDeviceType::INTEGRATED_GPU => 2,
                _ => 1,
            };
            if let Some(family) = family {
                if best.as_ref().is_none_or(|b| rank > b.0) {
                    best = Some((rank, physical, family as u32, p, f));
                }
            }
        }
        let (_, physical, family, properties, has) =
            best.ok_or_else(|| Error::NoVulkan("no device with Vulkan 1.2 and BC textures".into()))?;

        let known = instance.enumerate_device_extension_properties(physical)?;
        let subset = known.iter().any(|e| e.extension_name_as_c_str() == Ok(khr::portability_subset::NAME));
        let extensions: Vec<_> = subset.then(|| khr::portability_subset::NAME.as_ptr()).into_iter().collect();
        let precise_occlusion = has.occlusion_query_precise != 0;
        let features = vk::PhysicalDeviceFeatures::default()
            .texture_compression_bc(true)
            .sampler_anisotropy(has.sampler_anisotropy != 0)
            .shader_clip_distance(has.shader_clip_distance != 0)
            .occlusion_query_precise(precise_occlusion);
        let mut v12 = vk::PhysicalDeviceVulkan12Features::default().scalar_block_layout(true);
        let queues = [vk::DeviceQueueCreateInfo::default().queue_family_index(family).queue_priorities(&[1.0])];
        let device = instance.create_device(
            physical,
            &vk::DeviceCreateInfo::default()
                .queue_create_infos(&queues)
                .enabled_extension_names(&extensions)
                .enabled_features(&features)
                .push_next(&mut v12),
            None,
        )?;
        let pool = device
            .create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(family)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )
            .inspect_err(|_| device.destroy_device(None))?;
        Ok(Gpu {
            name: properties.device_name_as_c_str().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
            queue: device.get_device_queue(family, 0),
            pool,
            max_anisotropy: if has.sampler_anisotropy != 0 { properties.limits.max_sampler_anisotropy } else { 0.0 },
            precise_occlusion,
            limits: properties.limits,
            memory: instance.get_physical_device_memory_properties(physical),
            alloc_count: AtomicUsize::new(0),
            alloc_bytes: AtomicU64::new(0),
            device,
        })
    }

    /// Live device memory allocations made through this device: `(count, bytes)`.
    pub fn allocations(&self) -> (usize, u64) {
        (self.alloc_count.load(Ordering::Relaxed), self.alloc_bytes.load(Ordering::Relaxed))
    }

    /// Largest width or height a 2D image on this device may have.
    pub fn max_image_dimension_2d(&self) -> u32 {
        self.limits.max_image_dimension2_d
    }

    /// Memory of the first kind in `wanted` that fits `bits` and has room.
    pub(crate) fn allocate(
        &self,
        size: u64,
        bits: u32,
        wanted: &[vk::MemoryPropertyFlags],
    ) -> Result<vk::DeviceMemory> {
        let types = &self.memory.memory_types[..self.memory.memory_type_count as usize];
        let mut last = vk::Result::ERROR_FEATURE_NOT_PRESENT;
        for want in wanted {
            for (i, t) in types.iter().enumerate() {
                if bits & (1 << i) == 0 || !t.property_flags.contains(*want) {
                    continue;
                }
                let info = vk::MemoryAllocateInfo::default().allocation_size(size).memory_type_index(i as u32);
                // SAFETY: the type index is one the device reported.
                match unsafe { self.device.allocate_memory(&info, None) } {
                    Ok(m) => {
                        self.alloc_count.fetch_add(1, Ordering::Relaxed);
                        self.alloc_bytes.fetch_add(size, Ordering::Relaxed);
                        return Ok(m);
                    }
                    Err(e) => last = e,
                }
            }
        }
        Err(last.into())
    }

    /// SAFETY: the GPU is done with `memory`, which was returned by `allocate` for `size` bytes.
    pub(crate) unsafe fn free(&self, memory: vk::DeviceMemory, size: u64) {
        if memory != vk::DeviceMemory::null() {
            self.device.free_memory(memory, None);
            self.alloc_count.fetch_sub(1, Ordering::Relaxed);
            self.alloc_bytes.fetch_sub(size, Ordering::Relaxed);
        }
    }

    pub(crate) fn command_buffer(&self) -> Result<vk::CommandBuffer> {
        let info = vk::CommandBufferAllocateInfo::default().command_pool(self.pool).command_buffer_count(1);
        // SAFETY: the pool is this device's.
        Ok(unsafe { self.device.allocate_command_buffers(&info) }?[0])
    }

    /// Record commands, run them and wait for the GPU to finish.
    pub(crate) fn run(&self, cmd: vk::CommandBuffer, record: impl FnOnce(&Device)) -> Result<()> {
        // SAFETY: `cmd` is not in flight: every run waits for its own end.
        unsafe {
            let once = vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            self.device.begin_command_buffer(cmd, &once)?;
            record(&self.device);
            self.device.end_command_buffer(cmd)?;
            let cmds = [cmd];
            self.device.queue_submit(
                self.queue,
                &[vk::SubmitInfo::default().command_buffers(&cmds)],
                vk::Fence::null(),
            )?;
            self.device.queue_wait_idle(self.queue)?;
        }
        Ok(())
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // SAFETY: whatever was made on the device holds a borrow or an Arc of it, so it is gone by now.
        unsafe {
            self.device.destroy_command_pool(self.pool, None);
            self.device.destroy_device(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Gpu, KEPT};

    #[test]
    fn the_driver_stays_when_the_last_view_closes() {
        // no Vulkan where the checks run
        let Ok(gpu) = Gpu::open() else { return };
        let name = gpu.name.clone();
        drop(gpu);
        assert!(KEPT.lock().unwrap().is_some());
        assert_eq!(Gpu::open().map(|g| g.name.clone()).ok(), Some(name));
        // on a computer with the overlays installed: neither came in, and nobody started from here
        // is told to do without them
        #[cfg(windows)]
        {
            extern "system" {
                fn GetModuleHandleA(name: *const u8) -> *const std::ffi::c_void;
            }
            for overlay in [b"RTSSVkLayer64.dll\0".as_slice(), b"graphics-hook64.dll\0"] {
                // SAFETY: the name ends in a zero and outlives the call.
                assert!(unsafe { GetModuleHandleA(overlay.as_ptr()) }.is_null(), "{}", String::from_utf8_lossy(overlay));
            }
            assert!(super::OVERLAYS.iter().all(|name| std::env::var_os(name).is_none()));
        }
    }
}
