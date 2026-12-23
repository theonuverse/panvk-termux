/*
 * Waits for an event that the host sets after the submit (vkSetEvent): all that comes after the wait
 * has to stay undone until then, and has to see what the host wrote before it set the event.
 *
 *   event_test [-v] [-n rounds] [filter ...]
 */
#include "vkt.h"
#include "event_shaders.h"

enum { N = 256, ARGS = N };            /* in: N values, then the arguments of the indirect commands */
enum { COPY, DISPATCH, INDIRECT, VERTEX, FRAGMENT, NOTHING };
static const struct { const char *name; VkPipelineStageFlags2 stage; VkAccessFlags2 access; } users[] = {
   {"copy", VK_PIPELINE_STAGE_2_COPY_BIT, VK_ACCESS_2_TRANSFER_READ_BIT},
   {"dispatch", VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT, VK_ACCESS_2_SHADER_READ_BIT},
   {"indirect", VK_PIPELINE_STAGE_2_DRAW_INDIRECT_BIT | VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT, VK_ACCESS_2_INDIRECT_COMMAND_READ_BIT | VK_ACCESS_2_SHADER_READ_BIT},
   {"vertex", VK_PIPELINE_STAGE_2_VERTEX_SHADER_BIT, VK_ACCESS_2_SHADER_READ_BIT},
   {"fragment", VK_PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT, VK_ACCESS_2_SHADER_READ_BIT},
   {"nothing", VK_PIPELINE_STAGE_2_NONE, 0},
};
static const struct { const char *name; VkPipelineStageFlags2 stage; } srcs[] = {
   {"host", 0}, {"host+compute", VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT}, {"host+indirect", VK_PIPELINE_STAGE_2_DRAW_INDIRECT_BIT},
   {"host+vertex", VK_PIPELINE_STAGE_2_VERTEX_SHADER_BIT}, {"host+fragment", VK_PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT},
};
static const char *whens[] = {"after", "before"};    /* the submit */

