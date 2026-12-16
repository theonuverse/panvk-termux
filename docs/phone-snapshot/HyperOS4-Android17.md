# Xiaomi 17T Pro: OS4.0 / Android 17 snapshot

Taken 2026-12-16T14:38:11+01:00 with `docs/phone-snapshot/collect.sh` (adb, no root); raw files in `raw/hyperos4-android17`. Phone uptime at the time: 0.3 h.

## Build

| | |
|---|---|
| Device | Xiaomi 17T Pro, model `2602EPTC0G`, `warhol_eea_global` |
| SoC | Mediatek MT6993 (`mt6993`) |
| HyperOS | OS4.0 `OS4.0.1.0.XPSEUXM` (beta: false) |
| Android | 17 (SDK 37.0), build `CP2A.260605.016` |
| Fingerprint | `Xiaomi/warhol_eea/warhol:17/CP2A.260605.016/OS4.0.1.0.XPSEUXM:user/release-keys` |
| Build date (system / vendor) | Mon Nov 16 20:42:43 CST 2026 / Mon Nov 16 20:50:55 CST 2026 |
| Security patch (system / vendor) | 2026-11-01 / 2026-11-01 |
| First API level / vendor API | 36 / 202504 |
| Baseband | `MOLY.NR17.R2.MP2.TC8.PR2.SP.V2.P20,MOLY.NR17.R2.MP2.TC8.PR2.SP.V2.P20` |

## Kernel

| | |
|---|---|
| Release | `6.12.69-android16-6-g0a1dc0413ec7-ab16271006-4k` |
| Built | Sat Sep  5 12:19:39 UTC 2026 |
| Compiler | `Android (14043575, +pgo, +bolt, +lto, +mlgo, based on r536225) clang version 19.0.1 (https://android.googlesource.com/toolchain/llvm-project b3a530ec6537146650e42be89f1089e9a3588460)` |
| Page size | 4096 |
| SELinux | Enforcing |

## CPU

| Cluster | CPUs | Min MHz | Max MHz |
|---|---|---|---|
| policy0 | 0 1 2 3 | 300 | 2700 |
| policy4 | 4 5 6 | 300 | 3500 |
| policy7 | 7 | 300 | 4210 |

CPU part ids: 0xd8b, 0xd8c, 0xd90. 
<details><summary>CPU feature flags (61)</summary>

```
fp asimd evtstrm aes pmull sha1 sha2 crc32 atomics fphp asimdhp cpuid asimdrdm jscvt fcma lrcpc dcpop sha3 sm3 sm4 asimddp sha512 sve asimdfhm dit uscat ilrcpc flagm ssbs sb paca pacg dcpodp sve2 sveaes svepmull svebitperm svesha3 svesm4 flagm2 frint svei8mm svebf16 i8mm bf16 dgh bti ecv afp sme smei8i32 smef16f32 smeb16f32 smef32f32 wfxt rprfm sme2 smei16i32 smebi32i32 hbc lrcpc3
```

</details>

## Memory

12 samples of `/proc/meminfo`, phone not in active use, adb attached.

| | |
|---|---|
| MemTotal | 10.97 GiB |
| Used (MemTotal − MemAvailable), average | **5.65 GiB** (52 %), min 5.62 GiB, max 5.69 GiB |
| MemAvailable, average | 5.32 GiB |
| MemFree, average | 0.25 GiB |
| Cached, average | 3.98 GiB |
| Swap (zram) total / used, average | 12.00 GiB / 1.42 GiB |

`dumpsys meminfo` summary:

```
Total RAM: 11,504,560K (status normal)
Free RAM: 7,708,665K (1,723,749K cached pss + 5,682,632K cached kernel +   302,284K free)
Used RAM: 6,534,668K (4,253,708K used pss + 2,280,960K kernel)
Lost RAM:   328,394K
ZRAM:   429,152K physical used for 1,486,804K in swap (12,582,908K total swap)
Tuning: 256 (large 512), oom   322,560K, restore limit   107,520K (high-end-gfx)
```

## Vulkan

