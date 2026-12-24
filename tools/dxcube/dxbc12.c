/* Block-compressed textures through Direct3D 12 (vkd3d), without a window.
 *
 *   dxbc12
 *
 * Every BC format, 512x512 with mips and random blocks: uploaded with
 * CopyTextureRegion, copied with CopyResource, a region of it copied again, and
 * both read back: bit for bit? A compute shader also loads every texel of every
 * level and prints a sum of their bits, which has to be the same in the exact
 * modes of the driver. */
#define COBJMACROS
#define INITGUID
#define WIDL_C_INLINE_WRAPPERS
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#include <vkd3d.h>
#include <vkd3d_utils.h>

#define SIZE 512
#define LEVELS 10

static const struct {
   const char *name;
   DXGI_FORMAT format;
   unsigned block_B;
} formats[] = {
   {"BC1_UNORM", DXGI_FORMAT_BC1_UNORM, 8},       {"BC1_SRGB", DXGI_FORMAT_BC1_UNORM_SRGB, 8},
   {"BC2_UNORM", DXGI_FORMAT_BC2_UNORM, 16},      {"BC2_SRGB", DXGI_FORMAT_BC2_UNORM_SRGB, 16},
   {"BC3_UNORM", DXGI_FORMAT_BC3_UNORM, 16},      {"BC3_SRGB", DXGI_FORMAT_BC3_UNORM_SRGB, 16},
   {"BC4_UNORM", DXGI_FORMAT_BC4_UNORM, 8},       {"BC4_SNORM", DXGI_FORMAT_BC4_SNORM, 8},
   {"BC5_UNORM", DXGI_FORMAT_BC5_UNORM, 16},      {"BC5_SNORM", DXGI_FORMAT_BC5_SNORM, 16},
   {"BC6H_UF16", DXGI_FORMAT_BC6H_UF16, 16},      {"BC6H_SF16", DXGI_FORMAT_BC6H_SF16, 16},
   {"BC7_UNORM", DXGI_FORMAT_BC7_UNORM, 16},      {"BC7_SRGB", DXGI_FORMAT_BC7_UNORM_SRGB, 16},
};

static const char shader[] =
   "Texture2D<float4> t : register(t0);\n"
   "RWStructuredBuffer<uint> o : register(u0);\n"
   "cbuffer c : register(b0) { uint level; };\n"
   "[numthreads(8, 8, 1)] void main(uint3 id : SV_DispatchThreadID) {\n"
   "   uint w, h, n;\n"
   "   t.GetDimensions(level, w, h, n);\n"
   "   if (id.x >= w || id.y >= h) return;\n"
   "   uint4 v = asuint(t.Load(int3(id.xy, level)));\n"
   "   uint s = (id.y * 1021 + id.x) * 2654435761u + level;\n"
   "   s = (s ^ v.x) * 16777619u; s = (s ^ v.y) * 16777619u;\n"
   "   s = (s ^ v.z) * 16777619u; s = (s ^ v.w) * 16777619u;\n"
   "   InterlockedAdd(o[0], s ^ (s >> 15));\n"
   "}\n";

static ID3D12Device *dev;
static ID3D12CommandQueue *queue;
static ID3D12CommandAllocator *alloc;
static ID3D12GraphicsCommandList *list;
static ID3D12Fence *fence;
static uint64_t fence_value;

static void check(HRESULT hr, const char *what)
{
   if (FAILED(hr)) {
      fprintf(stderr, "dxbc12: %s failed: 0x%08x\n", what, (unsigned)hr);
      exit(1);
   }
}

static ID3D12Resource *buffer(size_t size, D3D12_HEAP_TYPE type, D3D12_RESOURCE_STATES state,
                              D3D12_RESOURCE_FLAGS flags)
{
   const D3D12_HEAP_PROPERTIES heap = {.Type = type};
   const D3D12_RESOURCE_DESC desc = {
      .Dimension = D3D12_RESOURCE_DIMENSION_BUFFER,
      .Width = size,
      .Height = 1,
      .DepthOrArraySize = 1,
      .MipLevels = 1,
      .SampleDesc.Count = 1,
      .Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
      .Flags = flags,
   };
   ID3D12Resource *res;
   check(ID3D12Device_CreateCommittedResource(dev, &heap, D3D12_HEAP_FLAG_NONE, &desc, state, NULL,
                                              &IID_ID3D12Resource, (void **)&res), "buffer");
   return res;
}

