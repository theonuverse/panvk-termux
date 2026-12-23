/* Included by ir_test.c: the cases of plan D-0027b */
static void cases(void)
{
   const VkRect2D odd = {{37, 21}, {171, 203}};
   const int rgba8 = fmt_of("rgba8"), r32ui = fmt_of("r32ui"), rgba16f = fmt_of("rgba16f"), rgba8ui = fmt_of("rgba8ui");
#define ZS_ALL .zload = CLEAR, .sload = CLEAR, .zstore = ST_STORE, .sstore = ST_STORE

   /* Color formats, compression, load ops, render area */
   for (unsigned f = 0; f < ARRAY(fmts); f++) {
      add((struct test){.fmt = {f}, .load = CLEAR}, "format/%s/clear", fmts[f].name);
      add((struct test){.fmt = {f}, .load = LOAD, .ra = odd}, "format/%s/load_area", fmts[f].name);
   }
   static const char *const comps[] = {"default", "uncompressed", "linear", "fixed_rate"};
   for (int c = 1; c < 4; c++)
      for (int l = 0; l < 2; l++)
         for (int a = 0; a < 2; a++)
            for (int f = 0; f < 3; f++) {
               const int ff[] = {rgba8, rgba16f, r32ui};
               if (c == C_FIXED && f)
                  continue;
               add((struct test){.fmt = {ff[f]}, .comp = c, .load = l ? LOAD : CLEAR, .ra = a ? odd : (VkRect2D){{0, 0}, {0, 0}}},
                   "layout/%s/%s/%s%s", comps[c], fmts[ff[f]].name, l ? "load" : "clear", a ? "_area" : "");
            }

   /* 1 to 8 targets, one of them without an image */
   for (int n = 2; n <= 8; n++) {
      struct test t = {.nrt = n, .load = n & 1 ? LOAD : CLEAR, .zs = n > 4 ? ZS_D32 : ZS_NONE, .bind = n > 4 ? BIND_Z : 0, .ztest = n > 4, ZS_ALL};
      static const char *const mix[8] = {"rgba8", "rgba16f", "r32f", "rgb10a2", "r8", "r11g11b10f", "rgb565", "rgba32f"};
      for (int i = 0; i < n; i++)
         t.fmt[i] = fmt_of(mix[i]);
      add(t, "targets/%d", n);
      t.null_rts = 1u << (n / 2);
      add(t, "targets/%d_one_null", n);
   }
   add((struct test){.nrt = 8, .fmt = {fmt_of("rgba32ui"), fmt_of("rgba32ui"), fmt_of("rgba32ui"), fmt_of("rgba32ui"), fmt_of("rgba32ui"), fmt_of("rgba32ui"), fmt_of("rgba32ui"), fmt_of("rgba32ui")}, .load = LOAD},
       "targets/8_rgba32ui");
   add((struct test){.null_rts = 1, .fmt = {rgba8}, .zs = ZS_D32, .bind = BIND_Z, .ztest = 1, .load = CLEAR, ZS_ALL}, "targets/depth_only");

   /* Load and store ops of color */
   static const struct { const char *n; VkAttachmentLoadOp l; VkAttachmentStoreOp s; } ops[] = {
      {"load_dont", LOAD, ST_DONT}, {"load_none", LOAD, ST_NONE}, {"dont_store", DONT, ST_STORE}, {"none_none", NONE, ST_NONE},
      {"dont_none", DONT, ST_NONE}, {"none_dont", NONE, ST_DONT}, {"none_store", NONE, ST_STORE}, {"clear_dont", CLEAR, ST_DONT}};
   for (unsigned o = 0; o < ARRAY(ops); o++)
      for (int nw = 0; nw < 2; nw++)
         for (int c = 0; c < 2; c++) {
            if (ops[o].l == NONE && !nw)
               continue;
            add((struct test){.fmt = {rgba8}, .comp = c, .load = ops[o].l, .store = ops[o].s, .nowrite = nw, .ra = odd, .count = 1},
                "ops/%s%s/%s", ops[o].n, nw ? "_unwritten" : "", comps[c]);
         }

   /* Depth and stencil: formats, what is bound, load and store ops. The color shows whether they survive */
   static const char *const zsn[] = {"", "d16", "d32", "d24s8", "d32s8", "s8", "x8d24"};
   for (int z = 1; z < 7; z++)
      for (int b = 1; b < 4; b++)
         for (int c = 0; c < 2; c++) {
            const VkImageAspectFlags as = zs_aspects(z);
            if (((b & BIND_Z) && !(as & VK_IMAGE_ASPECT_DEPTH_BIT)) || ((b & BIND_S) && !(as & VK_IMAGE_ASPECT_STENCIL_BIT)))
               continue;
            const char *bn = b == 3 ? "both" : b == 1 ? "depth" : "stencil";
            struct test t = {.fmt = {r32ui}, .comp = c, .zs = z, .bind = b, .ztest = b & 1, .stest = b >> 1, .load = CLEAR, ZS_ALL};
            add(t, "zs/%s/%s/%s/clear_store", zsn[z], bn, comps[c]);
            t.zload = t.sload = LOAD;
            t.ra = odd;
            add(t, "zs/%s/%s/%s/load_store_area", zsn[z], bn, comps[c]);
            t.zload = t.sload = CLEAR;
            t.zstore = t.sstore = ST_DONT;
            add(t, "zs/%s/%s/%s/clear_dont_area", zsn[z], bn, comps[c]);
            t.zload = t.sload = LOAD;
            t.zstore = t.sstore = ST_NONE;
            add(t, "zs/%s/%s/%s/load_none_area", zsn[z], bn, comps[c]);
            /* Not touched at all */
            t.ztest = t.stest = 0;
            t.zload = t.sload = NONE;
            add(t, "zs/%s/%s/%s/none_none_unused_area", zsn[z], bn, comps[c]);
            t.zload = t.sload = DONT;
            add(t, "zs/%s/%s/%s/dont_none_unused_area", zsn[z], bn, comps[c]);
         }
   add((struct test){.fmt = {r32ui}, .zs = ZS_D24S8, .bind = 3, .ztest = 1, .stest = 1, .load = CLEAR, .zload = CLEAR, .sload = LOAD, .zstore = ST_DONT, .sstore = ST_STORE}, "zs/d24s8/mixed_a");
   add((struct test){.fmt = {r32ui}, .zs = ZS_D32S8, .bind = 3, .ztest = 1, .stest = 1, .load = CLEAR, .zload = LOAD, .sload = CLEAR, .zstore = ST_STORE, .sstore = ST_DONT}, "zs/d32s8/mixed_b");

   /* Multisampling: stored, resolved, both; depth resolve */
   for (int s = 2; s <= 16; s *= 2) {
      struct test t = {.fmt = {rgba8}, .samples = s, .load = CLEAR, .size = s > 4 ? 128 : 256};
      const VkRect2D a = s > 4 ? (VkRect2D){{13, 9}, {101, 83}} : odd;
      add(t, "msaa/%dx/store", s);
      t.fmt[0] = rgba8ui;
      t.load = LOAD;
      add(t, "msaa/%dx/load_store_uint", s);
      t.fmt[0] = rgba8;
      for (int l = 0; l < 2; l++)
         for (int m = 0; m < 2; m++)
            for (int r = 0; r < 2; r++) {
               t.load = l ? LOAD : CLEAR;
               t.resolve = m ? VK_RESOLVE_MODE_AVERAGE_BIT : VK_RESOLVE_MODE_SAMPLE_ZERO_BIT;
               t.ra = r ? a : (VkRect2D){{0, 0}, {t.size, t.size}};
               t.store = ST_DONT;
               add(t, "msaa/%dx/%s_resolve_%s%s", s, l ? "load" : "clear", m ? "average" : "zero", r ? "_area" : "");
               t.store = ST_STORE;
               add(t, "msaa/%dx/%s_store_resolve_%s%s", s, l ? "load" : "clear", m ? "average" : "zero", r ? "_area" : "");
            }
      for (int z = ZS_D16; z <= ZS_D32S8; z++) {
         struct test d = {.fmt = {r32ui}, .samples = s, .load = CLEAR, .size = s > 4 ? 128 : 256, .zs = z, .bind = z < ZS_D24S8 ? 1 : 3, .ztest = 1, .stest = z >= ZS_D24S8, ZS_ALL};
         add(d, "msaa/%dx/%s/store", s, zsn[z]);
         d.zstore = d.sstore = ST_DONT;
         d.zresolve = z & 1 ? VK_RESOLVE_MODE_MAX_BIT : VK_RESOLVE_MODE_MIN_BIT;
         add(d, "msaa/%dx/%s/resolve", s, zsn[z]);
         d.zload = d.sload = LOAD;
         d.zresolve = VK_RESOLVE_MODE_SAMPLE_ZERO_BIT;
         add(d, "msaa/%dx/%s/load_resolve_zero", s, zsn[z]);
      }
      add((struct test){.fmt = {r32ui}, .samples = s, .size = 128, .load = CLEAR, .zs = ZS_D24S8, .bind = 3, .ztest = 1, .stest = 1, .oq = 1, ZS_ALL}, "msaa/%dx/occlusion", s);
      /* Several samples into an image with one */
      for (int l = 0; l < 2; l++)
         for (int r = 0; r < 2; r++) {
            struct test m = {.fmt = {rgba8}, .ms2ss = s, .size = t.size, .load = l ? LOAD : CLEAR, .resolve = VK_RESOLVE_MODE_AVERAGE_BIT, .ra = r ? a : (VkRect2D){{0, 0}, {0, 0}}};
            add(m, "ms2ss/%dx/%s%s", s, l ? "load" : "clear", r ? "_area" : "");
            m.zs = ZS_D32S8;
            m.bind = 3;
            m.ztest = m.stest = 1;
            m.zload = m.sload = l ? LOAD : CLEAR;
            m.zresolve = VK_RESOLVE_MODE_SAMPLE_ZERO_BIT;
            add(m, "ms2ss/%dx/%s%s_zs", s, l ? "load" : "clear", r ? "_area" : "");
            /* One of the two aspects, the other one must stay as it is */
            for (int c = 0; c < 2; c++) {
               m.comp = c;
               m.bind = BIND_Z; m.stest = 0; m.ztest = 1;
               add(m, "ms2ss/%dx/%s%s_depth_only/%s", s, l ? "load" : "clear", r ? "_area" : "", comps[c]);
               m.bind = BIND_S; m.stest = 1; m.ztest = 0;
               add(m, "ms2ss/%dx/%s%s_stencil_only/%s", s, l ? "load" : "clear", r ? "_area" : "", comps[c]);
            }
         }
   }

   /* Layers, multiview, 3D */
   static const int lays[] = {2, 7, 8, 9, 17, 40};
   for (unsigned i = 0; i < ARRAY(lays); i++)
      for (int l = 0; l < 2; l++) {
         struct test t = {.fmt = {rgba8}, .layers = lays[i], .size = lays[i] > 9 ? 64 : 128, .load = l ? LOAD : CLEAR, .zs = ZS_D32, .bind = 1, .ztest = 1, ZS_ALL};
         t.zload = t.load;
         add(t, "layers/%d/%s", lays[i], l ? "load" : "clear");
         t.zs = 0;
         t.bind = t.ztest = 0;
         t.dim3 = 1;
         add(t, "3d/%d/%s", lays[i], l ? "load" : "clear");
      }
   add((struct test){.fmt = {rgba8}, .layers = 9, .samples = 4, .size = 64, .load = CLEAR, .store = ST_DONT, .resolve = VK_RESOLVE_MODE_AVERAGE_BIT}, "layers/9/msaa_resolve");
   static const uint32_t vms[] = {1, 3, 5, 0xa2, 0xff, 0x8181};
   for (unsigned i = 0; i < ARRAY(vms); i++)
      for (int l = 0; l < 2; l++) {
         struct test t = {.fmt = {rgba8}, .views = vms[i], .layers = vms[i] > 255 ? 16 : 8, .size = 128, .load = l ? LOAD : CLEAR, .zs = ZS_D32, .bind = 1, .ztest = 1, ZS_ALL};
         t.zload = t.load;
         add(t, "multiview/%x/%s", vms[i], l ? "load" : "clear");
      }

   /* Blending and order */
   for (unsigned f = 0; f < ARRAY(fmts); f++) {
      if (!(fmts[f].flags & BLEND))
         continue;
      add((struct test){.fmt = {f}, .load = CLEAR, .blend = B_ADD}, "blend/%s/add", fmts[f].name);
      add((struct test){.fmt = {f}, .load = LOAD, .blend = B_MIX}, "blend/%s/mix", fmts[f].name);
   }
   add((struct test){.fmt = {rgba8}, .samples = 4, .load = CLEAR, .blend = B_ADD}, "blend/rgba8/add_4x");
   for (int l = 0; l < 2; l++) {
      struct test t = {.fmt = {r32ui}, .tile = 1, .load = l ? LOAD : CLEAR};
      add(t, "tile_image/%s", l ? "load" : "clear");
      t.ra = odd;
      add(t, "tile_image/%s_area", l ? "load" : "clear");
      t = (struct test){.nrt = 2, .fmt = {r32ui, fmt_of("rgba32ui")}, .input = 1, .load = l ? LOAD : CLEAR, .zs = ZS_D32, .bind = 1, .ztest = 1, ZS_ALL};
      t.zload = t.load;
      add(t, "input/%s", l ? "load" : "clear");
      t.zstore = ST_DONT;
      t.ra = odd;
      add(t, "input/%s_dont_area", l ? "load" : "clear");
   }

   /* What the fragment shader does */
   for (int z = 0; z < 2; z++) {
      struct test t = {.fmt = {r32ui}, .load = CLEAR, .zs = z ? ZS_D24S8 : 0, .bind = z ? 3 : 0, .ztest = z, .stest = z, ZS_ALL};
      const char *n = z ? "_zs" : "";
      t.oq = 1; add(t, "shader/occlusion%s", n); t.oq = 0;
      t.count = 1; add(t, "shader/count%s", n); t.count = 0;
      t.discard = 1; add(t, "shader/discard%s", n);
      t.oq = 1; t.count = 1; add(t, "shader/discard_count_occlusion%s", n); t.count = t.oq = t.discard = 0;
      if (z) {
         t.fsdepth = 1; add(t, "shader/depth");
         t.discard = t.oq = 1; add(t, "shader/depth_discard_occlusion"); t.fsdepth = t.discard = t.oq = 0;
      }
      t.gs = 1; add(t, "geometry/plain%s", n);
      t.oq = t.count = 1; add(t, "geometry/count_occlusion%s", n); t.gs = t.oq = t.count = 0;
      t.xfb = 1; add(t, "xfb/plain%s", n); t.xfb = 0;
      t.viewports = 1; add(t, "viewports/overlap%s", n);
      t.viewports = 2; add(t, "viewports/apart%s", n);
      t.gs = 0; t.viewports = 0;

      /* How it is recorded and submitted */
      t.secondary = 1; add(t, "commands/secondary%s", n);
      t.simul = 1; t.load = LOAD; add(t, "commands/secondary_simultaneous%s", n);
      t.secondary = 0; add(t, "commands/simultaneous%s", n); t.simul = 0;
      t.suspend = 1; add(t, "commands/suspend_load%s", n);
      t.load = CLEAR; add(t, "commands/suspend_clear%s", n);
      t.secondary = 1; add(t, "commands/suspend_secondary%s", n);
      t.suspend = t.secondary = 0;
      t.frames = 3; add(t, "commands/three_frames%s", n);
      t.queues = 1; add(t, "commands/two_queues%s", n);
      t.simul = 1; t.load = LOAD; add(t, "commands/two_queues_simultaneous%s", n);
   }
   add((struct test){.fmt = {r32ui}, .load = LOAD, .tile = 1, .simul = 1}, "commands/simultaneous_order");
   add((struct test){.fmt = {rgba8}, .load = LOAD, .layers = 9, .size = 128, .simul = 1, .frames = 2}, "commands/simultaneous_layers");
   add((struct test){.fmt = {r32ui}, .load = LOAD, .tile = 1, .suspend = 1}, "commands/suspend_order");
   add((struct test){.fmt = {rgba8}, .samples = 4, .load = CLEAR, .store = ST_DONT, .resolve = VK_RESOLVE_MODE_AVERAGE_BIT, .suspend = 1}, "commands/suspend_resolve");
}