| | |
|---|---|
| Device | Mali-G1-Ultra MC12 (vendor 0x13b5, device 0xe8800010) |
| Device apiVersion | **1.3.305** |
| Loader / instance apiVersion | 1.4.0 |
| driverVersion | 226496512 → r54p1 |
| driverName / driverInfo | Mali-G1-Ultra MC12 / `v1.r54p1-11eac0.c07b561f063c5d85b808fcebbb0333c7` |
| Conformance version | 1.4.1.0 |
| `android.hardware.vulkan.version` | 1.3.0 |
| `android.hardware.vulkan.level` | 1 |
| `android.software.vulkan.deqp.level` | 2026-03-01 |
| Device extensions / instance extensions / layers | 177 / 15 / 0 |
| Profiles (`cmd gpu vkprofiles`) | VP_ANDROID_baseline_2021: SUPPORTED, VP_ANDROID_baseline_2021_cpu_only: SUPPORTED, VP_ANDROID_baseline_2022: SUPPORTED, VP_ANDROID_15_minimums: SUPPORTED, VP_ANDROID_16_minimums: SUPPORTED, VP_ANDROID_17_requirements: There was a failure from vpGetPhysicalDeviceProfileSupport, check `vkprofiles` in logcat. No VkPhysicalDevice supports the profile, VP_ANDROID_vulkan_profile_2025: SUPPORTED |

Selected limits: `maxImageDimension2D` 16384, `maxComputeSharedMemorySize` 32768, `maxBoundDescriptorSets` 7, `maxPerStageDescriptorSamplers` 8388608, `maxPushConstantsSize` 256, `maxMemoryAllocationCount` 16384

Memory: 2 heap(s) (10.92 GiB flags 1, 0.10 GiB flags 1), 4 memory types (propertyFlags 7, 11, 17, 33).

<details><summary>Device extensions (177)</summary>

