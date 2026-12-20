/* Shared by the DirectX cube tests: geometry, matrices (row vectors, as in
 * Direct3D), timing. */
#pragma once

#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

#define CUBE_W 640
#define CUBE_H 480

struct cube_vertex {
   float pos[3];
   float color[4];
};

static const struct cube_vertex cube_vertices[8] = {
   {{-1, -1, -1}, {0, 0, 0, 1}}, {{1, -1, -1}, {1, 0, 0, 1}},
   {{-1, 1, -1}, {0, 1, 0, 1}},  {{1, 1, -1}, {1, 1, 0, 1}},
   {{-1, -1, 1}, {0, 0, 1, 1}},  {{1, -1, 1}, {1, 0, 1, 1}},
   {{-1, 1, 1}, {0, 1, 1, 1}},   {{1, 1, 1}, {1, 1, 1, 1}},
};

static const uint16_t cube_indices[36] = {
   0, 2, 1, 1, 2, 3, /* -z */
   4, 5, 6, 5, 7, 6, /* +z */
   0, 1, 4, 1, 5, 4, /* -y */
   2, 6, 3, 3, 6, 7, /* +y */
   0, 4, 2, 2, 4, 6, /* -x */
   1, 3, 5, 3, 7, 5, /* +x */
};

/* D3DCOLOR (A8R8G8B8) of a vertex, for the fixed-function APIs. */
static inline uint32_t cube_argb(const struct cube_vertex *v)
{
   return 0xff000000u | (uint32_t)(v->color[0] * 255) << 16 |
          (uint32_t)(v->color[1] * 255) << 8 | (uint32_t)(v->color[2] * 255);
}

typedef struct { float m[4][4]; } cube_mat;

static inline cube_mat cube_mul(cube_mat a, cube_mat b)
{
   cube_mat r;
   for (int i = 0; i < 4; i++)
      for (int j = 0; j < 4; j++) {
         float s = 0;
         for (int k = 0; k < 4; k++)
            s += a.m[i][k] * b.m[k][j];
         r.m[i][j] = s;
      }
   return r;
}

static inline cube_mat cube_identity(void)
{
   cube_mat r = {{{1, 0, 0, 0}, {0, 1, 0, 0}, {0, 0, 1, 0}, {0, 0, 0, 1}}};
   return r;
}

/* World: spin around y and x. */
static inline cube_mat cube_world(float t)
{
   float cy = cosf(t), sy = sinf(t), cx = cosf(t * 0.7f), sx = sinf(t * 0.7f);
   cube_mat ry = {{{cy, 0, -sy, 0}, {0, 1, 0, 0}, {sy, 0, cy, 0}, {0, 0, 0, 1}}};
   cube_mat rx = {{{1, 0, 0, 0}, {0, cx, sx, 0}, {0, -sx, cx, 0}, {0, 0, 0, 1}}};
   return cube_mul(ry, rx);
}

/* View: the camera at the origin looking down +z, the cube 5 units away. */
static inline cube_mat cube_view(void)
{
   cube_mat r = cube_identity();
   r.m[3][2] = 5.0f;
   return r;
}

/* Left-handed perspective, depth 0..1. */
static inline cube_mat cube_proj(float aspect)
{
   const float zn = 0.1f, zf = 100.0f, ys = 1.0f / tanf(0.5f * 1.0f), xs = ys / aspect;
   cube_mat r = {{{xs, 0, 0, 0}, {0, ys, 0, 0}, {0, 0, zf / (zf - zn), 1},
                  {0, 0, -zn * zf / (zf - zn), 0}}};
   return r;
}

static inline cube_mat cube_mvp(float t)
{
   return cube_mul(cube_mul(cube_world(t), cube_view()),
                   cube_proj((float)CUBE_W / CUBE_H));
}

/* Vsync is off unless DXCUBE_VSYNC=1. */
static inline int cube_vsync(void)
{
   const char *e = getenv("DXCUBE_VSYNC");
   return e && atoi(e) != 0;
}

static inline double cube_now(void)
{
   struct timespec ts;
   clock_gettime(CLOCK_MONOTONIC, &ts);
   return ts.tv_sec + ts.tv_nsec * 1e-9;
}

/* Counts frames; prints the rate every 2 s. Returns 0 when the run time
 * (seconds, 0 = until the window closes) is over. */
struct cube_clock {
   double start, last;
   unsigned frames, total;
   double limit;
   const char *name;
};

static inline void cube_clock_init(struct cube_clock *c, const char *name, int argc,
                                   char **argv)
{
   c->start = c->last = cube_now();
   c->frames = c->total = 0;
   c->limit = argc > 1 ? atof(argv[1]) : 0;
   c->name = name;
}

static inline int cube_clock_tick(struct cube_clock *c)
{
   double now = cube_now();
   c->frames++;
   c->total++;
   if (now - c->last >= 2.0) {
      printf("%s: %.1f fps\n", c->name, c->frames / (now - c->last));
      fflush(stdout);
      c->frames = 0;
      c->last = now;
   }
   return !(c->limit > 0 && now - c->start >= c->limit);
}

static inline float cube_time(const struct cube_clock *c)
{
   return (float)(cube_now() - c->start);
}

/* HLSL for the shader-based APIs (D3D10, D3D11, D3D12). */
static const char cube_hlsl[] =
   "cbuffer C : register(b0) { row_major float4x4 mvp; };\n"
   "struct VI { float3 pos : POSITION; float4 col : COLOR; };\n"
   "struct VO { float4 pos : SV_Position; float4 col : COLOR; };\n"
   "VO vs(VI i) { VO o; o.pos = mul(float4(i.pos, 1.0), mvp); o.col = i.col; return o; }\n"
   "float4 ps(VO i) : SV_Target { return i.col; }\n";