static D3D12_RESOURCE_DESC texture_desc(DXGI_FORMAT format)
{
   return (D3D12_RESOURCE_DESC){
      .Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D,
      .Width = SIZE,
      .Height = SIZE,
      .DepthOrArraySize = 1,
      .MipLevels = LEVELS,
      .Format = format,
      .SampleDesc.Count = 1,
   };
}

static ID3D12Resource *texture(DXGI_FORMAT format)
{
   const D3D12_HEAP_PROPERTIES heap = {.Type = D3D12_HEAP_TYPE_DEFAULT};
   const D3D12_RESOURCE_DESC desc = texture_desc(format);
   ID3D12Resource *res;
   check(ID3D12Device_CreateCommittedResource(dev, &heap, D3D12_HEAP_FLAG_NONE, &desc,
                                              D3D12_RESOURCE_STATE_COPY_DEST, NULL, &IID_ID3D12Resource,
                                              (void **)&res), "texture");
   return res;
}

static void barrier(ID3D12Resource *res, D3D12_RESOURCE_STATES from, D3D12_RESOURCE_STATES to)
{
   const D3D12_RESOURCE_BARRIER b = {
      .Type = D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
      .Transition = {res, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, from, to},
   };
   ID3D12GraphicsCommandList_ResourceBarrier(list, 1, &b);
}

static void run(void)
{
   check(ID3D12GraphicsCommandList_Close(list), "Close");
   ID3D12CommandList *lists[] = {(ID3D12CommandList *)list};
   ID3D12CommandQueue_ExecuteCommandLists(queue, 1, lists);
   check(ID3D12CommandQueue_Signal(queue, fence, ++fence_value), "Signal");
   while (ID3D12Fence_GetCompletedValue(fence) < fence_value)
      usleep(200);
   check(ID3D12Device_GetDeviceRemovedReason(dev), "the device");
   check(ID3D12CommandAllocator_Reset(alloc), "Reset(allocator)");
   check(ID3D12GraphicsCommandList_Reset(list, alloc, NULL), "Reset(list)");
}

static uint32_t rnd(void)
{
   static uint32_t s = 2463534242u;
   s ^= s << 13, s ^= s >> 17, s ^= s << 5;
   return s;
}