- `VK_ANDROID_external_format_resolve v1`
- `VK_ANDROID_external_memory_android_hardware_buffer v5`
- `VK_ARM_pipeline_opacity_micromap v1`
- `VK_ARM_rasterization_order_attachment_access v1`
- `VK_ARM_render_pass_striped v1`
- `VK_ARM_scheduling_controls v1`
- `VK_ARM_shader_core_builtins v2`
- `VK_ARM_shader_core_properties v1`
- `VK_EXT_4444_formats v1`
- `VK_EXT_astc_decode_mode v1`
- `VK_EXT_border_color_swizzle v1`
- `VK_EXT_calibrated_timestamps v2`
- `VK_EXT_conditional_rendering v2`
- `VK_EXT_conservative_rasterization v1`
- `VK_EXT_custom_border_color v12`
- `VK_EXT_debug_marker v4`
- `VK_EXT_depth_clamp_zero_one v1`
- `VK_EXT_depth_clip_enable v1`
- `VK_EXT_descriptor_buffer v1`
- `VK_EXT_descriptor_indexing v2`
- `VK_EXT_device_address_binding_report v1`
- `VK_EXT_device_fault v2`
- `VK_EXT_device_memory_report v2`
- `VK_EXT_dynamic_rendering_unused_attachments v1`
- `VK_EXT_extended_dynamic_state v1`
- `VK_EXT_extended_dynamic_state2 v1`
- `VK_EXT_extended_dynamic_state3 v2`
- `VK_EXT_external_memory_acquire_unmodified v1`
- `VK_EXT_external_memory_dma_buf v1`
- `VK_EXT_external_memory_host v1`
- `VK_EXT_fragment_density_map v2`
- `VK_EXT_fragment_density_map2 v1`
- `VK_EXT_frame_boundary v1`
- `VK_EXT_global_priority v2`
- `VK_EXT_global_priority_query v1`
- `VK_EXT_graphics_pipeline_library v1`
- `VK_EXT_hdr_metadata v3`
- `VK_EXT_host_image_copy v1`
- `VK_EXT_host_query_reset v1`
- `VK_EXT_image_2d_view_of_3d v1`
- `VK_EXT_image_compression_control v1`
- `VK_EXT_image_compression_control_swapchain v1`
- `VK_EXT_image_drm_format_modifier v2`
- `VK_EXT_image_robustness v1`
- `VK_EXT_image_sliced_view_of_3d v1`
- `VK_EXT_image_view_min_lod v1`
- `VK_EXT_index_type_uint8 v1`
- `VK_EXT_inline_uniform_block v1`
- `VK_EXT_legacy_dithering v2`
- `VK_EXT_line_rasterization v1`
- `VK_EXT_load_store_op_none v1`
- `VK_EXT_multisampled_render_to_single_sampled v1`
- `VK_EXT_mutable_descriptor_type v1`
- `VK_EXT_non_seamless_cube_map v1`
- `VK_EXT_opacity_micromap v2`
- `VK_EXT_pipeline_creation_cache_control v3`
- `VK_EXT_pipeline_creation_feedback v1`
- `VK_EXT_pipeline_protected_access v1`
- `VK_EXT_pipeline_robustness v1`
- `VK_EXT_present_mode_fifo_latest_ready v1`
- `VK_EXT_present_timing v3`
- `VK_EXT_primitive_topology_list_restart v1`
- `VK_EXT_primitives_generated_query v1`
- `VK_EXT_private_data v1`
- `VK_EXT_provoking_vertex v1`
- `VK_EXT_queue_family_foreign v1`
- `VK_EXT_rasterization_order_attachment_access v1`
- `VK_EXT_rgba10x6_formats v1`
- `VK_EXT_robustness2 v1`
- `VK_EXT_sampler_filter_minmax v2`
- `VK_EXT_scalar_block_layout v1`
- `VK_EXT_separate_stencil_usage v1`
- `VK_EXT_shader_demote_to_helper_invocation v1`
- `VK_EXT_shader_image_atomic_int64 v1`
- `VK_EXT_shader_replicated_composites v1`
- `VK_EXT_shader_subgroup_ballot v1`
- `VK_EXT_shader_subgroup_vote v1`
- `VK_EXT_shader_tile_image v1`
- `VK_EXT_shader_viewport_index_layer v1`
- `VK_EXT_subgroup_size_control v2`
- `VK_EXT_subpass_merge_feedback v2`
- `VK_EXT_swapchain_maintenance1 v1`
- `VK_EXT_texel_buffer_alignment v1`
- `VK_EXT_texture_compression_astc_hdr v1`
- `VK_EXT_tooling_info v1`
- `VK_EXT_transform_feedback v1`
- `VK_EXT_vertex_input_dynamic_state v2`
- `VK_GOOGLE_decorate_string v1`
- `VK_GOOGLE_display_timing v1`
- `VK_GOOGLE_user_type v1`
- `VK_KHR_16bit_storage v1`
- `VK_KHR_8bit_storage v1`
- `VK_KHR_acceleration_structure v13`
- `VK_KHR_bind_memory2 v1`
- `VK_KHR_buffer_device_address v1`
- `VK_KHR_calibrated_timestamps v1`
- `VK_KHR_compute_shader_derivatives v1`
- `VK_KHR_cooperative_matrix v2`
- `VK_KHR_copy_commands2 v1`
- `VK_KHR_create_renderpass2 v1`
- `VK_KHR_dedicated_allocation v3`
- `VK_KHR_deferred_host_operations v4`
- `VK_KHR_depth_stencil_resolve v1`
- `VK_KHR_descriptor_update_template v1`
- `VK_KHR_device_group v4`
- `VK_KHR_draw_indirect_count v1`
- `VK_KHR_driver_properties v1`
- `VK_KHR_dynamic_rendering v1`
- `VK_KHR_dynamic_rendering_local_read v1`
- `VK_KHR_external_fence v1`
- `VK_KHR_external_fence_fd v1`
- `VK_KHR_external_memory v1`
- `VK_KHR_external_memory_fd v1`
- `VK_KHR_external_semaphore v1`
- `VK_KHR_external_semaphore_fd v1`
- `VK_KHR_format_feature_flags2 v2`
- `VK_KHR_fragment_shader_barycentric v1`
- `VK_KHR_fragment_shading_rate v2`
- `VK_KHR_get_memory_requirements2 v1`
- `VK_KHR_global_priority v1`
- `VK_KHR_image_format_list v1`
- `VK_KHR_imageless_framebuffer v1`
- `VK_KHR_incremental_present v2`
- `VK_KHR_index_type_uint8 v1`
- `VK_KHR_line_rasterization v1`
- `VK_KHR_load_store_op_none v1`
- `VK_KHR_maintenance1 v2`
- `VK_KHR_maintenance2 v1`
- `VK_KHR_maintenance3 v1`
- `VK_KHR_maintenance4 v2`
- `VK_KHR_maintenance5 v1`
- `VK_KHR_maintenance6 v1`
- `VK_KHR_maintenance7 v1`
- `VK_KHR_map_memory2 v1`
- `VK_KHR_multiview v1`
- `VK_KHR_pipeline_binary v1`
- `VK_KHR_pipeline_executable_properties v1`
- `VK_KHR_pipeline_library v1`
- `VK_KHR_present_id v1`
- `VK_KHR_present_id2 v1`
- `VK_KHR_present_wait2 v1`
- `VK_KHR_push_descriptor v2`
- `VK_KHR_ray_query v1`
- `VK_KHR_ray_tracing_maintenance1 v1`
- `VK_KHR_ray_tracing_position_fetch v1`
- `VK_KHR_relaxed_block_layout v1`
- `VK_KHR_sampler_mirror_clamp_to_edge v3`
- `VK_KHR_sampler_ycbcr_conversion v14`
- `VK_KHR_separate_depth_stencil_layouts v1`
- `VK_KHR_shader_atomic_int64 v1`
- `VK_KHR_shader_draw_parameters v1`
- `VK_KHR_shader_expect_assume v1`
- `VK_KHR_shader_float16_int8 v1`
- `VK_KHR_shader_float_controls v4`
- `VK_KHR_shader_float_controls2 v1`
- `VK_KHR_shader_integer_dot_product v1`
- `VK_KHR_shader_maximal_reconvergence v1`
- `VK_KHR_shader_non_semantic_info v1`
- `VK_KHR_shader_quad_control v1`
- `VK_KHR_shader_subgroup_extended_types v1`
- `VK_KHR_shader_subgroup_rotate v2`
- `VK_KHR_shader_subgroup_uniform_control_flow v1`
- `VK_KHR_shader_terminate_invocation v1`
- `VK_KHR_shared_presentable_image v1`
- `VK_KHR_spirv_1_4 v1`
- `VK_KHR_storage_buffer_storage_class v1`
- `VK_KHR_swapchain v70`
- `VK_KHR_swapchain_maintenance1 v1`
- `VK_KHR_swapchain_mutable_format v1`
- `VK_KHR_synchronization2 v1`
- `VK_KHR_timeline_semaphore v2`
- `VK_KHR_uniform_buffer_standard_layout v1`
- `VK_KHR_variable_pointers v1`
- `VK_KHR_vertex_attribute_divisor v1`
- `VK_KHR_vulkan_memory_model v3`
- `VK_KHR_zero_initialize_workgroup_memory v1`
- `VK_MTK_dynamic_cache_memory v1`

