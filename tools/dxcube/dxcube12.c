/* D3D12 cube through vkd3d (D3D12 on Vulkan), presented with a Vulkan
 * Wayland swapchain whose images vkd3d wraps as D3D12 resources.
 * Usage: dxcube12 [seconds]   (0 or none: until the window is closed) */
#define COBJMACROS
#define INITGUID
#define WIDL_C_INLINE_WRAPPERS
#define VK_USE_PLATFORM_WAYLAND_KHR
#include <stdlib.h>
#include <string.h>
#include <sched.h>
#include <unistd.h>

#include "wlwin.h"
#include <vkd3d.h>
#include <vkd3d_utils.h>

#include "cube.h"

#define MAX_IMAGES 8

static void check(HRESULT hr, const char *what)
{
   if (FAILED(hr)) {
      fprintf(stderr, "dxcube12: %s failed: 0x%08x\n", what, (unsigned)hr);
      exit(1);
   }
}

static void vcheck(VkResult r, const char *what)
{
   if (r != VK_SUCCESS) {
      fprintf(stderr, "dxcube12: %s failed: %d\n", what, r);
      exit(1);
   }
}

static HRESULT signal_event(HANDLE event)
{
   return S_OK;
}

static ID3D12Resource *upload_buffer(ID3D12Device *dev, const void *data, size_t size)
{
   D3D12_HEAP_PROPERTIES heap = {.Type = D3D12_HEAP_TYPE_UPLOAD};
   D3D12_RESOURCE_DESC desc = {
      .Dimension = D3D12_RESOURCE_DIMENSION_BUFFER,
      .Width = size,
      .Height = 1,
      .DepthOrArraySize = 1,
      .MipLevels = 1,
      .SampleDesc.Count = 1,
      .Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
   };
   ID3D12Resource *res;
   check(ID3D12Device_CreateCommittedResource(dev, &heap, D3D12_HEAP_FLAG_NONE, &desc,
                                              D3D12_RESOURCE_STATE_GENERIC_READ, NULL,
                                              &IID_ID3D12Resource, (void **)&res),
         "CreateCommittedResource(buffer)");
   void *ptr;
   D3D12_RANGE none = {0, 0};
   check(ID3D12Resource_Map(res, 0, &none, &ptr), "Map");
   memcpy(ptr, data, size);
   ID3D12Resource_Unmap(res, 0, NULL);
   return res;
}

static ID3D10Blob *compile(const char *entry, const char *target)
{
   ID3D10Blob *code = NULL, *err = NULL;
   HRESULT hr = D3DCompile(cube_hlsl, sizeof(cube_hlsl) - 1, "cube.hlsl", NULL, NULL,
                           entry, target, 0, 0, &code, &err);
   if (FAILED(hr)) {
      fprintf(stderr, "dxcube12: HLSL %s: %s\n", entry,
              err ? (const char *)ID3D10Blob_GetBufferPointer(err) : "?");
      exit(1);
   }
   return code;
}