int main(int argc, char **argv)
{
   int verbose = 0, rounds = 3, right = 0, wrong = 0, a = 1;
   for (; a < argc && argv[a][0] == '-'; a++) {
      if (argv[a][1] == 'v') verbose = 1;
      else if (argv[a][1] == 'n') rounds = atoi(argv[++a]);
   }
   vkt_init(NULL, NULL, 0);
   struct buf in = buf_new((N + 4) * 4), out = buf_new(N * 4);
   struct binds bi = binds_new((const struct buf *[]){&in, &out}, 2, 4);
   VkPipeline comp, draw;
   CHECK(vkCreateComputePipelines(dev, NULL, 1, &(VkComputePipelineCreateInfo){.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .layout = bi.pl,
      .stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, NULL, 0, VK_SHADER_STAGE_COMPUTE_BIT, MOD(event_copy_comp), "main"}}, NULL, &comp));
   draw = pipe_new(&(struct pipe){.vs = MOD(event_draw_vert), .fs = MOD(event_draw_frag), .layout = bi.pl, .topo = VK_PRIMITIVE_TOPOLOGY_POINT_LIST, .w = N, .h = 1});
   VkEvent ev;
   CHECK(vkCreateEvent(dev, &(VkEventCreateInfo){VK_STRUCTURE_TYPE_EVENT_CREATE_INFO}, NULL, &ev));
   uint32_t *ip = in.p, *op = out.p, seed = 1;

   for (unsigned c = 0; c < ARRAY(users) * ARRAY(srcs) * 2 * 2 * 2; c++) {
      const unsigned u = c / 40, s = c / 8 % 5, late = !(c & 1), one = c >> 1 & 1, all = c >> 2 & 1;
      snprintf(vkt_name, sizeof(vkt_name), "%s from %s to %s, set %s the submit, vkCmdWaitEvents%s", users[u].name, srcs[s].name,
               all ? "all" : "its stage", whens[!late], one ? "" : "2");
      int run = a == argc;
      for (int i = a; i < argc; i++) run |= strstr(vkt_name, argv[i]) != NULL;
      if (!run || (all && u == NOTHING)) continue;
      const char *bad = NULL;

      for (int r = 0; r < rounds && !bad; r++) {
         /* What a use that does not wait sees */
         for (int i = 0; i < N; i++) ip[i] = 1, op[i] = 0;
         memset(ip + ARGS, 0, 16);
         CHECK(vkResetEvent(dev, ev));

         VkCommandBuffer cb = cb_begin();
         const VkPipelineStageFlags2 src = srcs[s].stage | VK_PIPELINE_STAGE_2_HOST_BIT, dst = all ? VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT : users[u].stage;
         const VkAccessFlags2 da = all ? VK_ACCESS_2_MEMORY_READ_BIT : users[u].access;
         if (one)
            vkCmdWaitEvents(cb, 1, &ev, src, dst ? dst : VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, 1,
               &(VkMemoryBarrier){VK_STRUCTURE_TYPE_MEMORY_BARRIER, NULL, VK_ACCESS_HOST_WRITE_BIT, da}, 0, NULL, 0, NULL);
         else
            vkCmdWaitEvents2(cb, 1, &ev, &(VkDependencyInfo){.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .memoryBarrierCount = 1,
               .pMemoryBarriers = &(VkMemoryBarrier2){VK_STRUCTURE_TYPE_MEMORY_BARRIER_2, NULL, src, VK_ACCESS_2_HOST_WRITE_BIT, dst, da}});
         vkCmdBindDescriptorSets(cb, VK_PIPELINE_BIND_POINT_COMPUTE, bi.pl, 0, 1, &bi.ds, 0, NULL);
         vkCmdBindDescriptorSets(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, bi.pl, 0, 1, &bi.ds, 0, NULL);
         vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_COMPUTE, comp);
         vkCmdBindPipeline(cb, VK_PIPELINE_BIND_POINT_GRAPHICS, draw);
         vkCmdPushConstants(cb, bi.pl, VK_SHADER_STAGE_ALL, 0, 4, &(uint32_t){u == VERTEX});
         if (u == COPY) vkCmdCopyBuffer(cb, in.b, out.b, 1, &(VkBufferCopy){0, 0, N * 4});
         if (u == DISPATCH) vkCmdDispatch(cb, N, 1, 1);
         if (u == INDIRECT) vkCmdDispatchIndirect(cb, in.b, ARGS * 4);
         if (u == VERTEX || u == FRAGMENT) {
            vkCmdBeginRendering(cb, &(VkRenderingInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {N, 1}}, .layerCount = 1});
            vkCmdDraw(cb, N, 1, 0, 0);
            vkCmdEndRendering(cb);
         }
         barrier_all(cb);
         CHECK(vkEndCommandBuffer(cb));

         VkFence f;
         CHECK(vkCreateFence(dev, &(VkFenceCreateInfo){.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO}, NULL, &f));
         const VkSubmitInfo si = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb};
         if (late) {
            CHECK(vkQueueSubmit(queue, 1, &si, f));
            /* Long enough for the kernel to take a waiting queue off the GPU, too */
            VkResult w = vkWaitForFences(dev, 1, &f, 1, r == 0 ? 60000000 : 3000000);
            if (w != VK_TIMEOUT) bad = "the fence signals before the event is set";
            for (int i = 0; i < N; i++) if (op[i]) bad = "a command runs before the event is set";
         }
         seed = hash(seed + 1);
         for (int i = 0; i < N; i++) ip[i] = hash(seed + i) | 1;
         ip[ARGS] = N, ip[ARGS + 1] = ip[ARGS + 2] = 1;
         CHECK(vkSetEvent(dev, ev));
         if (!late) CHECK(vkQueueSubmit(queue, 1, &si, f));
         VkResult w = vkWaitForFences(dev, 1, &f, 1, 5000000000ull);
         if (w == VK_TIMEOUT) bad = "the event is set, but nothing goes on";
         else CHECK(w);
         if (w) { printf("WRONG %s: %s\n", vkt_name, bad); fflush(stdout); _exit(4); }
         for (int i = 0; i < N && !bad && u != NOTHING; i++)
            if (op[i] != ip[i]) bad = op[i] == 1 ? "old data" : "wrong data";
         vkDestroyFence(dev, f, NULL);
         vkFreeCommandBuffers(dev, pool, 1, &cb);
      }
      if (bad) wrong++, printf("WRONG %s: %s\n", vkt_name, bad);
      else right++;
      if (!bad && verbose) printf("ok    %s\n", vkt_name);
      fflush(stdout);
   }
   printf("%d right, %d wrong\n", right, wrong);
   return wrong != 0;
}