</details>

<details><summary>Instance extensions (15)</summary>

- `VK_EXT_debug_report v10`
- `VK_EXT_debug_utils v2`
- `VK_EXT_surface_maintenance1 v1`
- `VK_EXT_swapchain_colorspace v5`
- `VK_GOOGLE_surfaceless_query v2`
- `VK_KHR_android_surface v6`
- `VK_KHR_device_group_creation v1`
- `VK_KHR_external_fence_capabilities v1`
- `VK_KHR_external_memory_capabilities v1`
- `VK_KHR_external_semaphore_capabilities v1`
- `VK_KHR_get_physical_device_properties2 v2`
- `VK_KHR_get_surface_capabilities2 v1`
- `VK_KHR_surface v25`
- `VK_KHR_surface_maintenance1 v1`
- `VK_KHR_surface_protected_capabilities v1`

</details>

<details><summary>Core features reported false (23)</summary>

- `alphaToOne`
- `depthBounds`
- `fillModeNonSolid`
- `pipelineStatisticsQuery`
- `shaderClipDistance`
- `shaderCullDistance`
- `shaderFloat64`
- `shaderResourceMinLod`
- `shaderResourceResidency`
- `shaderStorageImageMultisample`
- `shaderTessellationAndGeometryPointSize`
- `sparseBinding`
- `sparseResidency16Samples`
- `sparseResidency2Samples`
- `sparseResidency4Samples`
- `sparseResidency8Samples`
- `sparseResidencyAliased`
- `sparseResidencyBuffer`
- `sparseResidencyImage2D`
- `sparseResidencyImage3D`
- `textureCompressionBC`
- `variableMultisampleRate`
- `vertexPipelineStoresAndAtomics`