int main(int argc, char **argv)
{
   struct wlwin w;
   if (wlwin_open(&w, "dxcube12: Direct3D 12 (vkd3d)", CUBE_W, CUBE_H))
      return 1;

   /* vkd3d instance and device, with the WSI extensions we present with */
   static const char *const iexts[] = {VK_KHR_SURFACE_EXTENSION_NAME,
                                       VK_KHR_WAYLAND_SURFACE_EXTENSION_NAME};
   static const char *const dexts[] = {VK_KHR_SWAPCHAIN_EXTENSION_NAME};
   struct vkd3d_instance_create_info ici = {
      .type = VKD3D_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
      .pfn_signal_event = signal_event,
      .wchar_size = sizeof(WCHAR),
      .instance_extensions = iexts,
      .instance_extension_count = 2,
   };
   struct vkd3d_instance *inst;
   check(vkd3d_create_instance(&ici, &inst), "vkd3d_create_instance");

   struct vkd3d_device_create_info dci = {
      .type = VKD3D_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
      .minimum_feature_level = D3D_FEATURE_LEVEL_11_0,
      .instance = inst,
      .device_extensions = dexts,
      .device_extension_count = 1,
   };
   ID3D12Device *dev;
   check(vkd3d_create_device(&dci, &IID_ID3D12Device, (void **)&dev), "vkd3d_create_device");

   VkInstance vi = vkd3d_instance_get_vk_instance(inst);
   VkPhysicalDevice pd = vkd3d_get_vk_physical_device(dev);
   VkDevice vd = vkd3d_get_vk_device(dev);
   VkPhysicalDeviceProperties props;
   vkGetPhysicalDeviceProperties(pd, &props);
   printf("dxcube12: D3D12 on %s\n", props.deviceName);

   D3D12_COMMAND_QUEUE_DESC qdesc = {.Type = D3D12_COMMAND_LIST_TYPE_DIRECT};
   ID3D12CommandQueue *queue;
   check(ID3D12Device_CreateCommandQueue(dev, &qdesc, &IID_ID3D12CommandQueue, (void **)&queue),
         "CreateCommandQueue");

   /* Swapchain */
   VkWaylandSurfaceCreateInfoKHR sci = {
      .sType = VK_STRUCTURE_TYPE_WAYLAND_SURFACE_CREATE_INFO_KHR,
      .display = w.display,
      .surface = w.surface,
   };
   VkSurfaceKHR surf;
   vcheck(vkCreateWaylandSurfaceKHR(vi, &sci, NULL, &surf), "vkCreateWaylandSurfaceKHR");
   VkBool32 supported = VK_FALSE;
   vkGetPhysicalDeviceSurfaceSupportKHR(pd, vkd3d_get_vk_queue_family_index(queue), surf,
                                        &supported);
   if (!supported) {
      fprintf(stderr, "dxcube12: the queue cannot present to this surface\n");
      return 1;
   }

   VkSurfaceCapabilitiesKHR caps;
   vkGetPhysicalDeviceSurfaceCapabilitiesKHR(pd, surf, &caps);
   uint32_t nfmt = 0;
   vkGetPhysicalDeviceSurfaceFormatsKHR(pd, surf, &nfmt, NULL);
   VkSurfaceFormatKHR fmts[64];
   if (nfmt > 64)
      nfmt = 64;
   vkGetPhysicalDeviceSurfaceFormatsKHR(pd, surf, &nfmt, fmts);
   VkFormat vkfmt = VK_FORMAT_UNDEFINED;
   DXGI_FORMAT dxfmt = DXGI_FORMAT_UNKNOWN;
   for (uint32_t i = 0; i < nfmt && !vkfmt; i++) {
      if (fmts[i].format == VK_FORMAT_B8G8R8A8_UNORM) {
         vkfmt = fmts[i].format;
         dxfmt = DXGI_FORMAT_B8G8R8A8_UNORM;
      } else if (fmts[i].format == VK_FORMAT_R8G8B8A8_UNORM) {
         vkfmt = fmts[i].format;
         dxfmt = DXGI_FORMAT_R8G8B8A8_UNORM;
      }
   }
   if (!vkfmt) {
      fprintf(stderr, "dxcube12: no 8-bit UNORM surface format\n");
      return 1;
   }

   VkExtent2D extent = caps.currentExtent;
   if (extent.width == UINT32_MAX)
      extent = (VkExtent2D){CUBE_W, CUBE_H};
   uint32_t want = caps.minImageCount < 2 ? 2 : caps.minImageCount;
   if (caps.maxImageCount && want > caps.maxImageCount)
      want = caps.maxImageCount;
   VkCompositeAlphaFlagBitsKHR alpha = VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR;
   if (!(caps.supportedCompositeAlpha & alpha))
      alpha = (VkCompositeAlphaFlagBitsKHR)(caps.supportedCompositeAlpha &
                                            -caps.supportedCompositeAlpha);
   VkSwapchainCreateInfoKHR swci = {
      .sType = VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR,
      .surface = surf,
      .minImageCount = want,
      .imageFormat = vkfmt,
      .imageColorSpace = VK_COLOR_SPACE_SRGB_NONLINEAR_KHR,
      .imageExtent = extent,
      .imageArrayLayers = 1,
      .imageUsage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT |
                    (caps.supportedUsageFlags & (VK_IMAGE_USAGE_TRANSFER_SRC_BIT |
                                                 VK_IMAGE_USAGE_TRANSFER_DST_BIT)),
      .imageSharingMode = VK_SHARING_MODE_EXCLUSIVE,
      .preTransform = caps.currentTransform,
      .compositeAlpha = alpha,
      .presentMode = VK_PRESENT_MODE_FIFO_KHR,
      .clipped = VK_TRUE,
   };
   VkPresentModeKHR mode = VK_PRESENT_MODE_FIFO_KHR;
   if (!cube_vsync()) {
      uint32_t nmodes = 0;
      VkPresentModeKHR modes[16];
      vkGetPhysicalDeviceSurfacePresentModesKHR(pd, surf, &nmodes, NULL);
      if (nmodes > 16)
         nmodes = 16;
      vkGetPhysicalDeviceSurfacePresentModesKHR(pd, surf, &nmodes, modes);
      for (uint32_t i = 0; i < nmodes; i++) {
         if (modes[i] == VK_PRESENT_MODE_IMMEDIATE_KHR)
            mode = modes[i];
         else if (modes[i] == VK_PRESENT_MODE_MAILBOX_KHR && mode == VK_PRESENT_MODE_FIFO_KHR)
            mode = modes[i];
      }
   }
   swci.presentMode = mode;
   if (mode != VK_PRESENT_MODE_FIFO_KHR && want < 3 &&
       (!caps.maxImageCount || caps.maxImageCount >= 3))
      swci.minImageCount = 3;
   printf("dxcube12: present mode %s\n", mode == VK_PRESENT_MODE_IMMEDIATE_KHR ? "immediate (no vsync)" :
          mode == VK_PRESENT_MODE_MAILBOX_KHR ? "mailbox (no vsync)" : "fifo (vsync)");
   VkSwapchainKHR sc;
   vcheck(vkCreateSwapchainKHR(vd, &swci, NULL, &sc), "vkCreateSwapchainKHR");
   uint32_t nimg = 0;
   vkGetSwapchainImagesKHR(vd, sc, &nimg, NULL);
   if (nimg > MAX_IMAGES)
      nimg = MAX_IMAGES;
   VkImage images[MAX_IMAGES];
   vkGetSwapchainImagesKHR(vd, sc, &nimg, images);

   /* The swapchain images as D3D12 render targets */
   D3D12_DESCRIPTOR_HEAP_DESC rtv_desc = {.Type = D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                                          .NumDescriptors = nimg};
   ID3D12DescriptorHeap *rtv_heap;
   check(ID3D12Device_CreateDescriptorHeap(dev, &rtv_desc, &IID_ID3D12DescriptorHeap,
                                           (void **)&rtv_heap),
         "CreateDescriptorHeap(RTV)");
   UINT rtv_step =
      ID3D12Device_GetDescriptorHandleIncrementSize(dev, D3D12_DESCRIPTOR_HEAP_TYPE_RTV);
   D3D12_CPU_DESCRIPTOR_HANDLE rtv0 = ID3D12DescriptorHeap_GetCPUDescriptorHandleForHeapStart(rtv_heap);
   ID3D12Resource *targets[MAX_IMAGES];
   for (uint32_t i = 0; i < nimg; i++) {
      struct vkd3d_image_resource_create_info ri = {
         .type = VKD3D_STRUCTURE_TYPE_IMAGE_RESOURCE_CREATE_INFO,
         .vk_image = images[i],
         .desc = {
            .Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            .Width = extent.width,
            .Height = extent.height,
            .DepthOrArraySize = 1,
            .MipLevels = 1,
            .Format = dxfmt,
            .SampleDesc.Count = 1,
            .Layout = D3D12_TEXTURE_LAYOUT_UNKNOWN,
            .Flags = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
         },
         .flags = VKD3D_RESOURCE_INITIAL_STATE_TRANSITION | VKD3D_RESOURCE_PRESENT_STATE_TRANSITION,
         .present_state = D3D12_RESOURCE_STATE_PRESENT,
      };
      check(vkd3d_create_image_resource(dev, &ri, &targets[i]), "vkd3d_create_image_resource");
      D3D12_CPU_DESCRIPTOR_HANDLE h = {rtv0.ptr + i * rtv_step};
      ID3D12Device_CreateRenderTargetView(dev, targets[i], NULL, h);
   }

   /* Depth buffer */
   D3D12_HEAP_PROPERTIES def_heap = {.Type = D3D12_HEAP_TYPE_DEFAULT};
   D3D12_RESOURCE_DESC ddesc = {
      .Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D,
      .Width = extent.width,
      .Height = extent.height,
      .DepthOrArraySize = 1,
      .MipLevels = 1,
      .Format = DXGI_FORMAT_D32_FLOAT,
      .SampleDesc.Count = 1,
      .Flags = D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
   };
   D3D12_CLEAR_VALUE dclear = {.Format = DXGI_FORMAT_D32_FLOAT, .DepthStencil.Depth = 1.0f};
   ID3D12Resource *depth;
   check(ID3D12Device_CreateCommittedResource(dev, &def_heap, D3D12_HEAP_FLAG_NONE, &ddesc,
                                              D3D12_RESOURCE_STATE_DEPTH_WRITE, &dclear,
                                              &IID_ID3D12Resource, (void **)&depth),
         "CreateCommittedResource(depth)");
   D3D12_DESCRIPTOR_HEAP_DESC dsv_desc = {.Type = D3D12_DESCRIPTOR_HEAP_TYPE_DSV,
                                          .NumDescriptors = 1};
   ID3D12DescriptorHeap *dsv_heap;
   check(ID3D12Device_CreateDescriptorHeap(dev, &dsv_desc, &IID_ID3D12DescriptorHeap,
                                           (void **)&dsv_heap),
         "CreateDescriptorHeap(DSV)");
   D3D12_CPU_DESCRIPTOR_HANDLE dsv = ID3D12DescriptorHeap_GetCPUDescriptorHandleForHeapStart(dsv_heap);
   ID3D12Device_CreateDepthStencilView(dev, depth, NULL, dsv);

   /* Root signature: the matrix as 16 root constants for the vertex shader */
   D3D12_ROOT_PARAMETER param = {
      .ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
      .Constants = {.ShaderRegister = 0, .RegisterSpace = 0, .Num32BitValues = 16},
      .ShaderVisibility = D3D12_SHADER_VISIBILITY_VERTEX,
   };
   D3D12_ROOT_SIGNATURE_DESC rsd = {
      .NumParameters = 1,
      .pParameters = &param,
      .Flags = D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT,
   };
   ID3D10Blob *rs_blob, *rs_err = NULL;
   check(D3D12SerializeRootSignature(&rsd, D3D_ROOT_SIGNATURE_VERSION_1_0, &rs_blob, &rs_err),
         "D3D12SerializeRootSignature");
   ID3D12RootSignature *root;
   check(ID3D12Device_CreateRootSignature(dev, 0, ID3D10Blob_GetBufferPointer(rs_blob),
                                          ID3D10Blob_GetBufferSize(rs_blob),
                                          &IID_ID3D12RootSignature, (void **)&root),
         "CreateRootSignature");

   /* Pipeline */
   ID3D10Blob *vs = compile("vs", "vs_5_0"), *ps = compile("ps", "ps_5_0");
   D3D12_INPUT_ELEMENT_DESC elems[] = {
      {"POSITION", 0, DXGI_FORMAT_R32G32B32_FLOAT, 0, 0,
       D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA, 0},
      {"COLOR", 0, DXGI_FORMAT_R32G32B32A32_FLOAT, 0, 12,
       D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA, 0},
   };
   D3D12_GRAPHICS_PIPELINE_STATE_DESC pdesc = {0};
   pdesc.pRootSignature = root;
   pdesc.VS.pShaderBytecode = ID3D10Blob_GetBufferPointer(vs);
   pdesc.VS.BytecodeLength = ID3D10Blob_GetBufferSize(vs);
   pdesc.PS.pShaderBytecode = ID3D10Blob_GetBufferPointer(ps);
   pdesc.PS.BytecodeLength = ID3D10Blob_GetBufferSize(ps);
   pdesc.BlendState.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL;
   pdesc.SampleMask = 0xffffffffu;
   pdesc.RasterizerState.FillMode = D3D12_FILL_MODE_SOLID;
   pdesc.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
   pdesc.RasterizerState.DepthClipEnable = TRUE;
   pdesc.DepthStencilState.DepthEnable = TRUE;
   pdesc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
   pdesc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_LESS;
   pdesc.InputLayout.pInputElementDescs = elems;
   pdesc.InputLayout.NumElements = 2;
   pdesc.PrimitiveTopologyType = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
   pdesc.NumRenderTargets = 1;
   pdesc.RTVFormats[0] = dxfmt;
   pdesc.DSVFormat = DXGI_FORMAT_D32_FLOAT;
   pdesc.SampleDesc.Count = 1;
   ID3D12PipelineState *pso;
   check(ID3D12Device_CreateGraphicsPipelineState(dev, &pdesc, &IID_ID3D12PipelineState,
                                                  (void **)&pso),
         "CreateGraphicsPipelineState");

   ID3D12Resource *vb = upload_buffer(dev, cube_vertices, sizeof(cube_vertices));
   ID3D12Resource *ib = upload_buffer(dev, cube_indices, sizeof(cube_indices));
   D3D12_VERTEX_BUFFER_VIEW vbv = {ID3D12Resource_GetGPUVirtualAddress(vb),
                                   sizeof(cube_vertices), sizeof(struct cube_vertex)};
   D3D12_INDEX_BUFFER_VIEW ibv = {ID3D12Resource_GetGPUVirtualAddress(ib),
                                  sizeof(cube_indices), DXGI_FORMAT_R16_UINT};

   ID3D12CommandAllocator *alloc;
   check(ID3D12Device_CreateCommandAllocator(dev, D3D12_COMMAND_LIST_TYPE_DIRECT,
                                             &IID_ID3D12CommandAllocator, (void **)&alloc),
         "CreateCommandAllocator");
   ID3D12GraphicsCommandList *list;
   check(ID3D12Device_CreateCommandList(dev, 0, D3D12_COMMAND_LIST_TYPE_DIRECT, alloc, pso,
                                        &IID_ID3D12GraphicsCommandList, (void **)&list),
         "CreateCommandList");
   ID3D12GraphicsCommandList_Close(list);
   ID3D12Fence *fence;
   check(ID3D12Device_CreateFence(dev, 0, D3D12_FENCE_FLAG_NONE, &IID_ID3D12Fence, (void **)&fence),
         "CreateFence");
   UINT64 fence_value = 0;

   VkFenceCreateInfo fci = {.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO};
   VkFence acquired;
   vkCreateFence(vd, &fci, NULL, &acquired);

   struct cube_clock clock;
   cube_clock_init(&clock, "dxcube12", argc, argv);
   do {
      if (!wlwin_poll(&w))
         break;
      uint32_t idx;
      VkResult r = vkAcquireNextImageKHR(vd, sc, UINT64_MAX, VK_NULL_HANDLE, acquired, &idx);
      if (r != VK_SUCCESS && r != VK_SUBOPTIMAL_KHR)
         vcheck(r, "vkAcquireNextImageKHR");
      vkWaitForFences(vd, 1, &acquired, VK_TRUE, UINT64_MAX);
      vkResetFences(vd, 1, &acquired);

      ID3D12CommandAllocator_Reset(alloc);
      ID3D12GraphicsCommandList_Reset(list, alloc, pso);
      D3D12_RESOURCE_BARRIER b = {.Type = D3D12_RESOURCE_BARRIER_TYPE_TRANSITION};
      b.Transition.pResource = targets[idx];
      b.Transition.Subresource = D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;
      b.Transition.StateBefore = D3D12_RESOURCE_STATE_PRESENT;
      b.Transition.StateAfter = D3D12_RESOURCE_STATE_RENDER_TARGET;
      ID3D12GraphicsCommandList_ResourceBarrier(list, 1, &b);

      D3D12_CPU_DESCRIPTOR_HANDLE rtv = {rtv0.ptr + idx * rtv_step};
      static const float clear[4] = {0.10f, 0.12f, 0.20f, 1.0f};
      cube_mat mvp = cube_mvp(cube_time(&clock));
      D3D12_VIEWPORT vp = {0, 0, (float)extent.width, (float)extent.height, 0, 1};
      D3D12_RECT sr = {0, 0, (LONG)extent.width, (LONG)extent.height};
      ID3D12GraphicsCommandList_SetGraphicsRootSignature(list, root);
      ID3D12GraphicsCommandList_SetGraphicsRoot32BitConstants(list, 0, 16, mvp.m, 0);
      ID3D12GraphicsCommandList_RSSetViewports(list, 1, &vp);
      ID3D12GraphicsCommandList_RSSetScissorRects(list, 1, &sr);
      ID3D12GraphicsCommandList_OMSetRenderTargets(list, 1, &rtv, FALSE, &dsv);
      ID3D12GraphicsCommandList_ClearRenderTargetView(list, rtv, clear, 0, NULL);
      ID3D12GraphicsCommandList_ClearDepthStencilView(list, dsv, D3D12_CLEAR_FLAG_DEPTH, 1.0f, 0,
                                                      0, NULL);
      ID3D12GraphicsCommandList_IASetPrimitiveTopology(list, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
      ID3D12GraphicsCommandList_IASetVertexBuffers(list, 0, 1, &vbv);
      ID3D12GraphicsCommandList_IASetIndexBuffer(list, &ibv);
      ID3D12GraphicsCommandList_DrawIndexedInstanced(list, 36, 1, 0, 0, 0);

      b.Transition.StateBefore = D3D12_RESOURCE_STATE_RENDER_TARGET;
      b.Transition.StateAfter = D3D12_RESOURCE_STATE_PRESENT;
      ID3D12GraphicsCommandList_ResourceBarrier(list, 1, &b);
      check(ID3D12GraphicsCommandList_Close(list), "Close");
      ID3D12CommandQueue_ExecuteCommandLists(queue, 1, (ID3D12CommandList **)&list);
      ID3D12CommandQueue_Signal(queue, fence, ++fence_value);
      while (ID3D12Fence_GetCompletedValue(fence) < fence_value)
         sched_yield();

      VkPresentInfoKHR pi = {
         .sType = VK_STRUCTURE_TYPE_PRESENT_INFO_KHR,
         .swapchainCount = 1,
         .pSwapchains = &sc,
         .pImageIndices = &idx,
      };
      VkQueue vq = vkd3d_acquire_vk_queue(queue);
      r = vkQueuePresentKHR(vq, &pi);
      vkd3d_release_vk_queue(queue);
      if (r != VK_SUCCESS && r != VK_SUBOPTIMAL_KHR)
         vcheck(r, "vkQueuePresentKHR");
   } while (cube_clock_tick(&clock));

   printf("dxcube12: %u frames, done\n", clock.total);
   vkDeviceWaitIdle(vd);
   return 0;
}