int main(void)
{
   check(D3D12CreateDevice(NULL, D3D_FEATURE_LEVEL_11_0, &IID_ID3D12Device, (void **)&dev), "D3D12CreateDevice");
   static const D3D_FEATURE_LEVEL all[] = {D3D_FEATURE_LEVEL_12_1, D3D_FEATURE_LEVEL_12_0, D3D_FEATURE_LEVEL_11_1,
                                           D3D_FEATURE_LEVEL_11_0};
   D3D12_FEATURE_DATA_FEATURE_LEVELS fl = {4, all};
   check(ID3D12Device_CheckFeatureSupport(dev, D3D12_FEATURE_FEATURE_LEVELS, &fl, sizeof(fl)), "feature levels");
   printf("Direct3D 12 feature level %x_%x\n", fl.MaxSupportedFeatureLevel >> 12, (fl.MaxSupportedFeatureLevel >> 8) & 15);
   const D3D12_COMMAND_QUEUE_DESC qd = {.Type = D3D12_COMMAND_LIST_TYPE_DIRECT};
   check(ID3D12Device_CreateCommandQueue(dev, &qd, &IID_ID3D12CommandQueue, (void **)&queue), "queue");
   check(ID3D12Device_CreateCommandAllocator(dev, D3D12_COMMAND_LIST_TYPE_DIRECT, &IID_ID3D12CommandAllocator,
                                             (void **)&alloc), "allocator");
   check(ID3D12Device_CreateCommandList(dev, 0, D3D12_COMMAND_LIST_TYPE_DIRECT, alloc, NULL,
                                        &IID_ID3D12GraphicsCommandList, (void **)&list), "list");
   check(ID3D12Device_CreateFence(dev, 0, D3D12_FENCE_FLAG_NONE, &IID_ID3D12Fence, (void **)&fence), "fence");

   ID3DBlob *code, *err = NULL, *sig;
   if (FAILED(D3DCompile(shader, sizeof(shader) - 1, NULL, NULL, NULL, "main", "cs_5_0", 0, 0, &code, &err))) {
      fprintf(stderr, "%s\n", err ? (char *)ID3D10Blob_GetBufferPointer(err) : "D3DCompile");
      return 1;
   }
   const D3D12_DESCRIPTOR_RANGE range = {D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 1, 0, 0, 0};
   const D3D12_ROOT_PARAMETER params[3] = {
      {.ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE, .DescriptorTable = {1, &range}},
      {.ParameterType = D3D12_ROOT_PARAMETER_TYPE_UAV},
      {.ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS, .Constants = {0, 0, 1}},
   };
   const D3D12_ROOT_SIGNATURE_DESC rsd = {.NumParameters = 3, .pParameters = params};
   ID3D12RootSignature *rs;
   check(D3D12SerializeRootSignature(&rsd, D3D_ROOT_SIGNATURE_VERSION_1, &sig, NULL), "root signature");
   check(ID3D12Device_CreateRootSignature(dev, 0, ID3D10Blob_GetBufferPointer(sig), ID3D10Blob_GetBufferSize(sig),
                                          &IID_ID3D12RootSignature, (void **)&rs), "CreateRootSignature");
   const D3D12_COMPUTE_PIPELINE_STATE_DESC pd = {
      .pRootSignature = rs,
      .CS = {ID3D10Blob_GetBufferPointer(code), ID3D10Blob_GetBufferSize(code)},
   };
   ID3D12PipelineState *pso;
   check(ID3D12Device_CreateComputePipelineState(dev, &pd, &IID_ID3D12PipelineState, (void **)&pso), "pipeline");
   const D3D12_DESCRIPTOR_HEAP_DESC hd = {D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 1,
                                          D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, 0};
   ID3D12DescriptorHeap *heap;
   check(ID3D12Device_CreateDescriptorHeap(dev, &hd, &IID_ID3D12DescriptorHeap, (void **)&heap), "descriptor heap");

   unsigned wrong = 0;
   for (unsigned f = 0; f < sizeof(formats) / sizeof(formats[0]); f++) {
      const D3D12_RESOURCE_DESC desc = texture_desc(formats[f].format);
      D3D12_PLACED_SUBRESOURCE_FOOTPRINT at[LEVELS];
      UINT rows[LEVELS];
      UINT64 row_B[LEVELS], size;
      ID3D12Device_GetCopyableFootprints(dev, &desc, 0, LEVELS, 0, at, rows, row_B, &size);

      ID3D12Resource *up = buffer(size, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ, 0);
      ID3D12Resource *back[2];
      for (int i = 0; i < 2; i++)
         back[i] = buffer(size, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST, 0);
      ID3D12Resource *zero = buffer(4, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ, 0);
      ID3D12Resource *sum = buffer(4, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COPY_DEST,
                                   D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
      ID3D12Resource *sum_back = buffer(4, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST, 0);
      ID3D12Resource *a = texture(formats[f].format), *b = texture(formats[f].format);

      uint32_t *in;
      check(ID3D12Resource_Map(up, 0, NULL, (void **)&in), "Map");
      for (size_t i = 0; i < size / 4; i++)
         in[i] = rnd();

      D3D12_TEXTURE_COPY_LOCATION tex = {.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX};
      D3D12_TEXTURE_COPY_LOCATION mem = {.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT};
      for (unsigned l = 0; l < LEVELS; l++) {
         tex.pResource = a, tex.SubresourceIndex = l;
         mem.pResource = up, mem.PlacedFootprint = at[l];
         ID3D12GraphicsCommandList_CopyTextureRegion(list, &tex, 0, 0, 0, &mem, NULL);
      }
      barrier(a, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE);
      ID3D12GraphicsCommandList_CopyResource(list, b, a);
      barrier(b, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE);
      barrier(a, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST);
      /* 148x100 texels from (24, 36) to (200, 312) */
      D3D12_TEXTURE_COPY_LOCATION from = {.pResource = b, .Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX};
      const D3D12_BOX box = {24, 36, 0, 172, 136, 1};
      tex.pResource = a, tex.SubresourceIndex = 0;
      ID3D12GraphicsCommandList_CopyTextureRegion(list, &tex, 200, 312, 0, &from, &box);
      barrier(a, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE);
      for (int i = 0; i < 2; i++) {
         for (unsigned l = 0; l < LEVELS; l++) {
            tex.pResource = i ? b : a, tex.SubresourceIndex = l;
            mem.pResource = back[i], mem.PlacedFootprint = at[l];
            ID3D12GraphicsCommandList_CopyTextureRegion(list, &mem, 0, 0, 0, &tex, NULL);
         }
      }

      /* vkd3d does not clear new memory */
      uint32_t *z;
      check(ID3D12Resource_Map(zero, 0, NULL, (void **)&z), "Map");
      *z = 0;
      ID3D12GraphicsCommandList_CopyBufferRegion(list, sum, 0, zero, 0, 4);
      barrier(sum, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);

      barrier(a, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
      D3D12_CPU_DESCRIPTOR_HANDLE cpu = ID3D12DescriptorHeap_GetCPUDescriptorHandleForHeapStart(heap);
      ID3D12Device_CreateShaderResourceView(dev, a, NULL, cpu);
      ID3D12GraphicsCommandList_SetDescriptorHeaps(list, 1, &heap);
      ID3D12GraphicsCommandList_SetPipelineState(list, pso);
      ID3D12GraphicsCommandList_SetComputeRootSignature(list, rs);
      ID3D12GraphicsCommandList_SetComputeRootDescriptorTable(
         list, 0, ID3D12DescriptorHeap_GetGPUDescriptorHandleForHeapStart(heap));
      ID3D12GraphicsCommandList_SetComputeRootUnorderedAccessView(list, 1,
                                                                  ID3D12Resource_GetGPUVirtualAddress(sum));
      for (unsigned l = 0; l < LEVELS; l++) {
         ID3D12GraphicsCommandList_SetComputeRoot32BitConstant(list, 2, l, 0);
         const unsigned groups = ((SIZE >> l) + 7) / 8;
         ID3D12GraphicsCommandList_Dispatch(list, groups, groups, 1);
      }
      barrier(sum, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
      ID3D12GraphicsCommandList_CopyBufferRegion(list, sum_back, 0, sum, 0, 4);
      run();

      /* a has the region over what was uploaded */
      const unsigned block_B = formats[f].block_B;
      unsigned bad[2] = {0, 0};
      for (int i = 0; i < 2; i++) {
         const uint8_t *src = (const uint8_t *)in, *out;
         check(ID3D12Resource_Map(back[i], 0, NULL, (void **)&out), "Map");
         for (unsigned l = 0; l < LEVELS; l++) {
            for (unsigned y = 0; y < rows[l]; y++) {
               for (unsigned x = 0; x < row_B[l] / block_B; x++) {
                  unsigned sx = x, sy = y;
                  if (!i && !l && x >= 50 && x < 50 + 37 && y >= 78 && y < 78 + 25)
                     sx = x - 50 + 6, sy = y - 78 + 9;
                  bad[i] += memcmp(src + at[l].Offset + sy * at[l].Footprint.RowPitch + sx * block_B,
                                   out + at[l].Offset + y * at[l].Footprint.RowPitch + x * block_B, block_B) != 0;
               }
            }
         }
         ID3D12Resource_Unmap(back[i], 0, NULL);
      }
      uint32_t *s;
      check(ID3D12Resource_Map(sum_back, 0, NULL, (void **)&s), "Map");
      printf("%-10s wrong blocks: %u after CopyResource, %u after the region; texels %08x\n", formats[f].name, bad[1],
             bad[0], *s);
      wrong += bad[0] + bad[1];

      ID3D12Resource *all[] = {up, back[0], back[1], zero, sum, sum_back, a, b};
      for (unsigned i = 0; i < sizeof(all) / sizeof(all[0]); i++)
         ID3D12Resource_Release(all[i]);
   }
   printf("%s\n", wrong ? "FAIL" : "PASS");
   return wrong != 0;
}