</details>

## OpenGL ES / EGL

| | |
|---|---|
| GLES (SurfaceFlinger's context) | `ARM, Mali-G1-Ultra MC12, OpenGL ES 3.2 v1.r54p1-11eac0.c07b561f063c5d85b808fcebbb0333c7.74f7ddc367f19d3b3a734885bb3b196728151ba6` |
| `ro.opengles.version` | 3.2 |
| `android.software.opengles.deqp.level` | 2026-03-01 |
| AEP | yes |
| EGL | `1.5 Android META-EGL` |
| `ro.hardware.egl` / `ro.hardware.vulkan` | mali / mali |
| GLES extensions / EGL extensions | 117 / 41 |
| ANGLE package | 100 (versionCode 100, updated 2026-05-11 15:15:31) |

<details><summary>GLES extensions (117)</summary>

- `GL_ANDROID_extension_pack_es31a`
- `GL_ARM_debug_assert`
- `GL_ARM_mali_program_binary`
- `GL_ARM_mali_shader_binary`
- `GL_ARM_rgba8`
- `GL_ARM_shader_core_properties`
- `GL_ARM_shader_framebuffer_fetch`
- `GL_ARM_shader_framebuffer_fetch_depth_stencil`
- `GL_ARM_texture_unnormalized_coordinates`
- `GL_EXT_EGL_image_array`
- `GL_EXT_EGL_image_external_wrap_modes`
- `GL_EXT_EGL_image_storage`
- `GL_EXT_EGL_image_storage_compression`
- `GL_EXT_YUV_target`
- `GL_EXT_blend_minmax`
- `GL_EXT_buffer_storage`
- `GL_EXT_clear_texture`
- `GL_EXT_clip_control`
- `GL_EXT_color_buffer_float`
- `GL_EXT_color_buffer_half_float`
- `GL_EXT_copy_image`
- `GL_EXT_debug_marker`
- `GL_EXT_discard_framebuffer`
- `GL_EXT_disjoint_timer_query`
- `GL_EXT_draw_buffers_indexed`
- `GL_EXT_draw_elements_base_vertex`
- `GL_EXT_external_buffer`
- `GL_EXT_float_blend`
- `GL_EXT_fragment_shading_rate`
- `GL_EXT_fragment_shading_rate_attachment`
- `GL_EXT_fragment_shading_rate_primitive`
- `GL_EXT_geometry_shader`
- `GL_EXT_gpu_shader5`
- `GL_EXT_multisampled_render_to_texture`
- `GL_EXT_multisampled_render_to_texture2`
- `GL_EXT_occlusion_query_boolean`
- `GL_EXT_polygon_offset_clamp`
- `GL_EXT_primitive_bounding_box`
- `GL_EXT_protected_textures`
- `GL_EXT_read_format_bgra`
- `GL_EXT_robustness`
- `GL_EXT_sRGB`
- `GL_EXT_sRGB_write_control`
- `GL_EXT_shader_framebuffer_fetch`
- `GL_EXT_shader_io_blocks`
- `GL_EXT_shader_non_constant_global_initializers`
- `GL_EXT_shader_pixel_local_storage`
- `GL_EXT_shadow_samplers`
- `GL_EXT_tessellation_shader`
- `GL_EXT_texture_border_clamp`
- `GL_EXT_texture_buffer`
- `GL_EXT_texture_compression_astc_decode_mode`
- `GL_EXT_texture_compression_astc_decode_mode_rgb9e5`
- `GL_EXT_texture_cube_map_array`
- `GL_EXT_texture_filter_anisotropic`
- `GL_EXT_texture_format_BGRA8888`
- `GL_EXT_texture_norm16`
- `GL_EXT_texture_rg`
- `GL_EXT_texture_sRGB_R8`
- `GL_EXT_texture_sRGB_RG8`
- `GL_EXT_texture_sRGB_decode`
- `GL_EXT_texture_storage`
- `GL_EXT_texture_storage_compression`
- `GL_EXT_texture_type_2_10_10_10_REV`
- `GL_EXT_unpack_subimage`
- `GL_KHR_blend_equation_advanced`
- `GL_KHR_blend_equation_advanced_coherent`
- `GL_KHR_debug`
- `GL_KHR_robust_buffer_access_behavior`
- `GL_KHR_robustness`
- `GL_KHR_texture_compression_astc_hdr`
- `GL_KHR_texture_compression_astc_ldr`
- `GL_KHR_texture_compression_astc_sliced_3d`
- `GL_OES_EGL_image`
- `GL_OES_EGL_image_external`
- `GL_OES_EGL_image_external_essl3`
- `GL_OES_EGL_sync`
- `GL_OES_compressed_ETC1_RGB8_texture`
- `GL_OES_compressed_paletted_texture`
- `GL_OES_copy_image`
- `GL_OES_depth24`
- `GL_OES_depth_texture`
- `GL_OES_depth_texture_cube_map`
- `GL_OES_draw_buffers_indexed`
- `GL_OES_draw_elements_base_vertex`
- `GL_OES_element_index_uint`
- `GL_OES_fbo_render_mipmap`
- `GL_OES_geometry_shader`
- `GL_OES_get_program_binary`
- `GL_OES_gpu_shader5`
- `GL_OES_mapbuffer`
- `GL_OES_packed_depth_stencil`
- `GL_OES_primitive_bounding_box`
- `GL_OES_required_internalformat`
- `GL_OES_rgb8_rgba8`
- `GL_OES_sample_shading`
- `GL_OES_sample_variables`
- `GL_OES_shader_image_atomic`
- `GL_OES_shader_io_blocks`
- `GL_OES_shader_multisample_interpolation`
- `GL_OES_standard_derivatives`
- `GL_OES_surfaceless_context`
- `GL_OES_tessellation_shader`
- `GL_OES_texture_3D`
- `GL_OES_texture_border_clamp`
- `GL_OES_texture_buffer`
- `GL_OES_texture_compression_astc`
- `GL_OES_texture_cube_map_array`
- `GL_OES_texture_float_linear`
- `GL_OES_texture_npot`
- `GL_OES_texture_stencil8`
- `GL_OES_texture_storage_multisample_2d_array`
- `GL_OES_vertex_array_object`
- `GL_OES_vertex_half_float`
- `GL_OVR_multiview`
- `GL_OVR_multiview2`
- `GL_OVR_multiview_multisampled_render_to_texture`

</details>

<details><summary>EGL extensions (41)</summary>

- `EGL_ANDROID_front_buffer_auto_refresh`
- `EGL_ANDROID_get_frame_timestamps`
- `EGL_ANDROID_get_native_client_buffer`
- `EGL_ANDROID_image_native_buffer`
- `EGL_ANDROID_native_fence_sync`
- `EGL_ANDROID_presentation_time`
- `EGL_ANDROID_recordable`
- `EGL_EXT_create_context_robustness`
- `EGL_EXT_gl_colorspace_bt2020_hlg`
- `EGL_EXT_gl_colorspace_bt2020_linear`
- `EGL_EXT_gl_colorspace_bt2020_pq`
- `EGL_EXT_gl_colorspace_display_p3`
- `EGL_EXT_gl_colorspace_display_p3_linear`
- `EGL_EXT_gl_colorspace_display_p3_passthrough`
- `EGL_EXT_gl_colorspace_scrgb`
- `EGL_EXT_gl_colorspace_scrgb_linear`
- `EGL_EXT_image_gl_colorspace`
- `EGL_EXT_pixel_format_float`
- `EGL_EXT_protected_content`
- `EGL_EXT_surface_CTA861_3_metadata`
- `EGL_EXT_surface_SMPTE2086_metadata`
- `EGL_EXT_yuv_surface`
- `EGL_IMG_context_priority`
- `EGL_KHR_config_attribs`
- `EGL_KHR_create_context`
- `EGL_KHR_fence_sync`
- `EGL_KHR_get_all_proc_addresses`
- `EGL_KHR_gl_colorspace`
- `EGL_KHR_gl_renderbuffer_image`
- `EGL_KHR_gl_texture_2D_image`
- `EGL_KHR_gl_texture_3D_image`
- `EGL_KHR_gl_texture_cubemap_image`
- `EGL_KHR_image`
- `EGL_KHR_image_base`
- `EGL_KHR_mutable_render_buffer`
- `EGL_KHR_no_config_context`
- `EGL_KHR_partial_update`
- `EGL_KHR_surfaceless_context`
- `EGL_KHR_swap_buffers_with_damage`
- `EGL_KHR_wait_sync`
- `EGL_NV_context_priority_realtime`

</details>

<details><summary>Vendor GPU libraries</summary>

```
/vendor/lib64/egl:
lrwxr-xr-x 1 root shell      22 2009-01-01 01:00 libGLES_mali.so -> mt6993/libGLES_mali.so
-rw-r--r-- 1 root root  52432 2009-01-01 01:00 gralloc.default.so
lrwxr-xr-x 1 root shell    21 2009-01-01 01:00 vulkan.mali.so -> mt6993/vulkan.mali.so
-rw-r--r-- 1 root root   762856 2009-01-01 01:00 libEGL_angle.so
-rw-r--r-- 1 root root    53056 2009-01-01 01:00 libGLESv1_CM_angle.so
-rw-r--r-- 1 root root  6567968 2009-01-01 01:00 libGLESv2_angle.so
-rw-r--r-- 1 root root   308040 2009-01-01 01:00 libvulkan.so
```

</details>

## Verified boot / security

| | |
|---|---|
| `ro.board.api_level` | 202504 |
| `ro.board.first_api_level` | 202504 |
| `ro.boot.avb_version` | 1.4 |
| `ro.boot.flash.locked` | 1 |
| `ro.boot.secureboot` | 1 |
| `ro.boot.vbmeta.avb_version` | 1.2 |
| `ro.boot.vbmeta.device_state` | locked |
| `ro.boot.vbmeta.digest` | f88067d86d46a79df6c186aa1da4c82c6dbf6362d7f4b0ffb9761bfbc8723a0d |
| `ro.boot.vbmeta.hash_alg` | sha256 |
| `ro.boot.vbmeta.public_key_digest` | 5b5e0e3bba46d1d59ef998b13e95740c540112eaf62fba0310d333a596b6f97f |
| `ro.boot.vbmeta.size` | 18880 |
| `ro.boot.verifiedbootstate` | green |
| `ro.boot.veritymode` | enforcing |
| `ro.boot.veritymode.managed` | yes |
| `ro.build.version.security_patch` | 2026-11-01 |
| `ro.opcust.avb.enforce` | 0 |
| `ro.product.first_api_level` | 36 |
| `ro.secureboot.devicelock` | 1 |
| `ro.secureboot.lockstate` | locked |
| `ro.vendor.api_level` | 202504 |
| `ro.vendor.build.security_patch` | 2026-11-01 |

## Google Play and Mainline

| | |
|---|---|
| Play services (`com.google.android.gms`) | 26.48.32 (260400-1038320082) (versionCode 264832035, updated 2026-12-09 01:43:45; factory versionCode 263032035) |
| Play Store (`com.android.vending`) | 55.0.19-34 [0] [PR] 1042324153 (versionCode 85501940, updated 2026-12-15 02:00:29; factory versionCode 85262640) |
| Play system update (`modulemetadata`) | 2026-11-01S+ (versionCode 373588000, updated 2026-12-12 02:29:44; factory versionCode 371088000) |
| WebView | 159.0.8154.58 (versionCode 815405803, updated 2026-12-15 02:22:30; factory versionCode 787118103) |

<details><summary>Active APEX modules (44)</summary>

- `com.google.android.gmssystem 2632320`
- `com.android.wifi 373042040 (updated)`
- `com.android.tethering 373511120 (updated)`
- `com.android.sdkext 373040040 (updated)`
- `com.android.scheduling 373040040 (updated)`
- `com.android.resolv 373511100 (updated)`
- `com.android.compos 370399999`
- `com.android.permission 373510400 (updated)`
- `com.android.ondevicepersonalization 373040040 (updated)`
- `com.android.mediaprovider 373512220 (updated)`
- `com.google.android.widevine 190251019`
- `com.android.vndk.v33 1`
- `com.android.rkpd 373040040 (updated)`
- `com.android.os.statsd 373508040 (updated)`
- `com.android.media 373513040 (updated)`
- `com.android.uprobestats 370549240`
- `com.android.adbd 373041560 (updated)`
- `com.android.media.swcodec 373513000 (updated)`
- `com.android.ipsec 373040040 (updated)`
- `com.android.vndk.v31 1`
- `com.android.adservices 373040040 (updated)`
- `com.android.devicelock 344503000`
- `com.android.hardware.cas 1`
- `com.android.configinfrastructure 373041040 (updated)`
- `com.android.uwb 373041200 (updated)`
- `com.android.telephonycore 370399999`
- `com.android.extservices 373040043 (updated)`
- `com.android.art 373041800 (updated)`
- `com.android.neuralnetworks 373040040 (updated)`
- `com.android.cellbroadcast 373510180 (updated)`
- `com.android.bt 370399999`
- `com.android.webapp 370399999`
- `com.android.tzdata 373041780 (updated)`
- `com.android.conscrypt 373041480 (updated)`
- `com.android.virt 370399999`
- `com.android.runtime 1`
- `com.android.i18n 1`
- `com.android.healthfitness 373041460 (updated)`
- `com.android.crashrecovery 370547060`
- `com.android.npumanager 370399999`
- `com.android.vndk.v34 1`
- `com.android.appsearch 373510340 (updated)`
- `com.android.profiling 371020260`
- `com.android.apex.cts.shim 1`

</details>

## Userland: toybox, shell, Java VM, SSL

| | |
|---|---|
| toybox | 0.8.13-android (210 applets) |
| Shell | @(#)MIRBSD KSH R59 2020/10/31 Android |
| Java VM | ART version 2.1.0 arm64, ART module 373041800 |
| dalvik heap (start / growth limit / size) | 8m / 256m / 512m |
| dex2oat ISA variant | cortex-a55 (features default) |
| SSL | BoringSSL (no version string; Android builds it from AOSP `external/boringssl`). Conscrypt module 373041480 |
| `/system/lib64/libssl.so` sha256 | `e2e8353410399656…` |
| `/system/lib64/libcrypto.so` sha256 | `f582e76928e74923…` |

<details><summary>toybox applets</summary>

```
[ acpi base64 basename blkdiscard blkid blockdev brctl cal cat chattr chcon chgrp chmod chown chroot chrt cksum clear cmp comm cp cpio cut date dd devmem df dhcp diff dirname dmesg dos2unix du echo egrep env expand expr fallocate false fgrep file find flock fmt free freeramdisk fsfreeze fsync getconf getenforce getfattr getopt gpiodetect gpiofind gpioget gpioinfo gpioset grep groups gunzip gzip head help hostname hwclock i2cdetect i2cdump i2cget i2cset i2ctransfer iconv id ifconfig inotifyd insmod install ionice iorenice iotop kill killall ln load_policy log logger logname losetup ls lsattr lsmod lsof lspci lsusb makedevs md5sum memeater microcom mkdir mkfifo mknod mkswap mktemp modinfo modprobe more mount mountpoint mv nbd-client nc netcat netstat nice nl nohup nproc nsenter od partprobe paste patch pgrep pidof ping ping6 pivot_root pkill pmap printenv printf prlimit ps pwd pwdx readelf readlink realpath renice restorecon rev rfkill rm rmdir rmmod rtcwake runcon sed sendevent seq setenforce setfattr setsid sha1sum sha224sum sha256sum sha384sum sha512sum sleep sort split stat strings stty swapoff swapon sync sysctl tac tail tar taskset tee test time timeout top touch tr traceroute traceroute6 true truncate tty tunctl uclampset ulimit umount uname uniq unix2dos unlink unshare uptime usleep uudecode uuencode uuidgen vconfig vi vmstat watch wc which whoami xargs xxd yes zcat
```

</details>

## Termux-relevant settings

```
phantom monitor: null
max_phantom_processes: null
dnd: 0
```

(`null` = not set, Android's default applies.)


## Other Android 17 notes

- **Mali:** still r54p1, rebuilt (new build hash). 6 new device extensions, all about presenting (`VK_KHR_present_id2`, `VK_KHR_present_wait2`, `VK_EXT_present_timing`, `VK_KHR_swapchain_maintenance1`, …). `VP_ANDROID_17_requirements` is **not** supported.
- **Not checked yet:** PanVK and Pave against the rebuilt Mali kernel driver (smoke run), and the Termux phantom-process settings and sshd/proot.
