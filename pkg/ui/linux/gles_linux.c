// Direct-dlopen EGL 1.5 + GLES 3.0 renderer for ui on Linux (pkg/ui/linux/gles_linux.c):
// zero GL/Vulkan header or link-time dependencies, instanced vertex attributes (zero SSBOs,
// zero GLES 3.1), GL_RGBA32F clip-rect texture, exact sRGB linear-light blending (with RGBA16F
// lin2srgb fallback), headless surfaceless/device EGL (NVIDIA + Mesa llvmpipe), lazy Wayland
// boot support, and blur VRAM trim (eglTerminate + static wl_shm snapshot + lossless image restore).
#define _POSIX_C_SOURCE 200809L
#include "ui_linux.h"
#include "../ui_ime.h"
#include "../ui_clips.h"

#if UI_LINUX_HAS_GLES
#include <dlfcn.h>
#include <math.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "gles_shaders.h"

extern void blood_linux_measure_note_face(const UiText *t, uint32_t face, const uint8_t *spec, uint64_t spec_len, uint32_t weight, bool registered);
extern void blood_linux_measure_forget_text(const UiText *t);

extern bool blood_linux_write_png(const char *path, const uint8_t *rgba, uint32_t w, uint32_t h);
extern bool blood_linux_strokes_direct_banded(const StrokeInst *strokes, uint32_t sn, uint64_t stroke_count, uint32_t cap, uint32_t fb_cn, uint32_t *out_base, uint32_t *out_base_max_band, uint32_t base_mask[UI_BAND_MASK_WORDS], uint32_t *out_ov_max_band, uint32_t ov_mask[UI_BAND_MASK_WORDS]);
extern uint32_t blood_linux_shape_layer_glyphs(UiText *text, const TextRun *runs, uint32_t run_count, const uint8_t *text_bytes, uint64_t text_len, bool overlay, GlyphInst *glyphs, uint32_t start, uint32_t glyph_cap, ClipRect *clips, uint32_t *cn, uint32_t clip_cap, uint32_t fb_cn, uint32_t max_band, const uint32_t g_mask[UI_BAND_MASK_WORDS], uint32_t *g_first, uint32_t *g_count);

static pthread_mutex_t g_api_mu = PTHREAD_MUTEX_INITIALIZER;
static GlesApi         g_api = { 0 };
#include "gles_prog_cache.h"

static void *gl_sym(const char *name) {
    void *p = dlsym(g_api.gl_so, name);
    if (!p && g_api.getProcAddress) p = g_api.getProcAddress(name);
    return p;
}

static bool load_gles_api(void) {
    pthread_mutex_lock(&g_api_mu);
    if (g_api.loaded) { pthread_mutex_unlock(&g_api_mu); return true; }
    void *egl = dlopen("libEGL.so.1", RTLD_LAZY | RTLD_LOCAL);
    void *gl = dlopen("libGLESv2.so.2", RTLD_LAZY | RTLD_LOCAL);
    if (!egl || !gl) {
        fprintf(stderr, "ui gles: dlopen failed (%s)\n", dlerror());
        if (egl) dlclose(egl);
        if (gl) dlclose(gl);
        pthread_mutex_unlock(&g_api_mu); return false;
    }
    g_api.egl_so = egl; g_api.gl_so = gl;
    g_api.wl_egl_so = dlopen("libwayland-egl.so.1", RTLD_LAZY | RTLD_LOCAL);
    #define LOAD_EGL(field, sym) g_api.field = dlsym(egl, sym)
    LOAD_EGL(getDisplay, "eglGetDisplay"); LOAD_EGL(getPlatformDisplay, "eglGetPlatformDisplay");
    LOAD_EGL(initialize, "eglInitialize"); LOAD_EGL(terminate, "eglTerminate");
    LOAD_EGL(bindAPI, "eglBindAPI"); LOAD_EGL(chooseConfig, "eglChooseConfig");
    LOAD_EGL(createContext, "eglCreateContext"); LOAD_EGL(destroyContext, "eglDestroyContext");
    LOAD_EGL(createWindowSurface, "eglCreateWindowSurface"); LOAD_EGL(createPbufferSurface, "eglCreatePbufferSurface");
    LOAD_EGL(destroySurface, "eglDestroySurface"); LOAD_EGL(makeCurrent, "eglMakeCurrent");
    LOAD_EGL(swapBuffers, "eglSwapBuffers"); LOAD_EGL(swapInterval, "eglSwapInterval");
    LOAD_EGL(surfaceAttrib, "eglSurfaceAttrib"); LOAD_EGL(querySurface, "eglQuerySurface");
    LOAD_EGL(queryString, "eglQueryString"); LOAD_EGL(getProcAddress, "eglGetProcAddress");
    #undef LOAD_EGL
    if (g_api.getProcAddress) {
        g_api.getPlatformDisplayEXT = (EGLDisplay (*)(EGLenum, void *, const EGLint *))g_api.getProcAddress("eglGetPlatformDisplayEXT");
        g_api.queryDevicesEXT = (EGLBoolean (*)(EGLint, EGLDeviceEXT *, EGLint *))g_api.getProcAddress("eglQueryDevicesEXT");
        g_api.queryDeviceStringEXT = (const char *(*)(EGLDeviceEXT, EGLint))g_api.getProcAddress("eglQueryDeviceStringEXT");
    }
    if (g_api.wl_egl_so) {
        g_api.wl_egl_window_create = dlsym(g_api.wl_egl_so, "wl_egl_window_create");
        g_api.wl_egl_window_destroy = dlsym(g_api.wl_egl_so, "wl_egl_window_destroy");
        g_api.wl_egl_window_resize = dlsym(g_api.wl_egl_so, "wl_egl_window_resize");
    }
    #define LG(n) g_api.n = gl_sym(#n)
    LG(glEnable); LG(glDisable); LG(glBlendEquation); LG(glBlendFunc); LG(glViewport); LG(glClearColor); LG(glClear); LG(glFinish);
    LG(glGetIntegerv); LG(glPixelStorei); LG(glReadPixels); LG(glGenTextures); LG(glDeleteTextures); LG(glActiveTexture); LG(glBindTexture);
    LG(glTexParameteri); LG(glTexImage2D); LG(glTexSubImage2D); LG(glGenBuffers); LG(glDeleteBuffers); LG(glBindBuffer); LG(glBufferData); LG(glBufferSubData);
    LG(glGenVertexArrays); LG(glDeleteVertexArrays); LG(glBindVertexArray); LG(glEnableVertexAttribArray); LG(glVertexAttribPointer);
    LG(glVertexAttribIPointer); LG(glVertexAttribDivisor); LG(glDrawArraysInstanced); LG(glDrawArrays); LG(glGenFramebuffers);
    LG(glDeleteFramebuffers); LG(glBindFramebuffer); LG(glFramebufferTexture2D);
    LG(glGenRenderbuffers); LG(glDeleteRenderbuffers); LG(glBindRenderbuffer); LG(glRenderbufferStorage); LG(glFramebufferRenderbuffer);
    LG(glGetFramebufferAttachmentParameteriv); LG(glBlitFramebuffer); LG(glCheckFramebufferStatus); LG(glCreateShader);
    LG(glShaderSource); LG(glCompileShader); LG(glGetShaderiv); LG(glGetShaderInfoLog); LG(glDeleteShader); LG(glCreateProgram);
    LG(glAttachShader); LG(glLinkProgram); LG(glGetProgramiv); LG(glGetProgramInfoLog); LG(glDeleteProgram); LG(glUseProgram);
    LG(glProgramParameteri); LG(glGetProgramBinary); LG(glProgramBinary); LG(glReleaseShaderCompiler);
    LG(glGetUniformLocation); LG(glUniform1i); LG(glUniform1f); LG(glUniform1ui); LG(glUniform2f); LG(glGetString);
    #undef LG
    bool ok = g_api.initialize && g_api.terminate && g_api.bindAPI && g_api.chooseConfig && g_api.createContext && g_api.destroyContext &&
              g_api.createWindowSurface && g_api.destroySurface && g_api.makeCurrent && g_api.swapBuffers && g_api.glDrawArraysInstanced &&
              g_api.glVertexAttribIPointer && g_api.glVertexAttribDivisor && g_api.glGenVertexArrays && g_api.glGenFramebuffers &&
              g_api.glTexSubImage2D && g_api.glCreateProgram && g_api.glGetUniformLocation;
    if (!ok) { fprintf(stderr, "ui gles: missing required EGL/GLES3 symbols\n"); pthread_mutex_unlock(&g_api_mu); return false; }
    g_api.loaded = true; pthread_mutex_unlock(&g_api_mu); return true;
}

// ---- Sizing (tight initial staging buffers, growing on demand) ----
#define INITIAL_QUADS       1024u
#define INITIAL_TRIS        1024u
#define INITIAL_STROKES     1024u
#define INITIAL_GLYPHS      8192u
#define INITIAL_CLIPS       2048u
#define INITIAL_IMAGE_INSTS 256u
#define MAX_CLIPS_CAP       UI_CLIP_CAP
#define MAX_IMAGES          UI_MAX_IMAGES
#define CLIP_TEX_W          512u  // 256 ClipRects per row, 2 RGBA32F texels each
#define MAX_IMAGE_SAVE_BYTES (16uLL * 1024uLL * 1024uLL)

typedef struct {
    GLuint   prog;
    GLint    u_vp;
    GLint    u_target_px;
    GLint    u_scale;
    GLint    u_clip_count;
    GLint    u_clips;
    GLint    u_tex;
} GlesProg;

#define UI_THUMB_TILE_W 480u
#define UI_THUMB_TILE_H 270u
#define UI_THUMB_ATLAS_COLS 4u
#define UI_THUMB_ATLAS_ROWS 4u
#define UI_THUMB_ATLAS_W 1920u
#define UI_THUMB_ATLAS_H 1080u
#define UI_THUMB_ATLAS_SLOTS 16u
#define UI_THUMB_ATLAS_PAGES 8u
typedef struct { GLuint tex; uint16_t used_mask; } ThumbAtlasPage;
typedef struct {
    GLuint   tex;
    uint32_t w, h;
    int8_t   atlas_page; // -1 for standalone GL_TEXTURE_2D
    uint8_t  atlas_slot;
    uint8_t *saved_rgba; // Populated only across eglTerminate suspend.
    uint32_t saved_w, saved_h;
} ImageSlot;

struct UiGpu {
    UiSurface   surf_desc;
    bool        headless;
    bool        transparent;
    bool        theme_light;
    bool        active;       // EGL/GLES3 currently initialized
    bool        srgb_target;  // hardware sRGB write active on active target
    bool        use_srgb_fbo; // draw to GL_SRGB8_ALPHA8 FBO + glBlitFramebuffer when FB0 reports GL_LINEAR
    bool        use_lin_fbo;  // fallback: draw to RGBA16F and blit with lin2srgb()
    bool        has_srgb_ctrl;
    bool        buffer_preserved;
    bool        suspend_snapshot_pending;
    uint8_t    *pending_shm_px;
    uint32_t    pending_shm_w, pending_shm_h, pending_shm_stride;
    uint32_t    frames_presented;

    EGLDisplay  dpy;
    EGLConfig   cfg;
    EGLContext  ctx;
    EGLSurface  egl_surf;
    void       *wl_egl_win;

    GlesProg    quad_p, vib_p, glyph_p, color_glyph_p, stroke_p, image_p, tri_p;
    GLuint      blit_prog;
    GLint       blit_u_src;

    GLuint      vao_quad, vao_glyph, vao_stroke, vao_image, vao_tri, vao_blit;
    GLuint      vbo_quad, vbo_glyph, vbo_stroke, vbo_image, vbo_tri;
    GLuint      atlas_tex;
    GLuint      color_atlas_tex;
    GLuint      clip_tex;
    uint32_t    clip_tex_rows;
    bool        atlas_dirty_full;
    bool        color_atlas_dirty_full;

    GLuint      fbo, fbo_rbo, fbo_tex, save_fbo; // RBO for sRGB blit saves 22 MiB on NVIDIA.
    uint32_t    fbo_w, fbo_h;
    ThumbAtlasPage thumb_pages[UI_THUMB_ATLAS_PAGES];

    ImageSlot   images[MAX_IMAGES + UI_MAX_EXTERNAL];

    uint32_t    max_dim;
    uint32_t    width_pt, height_pt;
    uint32_t    target_px_w, target_px_h; // 0 = derive roundf(pt * scale)
    uint32_t    px_w, px_h;
    float       scale;
    uint32_t    frame_ix;
    uint32_t    icon_run_prefix;

    UiText     *text;
    QuadInst   *quads;
    TriInst    *tris;
    GlyphInst  *glyphs;
    ClipRect   *clips;
    StrokeInst *strokes;
    ImageInst  *imgs;
    uint32_t    quad_cap, tri_cap, glyph_cap, clip_cap, stroke_cap, image_cap;
    uint32_t    prev_clip_count;
};
#include "gles_thumb_atlas.h"

static uint64_t now_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000uLL + (uint64_t)ts.tv_nsec;
}

static float srgb_to_lin(uint8_t c) {
    float s = (float)c / 255.0f;
    return s <= 0.04045f ? s / 12.92f : powf((s + 0.055f) / 1.055f, 2.4f);
}

static uint8_t lin_to_srgb_u8(float c) {
    if (!(c > 0.0f)) return 0u;
    if (c >= 1.0f) return 255u;
    float s = c <= 0.0031308f ? c * 12.92f : 1.055f * powf(c, 1.0f / 2.4f) - 0.055f;
    if (!(s > 0.0f)) return 0u;
    if (s >= 1.0f) return 255u;
    return (uint8_t)roundf(s * 255.0f);
}

static bool has_ext(const char *exts, const char *want) {
    if (!exts || !want) return false;
    size_t wl = strlen(want);
    const char *p = exts;
    while ((p = strstr(p, want)) != NULL) {
        bool left_ok = (p == exts || p[-1] == ' ');
        bool right_ok = (p[wl] == '\0' || p[wl] == ' ');
        if (left_ok && right_ok) return true;
        p += wl;
    }
    return false;
}

static uint32_t image_index(uint32_t id) {
    uint32_t slot = id & ~UI_IMAGE_EXTERNAL;
    if ((id & UI_IMAGE_EXTERNAL) && slot && slot <= UI_MAX_EXTERNAL) return MAX_IMAGES + slot - 1u;
    return id && id <= MAX_IMAGES ? id - 1u : UINT32_MAX;
}

#ifndef GL_TEXTURE_SWIZZLE_R
#define GL_TEXTURE_SWIZZLE_R 0x8E42
#define GL_TEXTURE_SWIZZLE_B 0x8E44
#endif
#ifndef GL_RED
#define GL_RED 0x1903
#endif
#ifndef GL_BLUE
#define GL_BLUE 0x1905
#endif

static uint32_t resolve_target_px(uint32_t pt, float scale, uint32_t explicit_px, uint32_t max_dim) {
    if (explicit_px > 0u) return explicit_px > max_dim ? max_dim : explicit_px;
    float f = roundf((float)pt * scale);
    return !(f >= 1.0f) ? 1u : (f > (float)max_dim ? max_dim : (uint32_t)f);
}

static float resolve_viewport_pt(uint32_t pt, float scale, uint32_t explicit_px, float actual_px) {
    if (explicit_px > 0u && isfinite(scale) && scale > 0.0f && actual_px > 0.0f) {
        return actual_px / scale;
    }
    return (float)pt;
}

static void compute_px_dims(const UiGpu *g, uint32_t *out_w, uint32_t *out_h) {
    uint32_t lim = g->max_dim ? g->max_dim : UI_MAX_IMAGE_DIM;
    *out_w = resolve_target_px(g->width_pt, g->scale, g->target_px_w, lim);
    *out_h = resolve_target_px(g->height_pt, g->scale, g->target_px_h, lim);
}

static GLuint compile_shader(GLenum type, const char *a, const char *b) {
    GLuint s = g_api.glCreateShader(type);
    const GLchar *srcs[2] = { a, b ? b : "" };
    GLint count = b ? 2 : 1;
    g_api.glShaderSource(s, count, srcs, NULL);
    g_api.glCompileShader(s);
    GLint ok = 0;
    g_api.glGetShaderiv(s, GL_COMPILE_STATUS, &ok);
    if (!ok) {
        char log[1024];
        GLsizei len = 0;
        g_api.glGetShaderInfoLog(s, (GLsizei)sizeof(log), &len, log);
        fprintf(stderr, "ui gles: shader compile failed (type=0x%x): %.*s\n", type, (int)len, log);
        g_api.glDeleteShader(s);
        return 0u;
    }
    return s;
}

static GLuint link_program(const char *vs_src, const char *fs_pre, const char *fs_body, bool retrievable) {
    GLuint vs = compile_shader(GL_VERTEX_SHADER, vs_src, NULL);
    GLuint fs = compile_shader(GL_FRAGMENT_SHADER, fs_pre, fs_body);
    if (!vs || !fs) {
        if (vs) g_api.glDeleteShader(vs);
        if (fs) g_api.glDeleteShader(fs);
        return 0u;
    }
    GLuint p = g_api.glCreateProgram();
    if (retrievable && g_api.glProgramParameteri) {
        g_api.glProgramParameteri(p, GL_PROGRAM_BINARY_RETRIEVABLE_HINT, 1);
    }
    g_api.glAttachShader(p, vs);
    g_api.glAttachShader(p, fs);
    g_api.glLinkProgram(p);
    g_api.glDeleteShader(vs);
    g_api.glDeleteShader(fs);
    GLint ok = 0;
    g_api.glGetProgramiv(p, GL_LINK_STATUS, &ok);
    if (!ok) {
        char log[1024];
        GLsizei len = 0;
        g_api.glGetProgramInfoLog(p, (GLsizei)sizeof(log), &len, log);
        fprintf(stderr, "ui gles: program link failed: %.*s\n", (int)len, log);
        g_api.glDeleteProgram(p);
        return 0u;
    }
    return p;
}

static bool init_prog(GlesProg *out, GlesProgCache *cache, const char *vs, const char *fs_body, const char *tex_uni) {
    uint64_t sh = sgpc_src_hash(vs, UI_GLES_COMMON_DECLS, fs_body);
    out->prog = cache ? sgpc_try_load_prog(cache, sh) : 0u;
    if (!out->prog) {
        out->prog = link_program(vs, UI_GLES_COMMON_DECLS, fs_body, cache != NULL);
        if (out->prog && cache) sgpc_put(cache, sh, out->prog);
    }
    if (!out->prog) return false;
    out->u_vp = g_api.glGetUniformLocation(out->prog, "u_viewport_pt");
    out->u_target_px = g_api.glGetUniformLocation(out->prog, "u_target_px");
    out->u_scale = g_api.glGetUniformLocation(out->prog, "u_scale");
    out->u_clip_count = g_api.glGetUniformLocation(out->prog, "u_clip_count");
    out->u_clips = g_api.glGetUniformLocation(out->prog, "u_clips");
    out->u_tex = tex_uni ? g_api.glGetUniformLocation(out->prog, tex_uni) : -1;
    g_api.glUseProgram(out->prog);
    if (out->u_clips >= 0) g_api.glUniform1i(out->u_clips, 0);
    if (out->u_tex >= 0) g_api.glUniform1i(out->u_tex, 1);
    return true;
}

static bool ensure_blit_prog(UiGpu *g) {
    if (g->blit_prog) return true;
    g->blit_prog = link_program(UI_GLES_BLIT_VS, UI_GLES_BLIT_FS, NULL, false);
    if (!g->blit_prog) return false;
    g->blit_u_src = g_api.glGetUniformLocation(g->blit_prog, "u_src");
    g_api.glUseProgram(g->blit_prog);
    if (g->blit_u_src >= 0) g_api.glUniform1i(g->blit_u_src, 0);
    return true;
}

static bool ensure_fbo(UiGpu *g, uint32_t w, uint32_t h) {
    if (g->fbo && (g->fbo_rbo || g->fbo_tex) && g->fbo_w == w && g->fbo_h == h) return true;
    if (g->fbo_rbo) { g_api.glDeleteRenderbuffers(1, &g->fbo_rbo); g->fbo_rbo = 0u; }
    if (g->fbo_tex) { g_api.glDeleteTextures(1, &g->fbo_tex); g->fbo_tex = 0u; }
    if (g->fbo) { g_api.glDeleteFramebuffers(1, &g->fbo); g->fbo = 0u; }
    g_api.glGenFramebuffers(1, &g->fbo); g_api.glBindFramebuffer(GL_FRAMEBUFFER, g->fbo);
    GLenum st = 0u;
    if (g->use_srgb_fbo && !g->headless) {
        g_api.glGenRenderbuffers(1, &g->fbo_rbo); g_api.glBindRenderbuffer(GL_RENDERBUFFER, g->fbo_rbo);
        g_api.glRenderbufferStorage(GL_RENDERBUFFER, GL_SRGB8_ALPHA8, (GLsizei)w, (GLsizei)h);
        g_api.glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_RENDERBUFFER, g->fbo_rbo);
        if (g_api.glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE) { g->fbo_w = w; g->fbo_h = h; return true; }
        g_api.glDeleteRenderbuffers(1, &g->fbo_rbo); g->fbo_rbo = 0u;
        g->use_srgb_fbo = false; g->use_lin_fbo = true;
    }
    g_api.glGenTextures(1, &g->fbo_tex); g_api.glBindTexture(GL_TEXTURE_2D, g->fbo_tex);
    g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST); g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
    g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE); g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    g_api.glTexImage2D(GL_TEXTURE_2D, 0, g->use_lin_fbo ? GL_RGBA16F : GL_SRGB8_ALPHA8, (GLsizei)w, (GLsizei)h, 0, GL_RGBA, g->use_lin_fbo ? GL_HALF_FLOAT : GL_UNSIGNED_BYTE, NULL);
    g_api.glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, g->fbo_tex, 0);
    st = g_api.glCheckFramebufferStatus(GL_FRAMEBUFFER);
    if (st != GL_FRAMEBUFFER_COMPLETE) {
        fprintf(stderr, "ui gles: FBO incomplete (0x%x)\n", st);
        g_api.glDeleteTextures(1, &g->fbo_tex); g->fbo_tex = 0u; g_api.glDeleteFramebuffers(1, &g->fbo); g->fbo = 0u;
        return false;
    }
    g->fbo_w = w; g->fbo_h = h; return true;
}

static bool ensure_clip_tex(UiGpu *g, uint32_t need_clips) {
    uint32_t rows = (need_clips + 255u) >> 8;
    if (rows < 8u) rows = 8u; // 2048 ClipRects initial (64 KB)
    if (rows > 64u) rows = 64u;
    if (g->clip_tex && rows <= g->clip_tex_rows) return true;
    if (!g->clip_tex) g_api.glGenTextures(1, &g->clip_tex);
    g_api.glActiveTexture(GL_TEXTURE0);
    g_api.glBindTexture(GL_TEXTURE_2D, g->clip_tex);
    g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST); g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
    g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE); g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    g_api.glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA32F, CLIP_TEX_W, (GLsizei)rows, 0, GL_RGBA, GL_FLOAT, NULL);
    g->clip_tex_rows = rows;
    return true;
}

static bool upload_image_gl(UiGpu *g, ImageSlot *im, const uint8_t *rgba, uint32_t w, uint32_t h) {
    if (w == UI_THUMB_TILE_W && h == UI_THUMB_TILE_H) {
        if (im->atlas_page < 0 && im->tex) { g_api.glDeleteTextures(1, &im->tex); im->tex = 0u; }
        if (thumb_atlas_upload(g, im, rgba)) return true;
    } else if (im->atlas_page >= 0) thumb_atlas_release(g, im);
    if (!im->tex) g_api.glGenTextures(1, &im->tex);
    im->atlas_page = -1; im->atlas_slot = 0u;
    g_api.glActiveTexture(GL_TEXTURE1); g_api.glBindTexture(GL_TEXTURE_2D, im->tex);
    g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR); g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE); g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    g_api.glPixelStorei(GL_UNPACK_ALIGNMENT, 1); g_api.glPixelStorei(GL_UNPACK_ROW_LENGTH, 0);
    g_api.glTexImage2D(GL_TEXTURE_2D, 0, GL_SRGB8_ALPHA8, (GLsizei)w, (GLsizei)h, 0, GL_RGBA, GL_UNSIGNED_BYTE, rgba);
    im->w = w; im->h = h; return true;
}

static uint32_t list_headless_displays(EGLDisplay *out, uint32_t cap) {
    uint32_t n = 0u;
    const char *sw = getenv("LIBGL_ALWAYS_SOFTWARE");
    bool prefer_sw = sw && sw[0] == '1';
    if (prefer_sw) {
        if (n < cap && g_api.getPlatformDisplay) {
            EGLDisplay d = g_api.getPlatformDisplay(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, NULL);
            if (d != EGL_NO_DISPLAY) out[n++] = d;
        }
        if (n < cap && g_api.getPlatformDisplayEXT) {
            EGLDisplay d = g_api.getPlatformDisplayEXT(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, NULL);
            if (d != EGL_NO_DISPLAY) out[n++] = d;
        }
        if (g_api.queryDevicesEXT && g_api.queryDeviceStringEXT && g_api.getPlatformDisplayEXT) {
            EGLDeviceEXT devs[8];
            EGLint ndev = 0;
            if (g_api.queryDevicesEXT(8, devs, &ndev) && ndev > 0) {
                for (EGLint i = 0; i < ndev && n < cap; i++) {
                    const char *dext = g_api.queryDeviceStringEXT(devs[i], EGL_EXTENSIONS);
                    if (!dext || strstr(dext, "EGL_MESA_device_software") == NULL) continue;
                    EGLDisplay d = g_api.getPlatformDisplayEXT(EGL_PLATFORM_DEVICE_EXT, devs[i], NULL);
                    if (d != EGL_NO_DISPLAY) out[n++] = d;
                }
            }
        }
        if (n < cap && g_api.getDisplay) {
            EGLDisplay d = g_api.getDisplay(EGL_DEFAULT_DISPLAY);
            if (d != EGL_NO_DISPLAY) out[n++] = d;
        }
        return n;
    }
    if (g_api.queryDevicesEXT && g_api.queryDeviceStringEXT && g_api.getPlatformDisplayEXT) {
        EGLDeviceEXT devs[8];
        EGLint ndev = 0;
        if (g_api.queryDevicesEXT(8, devs, &ndev) && ndev > 0) {
            for (int pass = 0; pass < 2; pass++) {
                bool want_sw = (pass == 1);
                for (EGLint i = 0; i < ndev && n < cap; i++) {
                    const char *dext = g_api.queryDeviceStringEXT(devs[i], EGL_EXTENSIONS);
                    bool is_sw = dext && strstr(dext, "EGL_MESA_device_software") != NULL;
                    if (is_sw != want_sw) continue;
                    EGLDisplay d = g_api.getPlatformDisplayEXT(EGL_PLATFORM_DEVICE_EXT, devs[i], NULL);
                    if (d != EGL_NO_DISPLAY) out[n++] = d;
                }
            }
        }
    }
    if (n < cap && g_api.getPlatformDisplay) {
        EGLDisplay d = g_api.getPlatformDisplay(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, NULL);
        if (d != EGL_NO_DISPLAY) out[n++] = d;
    }
    if (n < cap && g_api.getPlatformDisplayEXT) {
        EGLDisplay d = g_api.getPlatformDisplayEXT(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, NULL);
        if (d != EGL_NO_DISPLAY) out[n++] = d;
    }
    if (n < cap && g_api.getDisplay) {
        EGLDisplay d = g_api.getDisplay(EGL_DEFAULT_DISPLAY);
        if (d != EGL_NO_DISPLAY) out[n++] = d;
    }
    return n;
}

static void teardown_egl_and_gl(UiGpu *g, bool save_images);
static bool init_egl_and_gl(UiGpu *g) {
    if (g->active) return true;
    if (!load_gles_api()) return false;
    EGLDisplay cands[12]; uint32_t ncands = 0u;
    if (g->headless) {
        ncands = list_headless_displays(cands, 12u);
    } else if (g->surf_desc.kind == UI_SURFACE_WAYLAND && g->surf_desc.display && g->surf_desc.wl_surface) {
        EGLDisplay d = EGL_NO_DISPLAY;
        if (g_api.getPlatformDisplay) d = g_api.getPlatformDisplay(EGL_PLATFORM_WAYLAND_KHR, g->surf_desc.display, NULL);
        if (d == EGL_NO_DISPLAY && g_api.getPlatformDisplayEXT) d = g_api.getPlatformDisplayEXT(EGL_PLATFORM_WAYLAND_KHR, g->surf_desc.display, NULL);
        if (d == EGL_NO_DISPLAY && g_api.getDisplay) d = g_api.getDisplay((EGLNativeDisplayType)g->surf_desc.display);
        if (d != EGL_NO_DISPLAY) cands[ncands++] = d;
    } else if (g->surf_desc.kind == UI_SURFACE_XCB && g->surf_desc.display && g->surf_desc.xcb_window) {
        EGLDisplay d = EGL_NO_DISPLAY;
        if (g_api.getPlatformDisplay) d = g_api.getPlatformDisplay(EGL_PLATFORM_XCB_EXT, g->surf_desc.display, NULL);
        if (d == EGL_NO_DISPLAY && g_api.getPlatformDisplayEXT) d = g_api.getPlatformDisplayEXT(EGL_PLATFORM_XCB_EXT, g->surf_desc.display, NULL);
        if (d == EGL_NO_DISPLAY && g_api.getDisplay) d = g_api.getDisplay(EGL_DEFAULT_DISPLAY);
        if (d != EGL_NO_DISPLAY) cands[ncands++] = d;
    }
    EGLDisplay dpy = EGL_NO_DISPLAY;
    EGLint maj = 0, min = 0;
    for (uint32_t i = 0u; i < ncands; i++) {
        if (g_api.initialize(cands[i], &maj, &min) && g_api.bindAPI(EGL_OPENGL_ES_API)) {
            dpy = cands[i];
            break;
        }
    }
    if (dpy == EGL_NO_DISPLAY) {
        fprintf(stderr, "ui gles: eglInitialize failed\n");
        return false;
    }

    EGLint surf_bit = g->headless ? EGL_PBUFFER_BIT : EGL_WINDOW_BIT;
    EGLint cfg_attr[] = {
        EGL_SURFACE_TYPE, surf_bit,
        EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
        EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8,
        EGL_ALPHA_SIZE, 8,
        EGL_DEPTH_SIZE, 0, EGL_STENCIL_SIZE, 0,
        EGL_NONE,
    };
    EGLConfig cfg = NULL;
    EGLint ncfg = 0;
    if (!g_api.chooseConfig(dpy, cfg_attr, &cfg, 1, &ncfg) || ncfg == 0) {
        if (g->headless) {
            // Surfaceless contexts may advertise no pbuffer configs; retry without SURFACE_TYPE.
            EGLint sl_attr[] = {
                EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
                EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8,
                EGL_ALPHA_SIZE, 8, EGL_NONE,
            };
            if (!g_api.chooseConfig(dpy, sl_attr, &cfg, 1, &ncfg) || ncfg == 0) {
                fprintf(stderr, "ui gles: eglChooseConfig failed (headless)\n");
                g_api.terminate(dpy);
                return false;
            }
        } else {
            fprintf(stderr, "ui gles: eglChooseConfig failed\n");
            g_api.terminate(dpy);
            return false;
        }
    }
    EGLint ctx_attr[] = { EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE };
    EGLContext ctx = g_api.createContext(dpy, cfg, EGL_NO_CONTEXT, ctx_attr);
    if (ctx == EGL_NO_CONTEXT) {
        fprintf(stderr, "ui gles: eglCreateContext (GLES3) failed\n");
        g_api.terminate(dpy);
        return false;
    }

    const char *egl_exts = g_api.queryString ? g_api.queryString(dpy, EGL_EXTENSIONS) : NULL;
    bool has_srgb_cs = has_ext(egl_exts, "EGL_KHR_gl_colorspace");
    uint32_t pw = 1u, ph = 1u;
    compute_px_dims(g, &pw, &ph);
    g->px_w = pw;
    g->px_h = ph;

    EGLSurface surf = EGL_NO_SURFACE;
    void *wl_win = NULL;
    bool srgb_granted = false;
    if (g->headless) {
        if (!has_ext(egl_exts, "EGL_KHR_surfaceless_context") && g_api.createPbufferSurface) {
            EGLint pb_attr[] = { EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE };
            surf = g_api.createPbufferSurface(dpy, cfg, pb_attr);
        }
    } else if (g->surf_desc.kind == UI_SURFACE_WAYLAND) {
        if (!g_api.wl_egl_window_create || !g_api.wl_egl_window_destroy || !g_api.wl_egl_window_resize) {
            fprintf(stderr, "ui gles: libwayland-egl.so.1 missing\n");
            g_api.destroyContext(dpy, ctx);
            g_api.terminate(dpy);
            return false;
        }
        wl_win = g_api.wl_egl_window_create(g->surf_desc.wl_surface, (int)pw, (int)ph);
        if (!wl_win) {
            g_api.destroyContext(dpy, ctx);
            g_api.terminate(dpy);
            return false;
        }
        if (has_srgb_cs) {
            EGLint sa[] = { EGL_GL_COLORSPACE_KHR, EGL_GL_COLORSPACE_SRGB_KHR, EGL_NONE };
            surf = g_api.createWindowSurface(dpy, cfg, (EGLNativeWindowType)(uintptr_t)wl_win, sa);
            if (surf != EGL_NO_SURFACE) srgb_granted = true;
        }
        if (surf == EGL_NO_SURFACE) {
            surf = g_api.createWindowSurface(dpy, cfg, (EGLNativeWindowType)(uintptr_t)wl_win, NULL);
        }
    } else if (g->surf_desc.kind == UI_SURFACE_XCB) {
        if (has_srgb_cs) {
            EGLint sa[] = { EGL_GL_COLORSPACE_KHR, EGL_GL_COLORSPACE_SRGB_KHR, EGL_NONE };
            surf = g_api.createWindowSurface(dpy, cfg, (EGLNativeWindowType)(uintptr_t)g->surf_desc.xcb_window, sa);
            if (surf != EGL_NO_SURFACE) srgb_granted = true;
        }
        if (surf == EGL_NO_SURFACE) {
            surf = g_api.createWindowSurface(dpy, cfg, (EGLNativeWindowType)(uintptr_t)g->surf_desc.xcb_window, NULL);
        }
    }

    if (!g->headless && surf == EGL_NO_SURFACE) {
        fprintf(stderr, "ui gles: eglCreateWindowSurface failed\n");
        if (wl_win) g_api.wl_egl_window_destroy(wl_win);
        g_api.destroyContext(dpy, ctx);
        g_api.terminate(dpy);
        return false;
    }
    if (!g_api.makeCurrent(dpy, surf, surf, ctx)) {
        fprintf(stderr, "ui gles: eglMakeCurrent failed\n");
        if (surf != EGL_NO_SURFACE) g_api.destroySurface(dpy, surf);
        if (wl_win) g_api.wl_egl_window_destroy(wl_win);
        g_api.destroyContext(dpy, ctx);
        g_api.terminate(dpy);
        return false;
    }

    g->buffer_preserved = false;
    if (!g->headless && surf != EGL_NO_SURFACE && g_api.swapInterval)
        g_api.swapInterval(dpy, g->surf_desc.kind == UI_SURFACE_WAYLAND ? 0 : 1);

    g->dpy = dpy;
    g->cfg = cfg;
    g->ctx = ctx;
    g->egl_surf = surf;
    g->wl_egl_win = wl_win;

    const char *gl_exts = g_api.glGetString ? (const char *)g_api.glGetString(GL_EXTENSIONS) : NULL;
    bool fb0_srgb = false;
    if (!g->headless && srgb_granted && g_api.glGetFramebufferAttachmentParameteriv) {
        GLint enc = 0;
        g_api.glGetFramebufferAttachmentParameteriv(GL_FRAMEBUFFER, GL_BACK, GL_FRAMEBUFFER_ATTACHMENT_COLOR_ENCODING, &enc);
        fb0_srgb = (enc == GL_SRGB);
    }
    g->has_srgb_ctrl = has_ext(gl_exts, "GL_EXT_sRGB_write_control");
    bool need_fbo = (!g->headless && !fb0_srgb);
    g->use_srgb_fbo = need_fbo && g->has_srgb_ctrl && (g_api.glBlitFramebuffer != NULL) && (g_api.glRenderbufferStorage != NULL);
    g->use_lin_fbo = need_fbo && !g->use_srgb_fbo;
    g->srgb_target = (g->headless || fb0_srgb || g->use_srgb_fbo);

    GLint mts = 0;
    g_api.glGetIntegerv(GL_MAX_TEXTURE_SIZE, &mts);
    if (mts < (GLint)UI_ATLAS_DIM) {
        fprintf(stderr, "ui gles: GL_MAX_TEXTURE_SIZE=%d < UI_ATLAS_DIM=%u\n", mts, UI_ATLAS_DIM);
        goto fail;
    }
    g->max_dim = (uint32_t)mts < UI_MAX_IMAGE_DIM ? (uint32_t)mts : UI_MAX_IMAGE_DIM;
    compute_px_dims(g, &g->px_w, &g->px_h);
    if (g->wl_egl_win) g_api.wl_egl_window_resize(g->wl_egl_win, (int)g->px_w, (int)g->px_h, 0, 0);

    GlesProgCache pcache;
    uint64_t dhash = sgpc_driver_hash(
        g_api.glGetString ? (const char *)g_api.glGetString(GL_VENDOR) : "",
        g_api.glGetString ? (const char *)g_api.glGetString(GL_RENDERER) : "",
        g_api.glGetString ? (const char *)g_api.glGetString(GL_VERSION) : "");
    sgpc_load(&pcache, dhash);
    bool progs_ok = init_prog(&g->quad_p, &pcache, UI_GLES_QUAD_VS, UI_GLES_QUAD_FS_BODY, NULL) &&
        init_prog(&g->vib_p, &pcache, UI_GLES_QUAD_VS, UI_GLES_VIBRANCY_FS_BODY, NULL) &&
        init_prog(&g->glyph_p, &pcache, UI_GLES_GLYPH_VS, UI_GLES_GLYPH_FS_BODY, "u_atlas") &&
        init_prog(&g->color_glyph_p, &pcache, UI_GLES_GLYPH_VS, UI_GLES_COLOR_GLYPH_FS_BODY, "u_atlas") &&
        init_prog(&g->stroke_p, &pcache, UI_GLES_STROKE_VS, UI_GLES_STROKE_FS_BODY, NULL) &&
        init_prog(&g->image_p, &pcache, UI_GLES_IMAGE_VS, UI_GLES_IMAGE_FS_BODY, "u_image") &&
        init_prog(&g->tri_p, &pcache, UI_GLES_TRI_VS, UI_GLES_TRI_FS_BODY, NULL);
    if (progs_ok && pcache.dirty) sgpc_save(&pcache);
    sgpc_free(&pcache);
    if (g_api.glReleaseShaderCompiler) g_api.glReleaseShaderCompiler();
    if (!progs_ok || (g->use_lin_fbo && !ensure_blit_prog(g))) goto fail;

    g_api.glGenVertexArrays(1, &g->vao_quad); g_api.glGenVertexArrays(1, &g->vao_glyph);
    g_api.glGenVertexArrays(1, &g->vao_stroke); g_api.glGenVertexArrays(1, &g->vao_image);
    g_api.glGenVertexArrays(1, &g->vao_tri); g_api.glGenVertexArrays(1, &g->vao_blit);
    g_api.glGenBuffers(1, &g->vbo_quad); g_api.glGenBuffers(1, &g->vbo_glyph);
    g_api.glGenBuffers(1, &g->vbo_stroke); g_api.glGenBuffers(1, &g->vbo_image);
    g_api.glGenBuffers(1, &g->vbo_tri);

    g_api.glGenTextures(1, &g->atlas_tex);
    g_api.glActiveTexture(GL_TEXTURE1);
    g_api.glBindTexture(GL_TEXTURE_2D, g->atlas_tex);
    g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST); g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
    g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE); g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    g_api.glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
    g_api.glTexImage2D(GL_TEXTURE_2D, 0, GL_R8, UI_ATLAS_DIM, UI_ATLAS_DIM, 0, GL_RED, GL_UNSIGNED_BYTE, NULL);
    g->atlas_dirty_full = true;
    g->color_atlas_dirty_full = true;

    ensure_clip_tex(g, g->clip_cap);

    if ((g->headless || g->use_srgb_fbo || g->use_lin_fbo) && !ensure_fbo(g, g->px_w, g->px_h)) goto fail;

    // Restore any images saved across blur eglTerminate suspend.
    for (uint32_t i = 0u; i < MAX_IMAGES + UI_MAX_EXTERNAL; i++) {
        ImageSlot *im = &g->images[i];
        if (im->saved_rgba && im->saved_w > 0u && im->saved_h > 0u) {
            upload_image_gl(g, im, im->saved_rgba, im->saved_w, im->saved_h);
            free(im->saved_rgba); im->saved_rgba = NULL; im->saved_w = 0u; im->saved_h = 0u;
        }
    }

    g->active = true;
    return true;
fail:
    g->active = true;
    teardown_egl_and_gl(g, false);
    return false;
}

static void teardown_egl_and_gl(UiGpu *g, bool save_images) {
    if (!g || !g->active) return;
    if (save_images) {
        uint64_t saved_total = 0uLL;
        if (!g->save_fbo) g_api.glGenFramebuffers(1, &g->save_fbo);
        g_api.glBindFramebuffer(GL_FRAMEBUFFER, g->save_fbo);
        g_api.glPixelStorei(GL_PACK_ALIGNMENT, 1);
        for (uint32_t i = 0u; i < MAX_IMAGES + UI_MAX_EXTERNAL; i++) {
            ImageSlot *im = &g->images[i];
            if (!im->tex || im->w == 0u || im->h == 0u) continue;
            uint64_t bytes = (uint64_t)im->w * (uint64_t)im->h * 4uLL;
            if (saved_total + bytes > MAX_IMAGE_SAVE_BYTES) continue;
            uint8_t *buf = malloc((size_t)bytes);
            if (!buf) continue;
            g_api.glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, im->tex, 0);
            if (g_api.glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE) {
                uint32_t rx = 0u, ry = 0u;
                if (im->atlas_page >= 0) thumb_atlas_tile_origin(im->atlas_slot, &rx, &ry);
                g_api.glReadPixels((GLint)rx, (GLint)ry, (GLsizei)im->w, (GLsizei)im->h, GL_RGBA, GL_UNSIGNED_BYTE, buf);
                free(im->saved_rgba); im->saved_rgba = buf; im->saved_w = im->w; im->saved_h = im->h; saved_total += bytes;
            } else { free(buf); }
        }
        g_api.glBindFramebuffer(GL_FRAMEBUFFER, 0u);
    }
    for (uint32_t i = 0u; i < MAX_IMAGES + UI_MAX_EXTERNAL; i++) {
        ImageSlot *im = &g->images[i];
        if (im->atlas_page < 0 && im->tex) g_api.glDeleteTextures(1, &im->tex);
        im->tex = 0u; im->atlas_page = -1; im->atlas_slot = 0u; im->w = im->h = 0u;
    }
    thumb_atlas_destroy_all(g);
    if (g->save_fbo) { g_api.glDeleteFramebuffers(1, &g->save_fbo); g->save_fbo = 0u; }
    if (g->fbo_rbo) { g_api.glDeleteRenderbuffers(1, &g->fbo_rbo); g->fbo_rbo = 0u; }
    if (g->fbo_tex) { g_api.glDeleteTextures(1, &g->fbo_tex); g->fbo_tex = 0u; }
    if (g->fbo) { g_api.glDeleteFramebuffers(1, &g->fbo); g->fbo = 0u; }
    g->fbo_w = g->fbo_h = 0u;
    if (g->clip_tex) { g_api.glDeleteTextures(1, &g->clip_tex); g->clip_tex = 0u; g->clip_tex_rows = 0u; }
    if (g->color_atlas_tex) { g_api.glDeleteTextures(1, &g->color_atlas_tex); g->color_atlas_tex = 0u; }
    if (g->atlas_tex) { g_api.glDeleteTextures(1, &g->atlas_tex); g->atlas_tex = 0u; }
    GLuint bufs[5] = { g->vbo_quad, g->vbo_glyph, g->vbo_stroke, g->vbo_image, g->vbo_tri };
    g_api.glDeleteBuffers(5, bufs); g->vbo_quad = g->vbo_glyph = g->vbo_stroke = g->vbo_image = g->vbo_tri = 0u;
    GLuint vaos[6] = { g->vao_quad, g->vao_glyph, g->vao_stroke, g->vao_image, g->vao_tri, g->vao_blit };
    g_api.glDeleteVertexArrays(6, vaos); g->vao_quad = g->vao_glyph = g->vao_stroke = g->vao_image = g->vao_tri = g->vao_blit = 0u;
    if (g->quad_p.prog) g_api.glDeleteProgram(g->quad_p.prog); if (g->vib_p.prog) g_api.glDeleteProgram(g->vib_p.prog);
    if (g->glyph_p.prog) g_api.glDeleteProgram(g->glyph_p.prog); if (g->color_glyph_p.prog) g_api.glDeleteProgram(g->color_glyph_p.prog);
    if (g->stroke_p.prog) g_api.glDeleteProgram(g->stroke_p.prog);
    if (g->image_p.prog) g_api.glDeleteProgram(g->image_p.prog); if (g->tri_p.prog) g_api.glDeleteProgram(g->tri_p.prog);
    if (g->blit_prog) g_api.glDeleteProgram(g->blit_prog);
    memset(&g->quad_p, 0, sizeof(GlesProg)); memset(&g->vib_p, 0, sizeof(GlesProg)); memset(&g->glyph_p, 0, sizeof(GlesProg));
    memset(&g->color_glyph_p, 0, sizeof(GlesProg)); memset(&g->stroke_p, 0, sizeof(GlesProg)); memset(&g->image_p, 0, sizeof(GlesProg)); memset(&g->tri_p, 0, sizeof(GlesProg));
    g->blit_prog = 0u;
    if (g->dpy != EGL_NO_DISPLAY) {
        g_api.makeCurrent(g->dpy, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
        if (g->egl_surf != EGL_NO_SURFACE) g_api.destroySurface(g->dpy, g->egl_surf);
        if (g->wl_egl_win) g_api.wl_egl_window_destroy(g->wl_egl_win);
        if (g->ctx != EGL_NO_CONTEXT) g_api.destroyContext(g->dpy, g->ctx);
        g_api.terminate(g->dpy);
    }
    g->dpy = EGL_NO_DISPLAY; g->ctx = EGL_NO_CONTEXT; g->egl_surf = EGL_NO_SURFACE; g->wl_egl_win = NULL;
    g->prev_clip_count = 0u; g->active = false;
}

static UiGpu *alloc_gpu(const UiSurface *surf, uint32_t width_pt, uint32_t height_pt, float scale) {
    UiGpu *g = calloc(1, sizeof(UiGpu));
    if (!g) return NULL;
    g->width_pt = width_pt > 0u ? width_pt : 1u;
    g->height_pt = height_pt > 0u ? height_pt : 1u;
    g->scale = (isfinite(scale) && scale >= 0.25f) ? scale : 1.0f;
    g->max_dim = UI_MAX_IMAGE_DIM;
    g->headless = !surf || surf->kind == UI_SURFACE_HEADLESS;
    for (uint32_t i = 0u; i < MAX_IMAGES + UI_MAX_EXTERNAL; i++) g->images[i].atlas_page = -1;
    if (surf) g->surf_desc = *surf;
    g->quad_cap = INITIAL_QUADS;
    g->tri_cap = INITIAL_TRIS;
    g->glyph_cap = INITIAL_GLYPHS;
    g->clip_cap = INITIAL_CLIPS;
    g->stroke_cap = INITIAL_STROKES;
    g->image_cap = INITIAL_IMAGE_INSTS;
    g->quads = calloc(g->quad_cap, sizeof(QuadInst));
    g->glyphs = calloc(g->glyph_cap, sizeof(GlyphInst));
    g->clips = calloc(g->clip_cap, sizeof(ClipRect));
    g->imgs = calloc(g->image_cap, sizeof(ImageInst));
    if (!g->quads || !g->glyphs || !g->clips || !g->imgs) {
        ui_gpu_destroy(g);
        return NULL;
    }
    return g;
}

static UiText *ensure_text(UiGpu *g) {
    if (!g) return NULL;
    if (!g->text) g->text = ui_text_create(g->scale);
    return g->text;
}

UiGpu *ui_gpu_create_lazy(const UiSurface *surf, uint32_t width_pt, uint32_t height_pt, float scale) {
    return alloc_gpu(surf, width_pt, height_pt, scale);
}

UiGpu *ui_gpu_create(const UiSurface *surf, uint32_t width_pt, uint32_t height_pt, float scale) {
    UiGpu *g = alloc_gpu(surf, width_pt, height_pt, scale);
    if (!g) return NULL;
    if (!init_egl_and_gl(g)) {
        ui_gpu_destroy(g);
        return NULL;
    }
    g->text = ui_text_create(g->scale);
    if (!g->text) {
        ui_gpu_destroy(g);
        return NULL;
    }
    return g;
}

bool ui_gpu_arm_suspend_snapshot(UiGpu *g) {
    if (!g || g->headless || !g->active) return false;
    g->suspend_snapshot_pending = true;
    return true;
}

bool ui_gpu_take_shm_snapshot(UiGpu *g, uint8_t **out_px, uint32_t *out_w, uint32_t *out_h, uint32_t *out_stride) {
    if (out_px) *out_px = NULL;
    if (out_w) *out_w = 0u;
    if (out_h) *out_h = 0u;
    if (out_stride) *out_stride = 0u;
    if (!g || !g->pending_shm_px) return false;
    if (out_px) *out_px = g->pending_shm_px;
    else free(g->pending_shm_px);
    if (out_w) *out_w = g->pending_shm_w;
    if (out_h) *out_h = g->pending_shm_h;
    if (out_stride) *out_stride = g->pending_shm_stride;
    g->pending_shm_px = NULL;
    g->pending_shm_w = g->pending_shm_h = g->pending_shm_stride = 0u;
    return true;
}

static void capture_fb0_to_pending_shm(UiGpu *g) {
    if (!g || g->px_w == 0u || g->px_h == 0u) return;
    size_t stride = (size_t)g->px_w * 4u;
    size_t total = stride * (size_t)g->px_h;
    if (total == 0u || total > 256u * 1024u * 1024u) return;
    uint8_t *rgba = malloc(total);
    uint8_t *bgra = malloc(total);
    if (!rgba || !bgra) { free(rgba); free(bgra); return; }
    g_api.glBindFramebuffer(GL_READ_FRAMEBUFFER, 0u);
    g_api.glPixelStorei(GL_PACK_ALIGNMENT, 4);
    g_api.glReadPixels(0, 0, (GLsizei)g->px_w, (GLsizei)g->px_h, GL_RGBA, GL_UNSIGNED_BYTE, rgba);
    // Flip bottom-up GL RGBA -> top-down Wayland WL_SHM_FORMAT_ARGB8888 (LE: B,G,R,A).
    for (uint32_t y = 0u; y < g->px_h; y++) {
        const uint8_t *sr = rgba + (size_t)(g->px_h - 1u - y) * stride;
        uint8_t *dr = bgra + (size_t)y * stride;
        for (uint32_t x = 0u; x < g->px_w; x++) {
            size_t o = (size_t)x * 4u;
            dr[o + 0u] = sr[o + 2u];
            dr[o + 1u] = sr[o + 1u];
            dr[o + 2u] = sr[o + 0u];
            dr[o + 3u] = sr[o + 3u];
        }
    }
    free(rgba);
    free(g->pending_shm_px);
    g->pending_shm_px = bgra;
    g->pending_shm_w = g->px_w;
    g->pending_shm_h = g->px_h;
    g->pending_shm_stride = (uint32_t)stride;
}

bool ui_gpu_suspend_to_shm(UiGpu *g, uint8_t **out_px, uint32_t *out_w, uint32_t *out_h, uint32_t *out_stride) {
    if (out_px) *out_px = NULL;
    if (out_w) *out_w = 0u;
    if (out_h) *out_h = 0u;
    if (out_stride) *out_stride = 0u;
    if (!g || g->headless || !g->active || g->frames_presented == 0u) return false;
    if (out_px && g->buffer_preserved && g->px_w > 0u && g->px_h > 0u) {
        size_t stride = (size_t)g->px_w * 4u;
        size_t total = stride * (size_t)g->px_h;
        uint8_t *rgba = malloc(total);
        if (rgba) {
            g_api.glBindFramebuffer(GL_FRAMEBUFFER, 0u);
            g_api.glPixelStorei(GL_PACK_ALIGNMENT, 4);
            g_api.glReadPixels(0, 0, (GLsizei)g->px_w, (GLsizei)g->px_h, GL_RGBA, GL_UNSIGNED_BYTE, rgba);
            // Flip bottom-up GL RGBA -> top-down Wayland WL_SHM_FORMAT_ARGB8888 (LE: B,G,R,A).
            uint8_t *bgra = malloc(total);
            if (bgra) {
                for (uint32_t y = 0u; y < g->px_h; y++) {
                    const uint8_t *sr = rgba + (size_t)(g->px_h - 1u - y) * stride;
                    uint8_t *dr = bgra + (size_t)y * stride;
                    for (uint32_t x = 0u; x < g->px_w; x++) {
                        size_t o = (size_t)x * 4u;
                        dr[o + 0u] = sr[o + 2u];
                        dr[o + 1u] = sr[o + 1u];
                        dr[o + 2u] = sr[o + 0u];
                        dr[o + 3u] = sr[o + 3u];
                    }
                }
                *out_px = bgra;
                if (out_w) *out_w = g->px_w;
                if (out_h) *out_h = g->px_h;
                if (out_stride) *out_stride = (uint32_t)stride;
            }
            free(rgba);
        }
    }
    teardown_egl_and_gl(g, true);
    return true;
}

void ui_gpu_trim_scratch(UiGpu *g) {
    if (!g || !g->active || g->headless || (!g->use_srgb_fbo && !g->use_lin_fbo) || (!g->fbo && !g->fbo_rbo && !g->fbo_tex)) return;
    if (!g_api.makeCurrent(g->dpy, g->egl_surf, g->egl_surf, g->ctx)) return;
    if (g->fbo_rbo) { g_api.glDeleteRenderbuffers(1, &g->fbo_rbo); g->fbo_rbo = 0u; }
    if (g->fbo_tex) { g_api.glDeleteTextures(1, &g->fbo_tex); g->fbo_tex = 0u; }
    if (g->fbo) { g_api.glDeleteFramebuffers(1, &g->fbo); g->fbo = 0u; }
    g->fbo_w = g->fbo_h = 0u;
    if (g_api.glFinish) g_api.glFinish();
}

bool ui_gpu_resume(UiGpu *g) {
    if (!g) return false;
    if (g->active) return true;
    return init_egl_and_gl(g);
}

bool ui_gpu_is_active(const UiGpu *g) {
    return g && g->active;
}

uint32_t ui_gpu_max_dim(const UiGpu *g) {
    return g ? g->max_dim : UI_MAX_IMAGE_DIM;
}

void ui_gpu_enable_transparency(UiGpu *g) {
    if (g) g->transparent = true;
}

void ui_gpu_set_theme(UiGpu *g, bool light) {
    if (g) g->theme_light = light;
}

void ui_gpu_resize_px(
    UiGpu *g, uint32_t width_pt, uint32_t height_pt, uint32_t px_w, uint32_t px_h, float scale
) {
    if (!g) return;
    uint32_t nw = width_pt > 0u ? width_pt : g->width_pt;
    uint32_t nh = height_pt > 0u ? height_pt : g->height_pt;
    uint32_t npw = px_w > g->max_dim ? g->max_dim : px_w;
    uint32_t nph = px_h > g->max_dim ? g->max_dim : px_h;
    float ns = (isfinite(scale) && scale >= 0.25f) ? scale : g->scale;
    if (nw == g->width_pt && nh == g->height_pt && npw == g->target_px_w && nph == g->target_px_h && ns == g->scale) return;
    g->width_pt = nw;
    g->height_pt = nh;
    g->target_px_w = npw;
    g->target_px_h = nph;
    if (ns != g->scale) {
        g->scale = ns;
        if (g->text) ui_text_set_scale(g->text, ns);
    }
    compute_px_dims(g, &g->px_w, &g->px_h);
    if (g->active) {
        if (g->wl_egl_win) g_api.wl_egl_window_resize(g->wl_egl_win, (int)g->px_w, (int)g->px_h, 0, 0);
        if (g->headless || g->use_srgb_fbo || g->use_lin_fbo) ensure_fbo(g, g->px_w, g->px_h);
    }
}

void ui_gpu_resize(UiGpu *g, uint32_t width_pt, uint32_t height_pt, float scale) {
    ui_gpu_resize_px(g, width_pt, height_pt, 0u, 0u, scale);
}

void ui_gpu_retire_swapchain(UiGpu *g) { (void)g; }

bool ui_gpu_register_face(UiGpu *g, uint32_t face, const uint8_t *spec, uint64_t spec_len, uint32_t weight) {
    UiText *txt = ensure_text(g);
    if (!txt) return false;
    bool ok = ui_text_register_face(txt, face, spec, spec_len, weight);
    blood_linux_measure_note_face(txt, face, spec, spec_len, weight, ok);
    return ok;
}

uint32_t ui_gpu_upload_image(UiGpu *g, uint32_t image, const uint8_t *rgba, uint64_t len, uint32_t w, uint32_t h) {
    if (!g || !rgba || w == 0u || h == 0u || w > g->max_dim || h > g->max_dim) return 0u;
    if ((uint64_t)w * (uint64_t)h * 4uLL > len) return 0u;
    uint32_t slot;
    if (image == 0u) {
        slot = MAX_IMAGES;
        for (uint32_t i = 0u; i < MAX_IMAGES; i++) {
            if (!g->images[i].tex && !g->images[i].saved_rgba) { slot = i; break; }
        }
        if (slot == MAX_IMAGES) return 0u;
    } else {
        slot = image_index(image);
        if (slot == UINT32_MAX) return 0u;
    }
    ImageSlot *im = &g->images[slot];
    if (g->active) {
        free(im->saved_rgba); im->saved_rgba = NULL; im->saved_w = im->saved_h = 0u;
        upload_image_gl(g, im, rgba, w, h);
    } else {
        size_t bytes = (size_t)w * (size_t)h * 4u;
        uint8_t *cp = malloc(bytes);
        if (!cp) return 0u;
        memcpy(cp, rgba, bytes);
        free(im->saved_rgba);
        im->saved_rgba = cp;
        im->saved_w = w;
        im->saved_h = h;
    }
    return image ? image : slot + 1u;
}

void ui_gpu_release_image(UiGpu *g, uint32_t image) {
    uint32_t slot = image_index(image);
    if (!g || slot == UINT32_MAX) return;
    ImageSlot *im = &g->images[slot];
    if (g->active) {
        if (im->atlas_page >= 0) thumb_atlas_release(g, im);
        else if (im->tex) g_api.glDeleteTextures(1, &im->tex);
    }
    im->tex = 0u; im->atlas_page = -1; im->atlas_slot = 0u; im->w = im->h = 0u;
    free(im->saved_rgba); im->saved_rgba = NULL; im->saved_w = im->saved_h = 0u;
}

void ui_gpu_set_icon_run_prefix(UiGpu *g, uint32_t count) {
    if (g) g->icon_run_prefix = count;
}

UiText *ui_gpu_text(UiGpu *g) {
    return ensure_text(g);
}

bool ui_gpu_post_next(UiGpu *g, UiLinuxPostPass fn, void *ctx) {
    (void)g; (void)fn; (void)ctx;
    return false;
}

static void grow_cpu(void **ptr, uint32_t *cap, uint32_t need, uint32_t hard_max, size_t stride) {
    if (need <= *cap || *cap >= hard_max) return;
    uint32_t next = *cap;
    while (next < need && next < hard_max) next = next > hard_max / 2u ? hard_max : next * 2u;
    void *nb = realloc(*ptr, (size_t)next * stride);
    if (!nb) return;
    *ptr = nb;
    *cap = next;
}

static void use_prog(const UiGpu *g, const GlesProg *p, uint32_t clip_count) {
    g_api.glUseProgram(p->prog);
    if (p->u_vp >= 0) {
        g_api.glUniform2f(
            p->u_vp,
            resolve_viewport_pt(g->width_pt, g->scale, g->target_px_w, (float)g->px_w),
            resolve_viewport_pt(g->height_pt, g->scale, g->target_px_h, (float)g->px_h)
        );
    }
    if (p->u_target_px >= 0) g_api.glUniform2f(p->u_target_px, (float)g->px_w, (float)g->px_h);
    if (p->u_scale >= 0) g_api.glUniform1f(p->u_scale, g->scale);
    if (p->u_clip_count >= 0) g_api.glUniform1ui(p->u_clip_count, clip_count);
}

static void upload_vbo(GLuint vbo, const void *data, size_t bytes) {
    g_api.glBindBuffer(GL_ARRAY_BUFFER, vbo);
    g_api.glBufferData(GL_ARRAY_BUFFER, (GLsizeiptr)bytes, data, GL_STREAM_DRAW);
}

static void bind_quad_attribs(uint32_t first) {
    const uint8_t *base = (const uint8_t *)((uintptr_t)first * sizeof(QuadInst));
    GLsizei s = (GLsizei)sizeof(QuadInst);
    #define VF(l,n,f) g_api.glEnableVertexAttribArray(l); g_api.glVertexAttribPointer(l,n,GL_FLOAT,GL_FALSE,s,base+offsetof(QuadInst,f))
    #define VI(l,n,f) g_api.glEnableVertexAttribArray(l); g_api.glVertexAttribIPointer(l,n,GL_UNSIGNED_INT,s,base+offsetof(QuadInst,f))
    VF(0,4,rect); VF(1,4,clip); VI(2,2,kind); VI(3,2,radii);
    VI(4,2,border); VI(5,2,fill); VI(6,2,second_ink); VI(7,2,shadow);
    #undef VF
    #undef VI
    for (GLuint l = 0u; l < 8u; l++) g_api.glVertexAttribDivisor(l, 1u);
}

static void bind_glyph_attribs(uint32_t first) {
    const uint8_t *base = (const uint8_t *)((uintptr_t)first * sizeof(GlyphInst));
    GLsizei s = (GLsizei)sizeof(GlyphInst);
    g_api.glEnableVertexAttribArray(0); g_api.glVertexAttribPointer(0,2,GL_FLOAT,GL_FALSE,s,base+offsetof(GlyphInst,pos));
    g_api.glEnableVertexAttribArray(1); g_api.glVertexAttribIPointer(1,2,GL_UNSIGNED_INT,s,base+offsetof(GlyphInst,color));
    g_api.glEnableVertexAttribArray(2); g_api.glVertexAttribIPointer(2,1,GL_UNSIGNED_INT,s,base+offsetof(GlyphInst,size));
    g_api.glEnableVertexAttribArray(3); g_api.glVertexAttribIPointer(3,1,GL_UNSIGNED_INT,s,base+offsetof(GlyphInst,uv_pos));
    g_api.glEnableVertexAttribArray(4); g_api.glVertexAttribIPointer(4,1,GL_UNSIGNED_INT,s,base+offsetof(GlyphInst,uv_size));
    g_api.glEnableVertexAttribArray(5); g_api.glVertexAttribIPointer(5,1,GL_UNSIGNED_INT,s,base+offsetof(GlyphInst,clip_ix));
    for (GLuint l = 0u; l < 6u; l++) g_api.glVertexAttribDivisor(l, 1u);
}

static void bind_stroke_attribs(uint32_t first) {
    const uint8_t *base = (const uint8_t *)((uintptr_t)first * sizeof(StrokeInst));
    GLsizei s = (GLsizei)sizeof(StrokeInst);
    g_api.glEnableVertexAttribArray(0); g_api.glVertexAttribPointer(0, 4, GL_FLOAT, GL_FALSE, s, base + offsetof(StrokeInst, ctrl));
    g_api.glEnableVertexAttribArray(1); g_api.glVertexAttribPointer(1, 4, GL_FLOAT, GL_FALSE, s, base + offsetof(StrokeInst, end_w));
    g_api.glEnableVertexAttribArray(2); g_api.glVertexAttribIPointer(2, 2, GL_UNSIGNED_INT, s, base + offsetof(StrokeInst, arc));
    g_api.glEnableVertexAttribArray(3); g_api.glVertexAttribIPointer(3, 2, GL_UNSIGNED_INT, s, base + offsetof(StrokeInst, ink));
    g_api.glEnableVertexAttribArray(4); g_api.glVertexAttribIPointer(4, 4, GL_UNSIGNED_INT, s, base + offsetof(StrokeInst, meta));
    for (GLuint l = 0u; l < 5u; l++) g_api.glVertexAttribDivisor(l, 1u);
}

static void bind_image_attribs(uint32_t first) {
    const uint8_t *base = (const uint8_t *)((uintptr_t)first * sizeof(ImageInst));
    GLsizei s = (GLsizei)sizeof(ImageInst);
    g_api.glEnableVertexAttribArray(0); g_api.glVertexAttribPointer(0, 4, GL_FLOAT, GL_FALSE, s, base + offsetof(ImageInst, rect));
    g_api.glEnableVertexAttribArray(1); g_api.glVertexAttribPointer(1, 4, GL_FLOAT, GL_FALSE, s, base + offsetof(ImageInst, clip));
    g_api.glEnableVertexAttribArray(2); g_api.glVertexAttribPointer(2, 4, GL_FLOAT, GL_FALSE, s, base + offsetof(ImageInst, uv));
    g_api.glEnableVertexAttribArray(3); g_api.glVertexAttribIPointer(3, 2, GL_UNSIGNED_INT, s, base + offsetof(ImageInst, tint));
    g_api.glEnableVertexAttribArray(4); g_api.glVertexAttribIPointer(4, 1, GL_UNSIGNED_INT, s, base + offsetof(ImageInst, flags));
    for (GLuint l = 0u; l < 5u; l++) g_api.glVertexAttribDivisor(l, 1u);
}

static void bind_tri_attribs(uint32_t first) {
    const uint8_t *base = (const uint8_t *)((uintptr_t)first * sizeof(TriInst)); GLsizei s = (GLsizei)sizeof(TriInst);
    g_api.glEnableVertexAttribArray(0); g_api.glVertexAttribPointer(0, 2, GL_FLOAT, GL_FALSE, s, base + offsetof(TriInst, a));
    g_api.glEnableVertexAttribArray(1); g_api.glVertexAttribPointer(1, 2, GL_FLOAT, GL_FALSE, s, base + offsetof(TriInst, b));
    g_api.glEnableVertexAttribArray(2); g_api.glVertexAttribPointer(2, 2, GL_FLOAT, GL_FALSE, s, base + offsetof(TriInst, c));
    g_api.glEnableVertexAttribArray(3); g_api.glVertexAttribIPointer(3, 2, GL_UNSIGNED_INT, s, base + offsetof(TriInst, ink_a));
    g_api.glEnableVertexAttribArray(4); g_api.glVertexAttribIPointer(4, 2, GL_UNSIGNED_INT, s, base + offsetof(TriInst, ink_b));
    g_api.glEnableVertexAttribArray(5); g_api.glVertexAttribIPointer(5, 2, GL_UNSIGNED_INT, s, base + offsetof(TriInst, ink_c));
    g_api.glEnableVertexAttribArray(6); g_api.glVertexAttribIPointer(6, 1, GL_UNSIGNED_INT, s, base + offsetof(TriInst, meta));
    for (GLuint l = 0u; l < 7u; l++) g_api.glVertexAttribDivisor(l, 1u);
}

static void draw_quads(const UiGpu *g, uint32_t first, uint32_t count, uint32_t clip_cn) {
    if (count == 0u) return;
    g_api.glBindVertexArray(g->vao_quad);
    g_api.glBindBuffer(GL_ARRAY_BUFFER, g->vbo_quad);
    uint32_t i = first, end = first + count;
    while (i < end) {
        bool is_vib = g->quads[i].kind == 1u;
        uint32_t j = i + 1u;
        while (j < end && (g->quads[j].kind == 1u) == is_vib) j++;
        if (is_vib) {
            use_prog(g, &g->vib_p, clip_cn);
            g_api.glBlendFunc(GL_ZERO, GL_ONE_MINUS_SRC_ALPHA);
        } else {
            use_prog(g, &g->quad_p, clip_cn);
            g_api.glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
        }
        bind_quad_attribs(i);
        g_api.glDrawArraysInstanced(GL_TRIANGLES, 0, 6, (GLsizei)(j - i));
        i = j;
    }
    g_api.glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
}

static void draw_tris(const UiGpu *g, uint32_t first, uint32_t count, uint32_t clip_cn) {
    if (!count) return;
    g_api.glBindVertexArray(g->vao_tri); g_api.glBindBuffer(GL_ARRAY_BUFFER, g->vbo_tri);
    use_prog(g, &g->tri_p, clip_cn); bind_tri_attribs(first); g_api.glDrawArraysInstanced(GL_TRIANGLES, 0, 3, (GLsizei)count);
}

static void draw_images(const UiGpu *g, uint32_t first, uint32_t count, uint32_t clip_cn) {
    if (count == 0u) return;
    g_api.glBindVertexArray(g->vao_image);
    g_api.glBindBuffer(GL_ARRAY_BUFFER, g->vbo_image);
    use_prog(g, &g->image_p, clip_cn);
    g_api.glActiveTexture(GL_TEXTURE1);
    uint32_t i = first, end = first + count;
    while (i < end) {
        uint32_t slot = image_index(g->imgs[i].image), j = i + 1u;
        GLuint tex = (slot != UINT32_MAX) ? g->images[slot].tex : 0u;
        while (j < end) {
            uint32_t ns = image_index(g->imgs[j].image);
            if (((ns != UINT32_MAX) ? g->images[ns].tex : 0u) != tex) break;
            j++;
        }
        if (tex) { g_api.glBindTexture(GL_TEXTURE_2D, tex); bind_image_attribs(i); g_api.glDrawArraysInstanced(GL_TRIANGLES, 0, 6, (GLsizei)(j - i)); }
        i = j;
    }
}

static void draw_strokes(const UiGpu *g, uint32_t first, uint32_t count, uint32_t clip_cn) {
    if (!count) return;
    g_api.glBindVertexArray(g->vao_stroke); g_api.glBindBuffer(GL_ARRAY_BUFFER, g->vbo_stroke);
    use_prog(g, &g->stroke_p, clip_cn); bind_stroke_attribs(first); g_api.glDrawArraysInstanced(GL_TRIANGLES, 0, 6, (GLsizei)count);
}

static void draw_glyphs(const UiGpu *g, uint32_t first, uint32_t count, uint32_t clip_cn) {
    if (!count) return;
    g_api.glBindVertexArray(g->vao_glyph); g_api.glBindBuffer(GL_ARRAY_BUFFER, g->vbo_glyph);
    g_api.glActiveTexture(GL_TEXTURE1);
    uint32_t i = first, end = first + count;
    while (i < end) {
        bool is_color = (float)g->glyphs[i].color[3] < 0.0f;
        uint32_t j = i + 1u;
        while (j < end && ((float)g->glyphs[j].color[3] < 0.0f) == is_color) j++;
        if (is_color) {
            if (g->color_atlas_tex && g->color_glyph_p.prog) {
                use_prog(g, &g->color_glyph_p, clip_cn);
                g_api.glBindTexture(GL_TEXTURE_2D, g->color_atlas_tex);
                bind_glyph_attribs(i);
                g_api.glDrawArraysInstanced(GL_TRIANGLES, 0, 6, (GLsizei)(j - i));
            }
        } else {
            use_prog(g, &g->glyph_p, clip_cn);
            g_api.glBindTexture(GL_TEXTURE_2D, g->atlas_tex);
            bind_glyph_attribs(i);
            g_api.glDrawArraysInstanced(GL_TRIANGLES, 0, 6, (GLsizei)(j - i));
        }
        i = j;
    }
}

static void draw_layer(
    const UiGpu *g, uint32_t clip_cn,
    uint32_t q_start, uint32_t q_count,
    uint32_t t_start, uint32_t t_count,
    uint32_t i_start, uint32_t i_count,
    const StrokeInst *s_src, uint32_t s_start, uint32_t s_count,
    uint32_t ig_start, uint32_t ig_count,
    uint32_t g_start, uint32_t g_count,
    uint32_t max_band, const uint32_t mask[UI_BAND_MASK_WORDS],
    const uint32_t ig_mask[UI_BAND_MASK_WORDS],
    const uint32_t *ig_first, const uint32_t *ig_count_by_band,
    const uint32_t g_mask[UI_BAND_MASK_WORDS],
    const uint32_t *g_first, const uint32_t *g_count_by_band
) {
    if (max_band == 0u) {
        draw_quads(g, q_start, q_count, clip_cn);
        draw_tris(g, t_start, t_count, clip_cn);
        draw_images(g, i_start, i_count, clip_cn);
        draw_strokes(g, s_start, s_count, clip_cn);
        draw_glyphs(g, ig_start, ig_count, clip_cn);
        draw_glyphs(g, g_start, g_count, clip_cn);
        return;
    }
    uint32_t qi = q_start, qe = q_start + q_count;
    uint32_t ti = t_start, te = t_start + t_count;
    uint32_t ii = i_start, ie = i_start + i_count;
    uint32_t si = s_start, se = s_start + s_count;
    for (uint32_t b = ui_band_mask_next(mask, 0u); b <= UI_MAX_DRAW_BAND; b = ui_band_mask_next(mask, b + 1u)) {
        if (qi < qe) {
            uint32_t q_end = ui_quad_band_end(g->quads, qi, qe, b);
            draw_quads(g, qi, q_end - qi, clip_cn);
            qi = q_end;
        }
        if (ti < te) {
            uint32_t t_end = ui_tri_band_end(g->tris, ti, te, b);
            draw_tris(g, ti, t_end - ti, clip_cn);
            ti = t_end;
        }
        if (ii < ie) {
            uint32_t i_end = ui_image_band_end(g->imgs, ii, ie, b);
            draw_images(g, ii, i_end - ii, clip_cn);
            ii = i_end;
        }
        if (si < se) {
            uint32_t s_end = ui_stroke_band_end(s_src, si, se, b);
            draw_strokes(g, si, s_end - si, clip_cn);
            si = s_end;
        }
        if (ig_first && ui_band_mask_has(ig_mask, b)) {
            draw_glyphs(g, ig_first[b], ig_count_by_band[b], clip_cn);
        }
        if (ui_band_mask_has(g_mask, b)) {
            draw_glyphs(g, g_first[b], g_count_by_band[b], clip_cn);
        }
    }
}

uint64_t ui_gpu_render_scene(
    UiGpu *g,
    const TriInst *tris, uint32_t tri_count,
    const QuadInst *quads, uint32_t quad_count,
    const TextRun *runs, uint32_t run_count,
    const uint8_t *text_bytes, uint64_t text_len,
    const StrokeInst *strokes, uint32_t stroke_count,
    const ImageInst *images, uint32_t image_count,
    const ClipRect *clips, uint32_t clip_count,
    float sidebar_w_pt
) {
    if (!g) return 0uLL;
    uint32_t ic_prefix = g->icon_run_prefix;
    g->icon_run_prefix = 0u;
    if (ic_prefix > run_count) ic_prefix = run_count;
    if (!g->active && !init_egl_and_gl(g)) return 0uLL;
    if (!ensure_text(g)) return 0uLL;

    // Ensure context is current for this window.
    g_api.makeCurrent(g->dpy, g->egl_surf, g->egl_surf, g->ctx);

    bool sidebar = isfinite(sidebar_w_pt) && sidebar_w_pt > 0.0f;
    uint32_t q_need = (quads ? quad_count : 0u) + (sidebar ? 1u : 0u);
    uint32_t i_need = images ? image_count : 0u;
    grow_cpu((void **)&g->quads, &g->quad_cap, q_need, 1048576u, sizeof(QuadInst));
    grow_cpu((void **)&g->imgs, &g->image_cap, i_need, 262144u, sizeof(ImageInst));
    if (tris && tri_count > 0u) {
        if (!g->tris) g->tris = calloc(g->tri_cap, sizeof(TriInst));
        grow_cpu((void **)&g->tris, &g->tri_cap, tri_count, 1048576u, sizeof(TriInst));
    }
    uint32_t clip_need = (clips ? clip_count : 0u) + (runs ? run_count : 0u);
    if (clip_need > MAX_CLIPS_CAP) clip_need = MAX_CLIPS_CAP;
    grow_cpu((void **)&g->clips, &g->clip_cap, clip_need, MAX_CLIPS_CAP, sizeof(ClipRect));
    if (runs && run_count > 0u && text_len > 0u) {
        uint64_t rbytes = 0uLL;
        for (uint32_t i = 0u; i < run_count; i++) rbytes += runs[i].byte_len;
        uint32_t g_est = (uint32_t)(rbytes < 65536uLL ? rbytes : 65536uLL);
        grow_cpu((void **)&g->glyphs, &g->glyph_cap, g_est, 65536u, sizeof(GlyphInst));
    }
    if (strokes && stroke_count > g->stroke_cap) {
        grow_cpu((void **)&g->strokes, &g->stroke_cap, stroke_count, 262144u, sizeof(StrokeInst));
    }

    bool fresh = ui_text_begin_frame(g->text);
    uint32_t base_mask[UI_BAND_MASK_WORDS] = { 0 };
    uint32_t ov_mask[UI_BAND_MASK_WORDS] = { 0 };
    uint32_t base_max_band = 0u, ov_max_band = 0u;
    uint32_t prim_base_mask[UI_BAND_MASK_WORDS], prim_ov_mask[UI_BAND_MASK_WORDS];

    uint32_t qn = 0u;
    if (sidebar && g->quad_cap > 0u) {
        QuadInst bg;
        memset(&bg, 0, sizeof(bg));
        float side_h = resolve_viewport_pt(g->height_pt, g->scale, g->target_px_h, (float)g->px_h);
        bg.rect = (blood_f32x4){ 0.0f, 0.0f, sidebar_w_pt, side_h };
        bg.fill = (blood_f16x4){ (_Float16)srgb_to_lin(24), (_Float16)srgb_to_lin(24), (_Float16)srgb_to_lin(26), (_Float16)1.0f };
        g->quads[qn++] = bg;
        ui_band_mask_set(base_mask, 0u);
    }

    uint32_t fb_cn = clips ? (clip_count < g->clip_cap ? clip_count : g->clip_cap) : 0u;
    if (fb_cn > 0u) memcpy(g->clips, clips, (size_t)fb_cn * sizeof(ClipRect));

    uint32_t part_base_q = 0u, ov_q = 0u, base_q_max = 0u, ov_q_max = 0u;
    uint32_t q_cap = (g->quad_cap > qn) ? (g->quad_cap - qn) : 0u;
    ui_partition_quads_banded(quads, quad_count, fb_cn, g->quads + qn, q_cap,
        &part_base_q, &base_q_max, prim_base_mask, &ov_q, &ov_q_max, prim_ov_mask);
    uint32_t base_q = qn + part_base_q;
    qn = base_q + ov_q;
    ui_band_mask_or(base_mask, prim_base_mask);
    ui_band_mask_or(ov_mask, prim_ov_mask);
    if (base_q_max > base_max_band) base_max_band = base_q_max;
    if (ov_q_max > ov_max_band) ov_max_band = ov_q_max;

    uint32_t base_i = 0u, ov_i = 0u, base_i_max = 0u, ov_i_max = 0u;
    ui_partition_images_banded(images, i_need, fb_cn, g->imgs, g->image_cap,
        &base_i, &base_i_max, prim_base_mask, &ov_i, &ov_i_max, prim_ov_mask);
    uint32_t in_n = base_i + ov_i;
    ui_band_mask_or(base_mask, prim_base_mask);
    ui_band_mask_or(ov_mask, prim_ov_mask);
    if (base_i_max > base_max_band) base_max_band = base_i_max;
    if (ov_i_max > ov_max_band) ov_max_band = ov_i_max;

    uint32_t sn = strokes ? (stroke_count < g->stroke_cap ? stroke_count : g->stroke_cap) : 0u;
    uint32_t base_s = 0u, ov_s = 0u, base_s_max = 0u, ov_s_max = 0u;
    bool strokes_sorted = true;
    if (sn > 0u) {
        strokes_sorted = blood_linux_strokes_direct_banded(strokes, sn, stroke_count, g->stroke_cap, fb_cn,
            &base_s, &base_s_max, prim_base_mask, &ov_s_max, prim_ov_mask);
        if (strokes_sorted) {
            ov_s = sn - base_s;
            ui_band_mask_or(base_mask, prim_base_mask);
            ui_band_mask_or(ov_mask, prim_ov_mask);
            if (base_s_max > base_max_band) base_max_band = base_s_max;
            if (ov_s_max > ov_max_band) ov_max_band = ov_s_max;
        } else {
            if (!g->strokes) g->strokes = calloc(g->stroke_cap, sizeof(StrokeInst));
            if (g->strokes) {
                ui_partition_strokes_banded(strokes, stroke_count, fb_cn, g->strokes, g->stroke_cap,
                    &base_s, &base_s_max, prim_base_mask, &ov_s, &ov_s_max, prim_ov_mask);
                sn = base_s + ov_s;
                ui_band_mask_or(base_mask, prim_base_mask);
                ui_band_mask_or(ov_mask, prim_ov_mask);
                if (base_s_max > base_max_band) base_max_band = base_s_max;
                if (ov_s_max > ov_max_band) ov_max_band = ov_s_max;
            } else {
                sn = base_s = ov_s = 0u;
            }
        }
    }

    uint32_t tn = 0u, base_t = 0u, ov_t = 0u, base_t_max = 0u, ov_t_max = 0u;
    if (tris && tri_count > 0u && g->tris) {
        ui_partition_tris_banded(tris, tri_count, fb_cn, g->tris, g->tri_cap,
            &base_t, &base_t_max, prim_base_mask, &ov_t, &ov_t_max, prim_ov_mask);
        tn = base_t + ov_t;
        ui_band_mask_or(base_mask, prim_base_mask);
        ui_band_mask_or(ov_mask, prim_ov_mask);
        if (base_t_max > base_max_band) base_max_band = base_t_max;
        if (ov_t_max > ov_max_band) ov_max_band = ov_t_max;
    }

    uint32_t base_ig_mask[UI_BAND_MASK_WORDS] = { 0 };
    uint32_t ov_ig_mask[UI_BAND_MASK_WORDS] = { 0 };
    uint32_t base_g_mask[UI_BAND_MASK_WORDS] = { 0 };
    uint32_t ov_g_mask[UI_BAND_MASK_WORDS] = { 0 };
    if (runs && run_count > 0u && text_bytes) {
        for (uint32_t i = 0u; i < run_count; i++) {
            uint32_t b = ui_run_band(&runs[i]);
            bool is_ic = i < ic_prefix;
            if ((runs[i].align & UI_RUN_OVERLAY) != 0u) {
                ui_band_mask_set(is_ic ? ov_ig_mask : ov_g_mask, b);
                if (b > ov_max_band) ov_max_band = b;
            } else {
                ui_band_mask_set(is_ic ? base_ig_mask : base_g_mask, b);
                if (b > base_max_band) base_max_band = b;
            }
        }
        ui_band_mask_or(base_mask, base_ig_mask);
        ui_band_mask_or(base_mask, base_g_mask);
        ui_band_mask_or(ov_mask, ov_ig_mask);
        ui_band_mask_or(ov_mask, ov_g_mask);
    }

    uint32_t base_g_first[UI_MAX_DRAW_BAND + 1u], base_g_count[UI_MAX_DRAW_BAND + 1u];
    uint32_t ov_g_first[UI_MAX_DRAW_BAND + 1u], ov_g_count[UI_MAX_DRAW_BAND + 1u];
    uint32_t base_ig_first[UI_MAX_DRAW_BAND + 1u], base_ig_count[UI_MAX_DRAW_BAND + 1u];
    uint32_t ov_ig_first[UI_MAX_DRAW_BAND + 1u], ov_ig_count[UI_MAX_DRAW_BAND + 1u];
    const TextRun *caller_runs = runs ? (runs + ic_prefix) : NULL;
    uint32_t caller_rn = run_count - ic_prefix;
    uint32_t cn, base_g, ov_g, base_ig, ov_ig;
    do {
        cn = fb_cn;
        base_g = blood_linux_shape_layer_glyphs(g->text, caller_runs, caller_rn, text_bytes, text_len, false,
            g->glyphs, 0u, g->glyph_cap, g->clips, &cn, g->clip_cap, fb_cn, base_max_band, base_g_mask,
            base_max_band ? base_g_first : NULL, base_max_band ? base_g_count : NULL);
        ov_g = blood_linux_shape_layer_glyphs(g->text, caller_runs, caller_rn, text_bytes, text_len, true,
            g->glyphs, base_g, g->glyph_cap, g->clips, &cn, g->clip_cap, fb_cn, ov_max_band, ov_g_mask,
            ov_max_band ? ov_g_first : NULL, ov_max_band ? ov_g_count : NULL);
        base_ig = ov_ig = 0u;
        if (ic_prefix > 0u && runs) {
            base_ig = blood_linux_shape_layer_glyphs(g->text, runs, ic_prefix, text_bytes, text_len, false,
                g->glyphs, base_g + ov_g, g->glyph_cap, g->clips, &cn, g->clip_cap, fb_cn, base_max_band, base_ig_mask,
                base_max_band ? base_ig_first : NULL, base_max_band ? base_ig_count : NULL);
            ov_ig = blood_linux_shape_layer_glyphs(g->text, runs, ic_prefix, text_bytes, text_len, true,
                g->glyphs, base_g + ov_g + base_ig, g->glyph_cap, g->clips, &cn, g->clip_cap, fb_cn, ov_max_band, ov_ig_mask,
                ov_max_band ? ov_ig_first : NULL, ov_max_band ? ov_ig_count : NULL);
        }
    } while (!fresh && (fresh = ui_text_begin_frame(g->text)));

    uint32_t gn = base_g + ov_g + base_ig + ov_ig;
    uint32_t upload_cn = cn;
    if (cn < g->prev_clip_count && g->prev_clip_count <= g->clip_cap) {
        memset(g->clips + cn, 0, (size_t)(g->prev_clip_count - cn) * sizeof(ClipRect));
        upload_cn = g->prev_clip_count;
    }

    uint64_t t0 = now_ns();

    // Upload dirty glyph atlas rows (or full atlas right after resume/create).
    uint32_t dy0 = 0u, dy1 = 0u;
    bool take = ui_text_take_dirty(g->text, &dy0, &dy1);
    if (g->atlas_dirty_full) {
        dy0 = 0u; dy1 = UI_ATLAS_DIM;
        take = true;
        g->atlas_dirty_full = false;
    }
    if (take && dy1 > dy0) {
        g_api.glActiveTexture(GL_TEXTURE1);
        g_api.glBindTexture(GL_TEXTURE_2D, g->atlas_tex);
        g_api.glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
        g_api.glPixelStorei(GL_UNPACK_ROW_LENGTH, 0);
        g_api.glTexSubImage2D(GL_TEXTURE_2D, 0, 0, (GLint)dy0, UI_ATLAS_DIM, (GLsizei)(dy1 - dy0),
            GL_RED, GL_UNSIGNED_BYTE, ui_text_atlas(g->text) + (size_t)dy0 * UI_ATLAS_DIM);
    }
    const uint8_t *color_px = ui_text_color_atlas(g->text);
    uint32_t cy0 = 0u, cy1 = 0u;
    bool ctake = color_px && ui_text_take_color_dirty(g->text, &cy0, &cy1);
    if (color_px && (!g->color_atlas_tex || g->color_atlas_dirty_full)) {
        cy0 = 0u; cy1 = UI_COLOR_ATLAS_DIM;
        ctake = true;
        g->color_atlas_dirty_full = false;
    }
    if (ctake && cy1 > cy0) {
        g_api.glActiveTexture(GL_TEXTURE1);
        if (!g->color_atlas_tex) {
            g_api.glGenTextures(1, &g->color_atlas_tex);
            g_api.glBindTexture(GL_TEXTURE_2D, g->color_atlas_tex);
            g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
            g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
            g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_SWIZZLE_R, GL_BLUE);
            g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_SWIZZLE_B, GL_RED);
            g_api.glPixelStorei(GL_UNPACK_ALIGNMENT, 4);
            g_api.glPixelStorei(GL_UNPACK_ROW_LENGTH, 0);
            g_api.glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, UI_COLOR_ATLAS_DIM, UI_COLOR_ATLAS_DIM, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
        } else {
            g_api.glBindTexture(GL_TEXTURE_2D, g->color_atlas_tex);
            g_api.glPixelStorei(GL_UNPACK_ALIGNMENT, 4);
            g_api.glPixelStorei(GL_UNPACK_ROW_LENGTH, 0);
        }
        g_api.glTexSubImage2D(GL_TEXTURE_2D, 0, 0, (GLint)cy0, UI_COLOR_ATLAS_DIM, (GLsizei)(cy1 - cy0),
            GL_RGBA, GL_UNSIGNED_BYTE, color_px + (size_t)cy0 * UI_COLOR_ATLAS_DIM * 4u);
    }

    // Upload clips to RGBA32F texture (2 texels per ClipRect, 256 ClipRects per row).
    if (upload_cn > 0u) {
        ensure_clip_tex(g, upload_cn);
        g_api.glActiveTexture(GL_TEXTURE0);
        g_api.glBindTexture(GL_TEXTURE_2D, g->clip_tex);
        g_api.glPixelStorei(GL_UNPACK_ALIGNMENT, 4);
        g_api.glPixelStorei(GL_UNPACK_ROW_LENGTH, 0);
        uint32_t full_rows = upload_cn >> 8;
        uint32_t rem = upload_cn & 255u;
        if (full_rows > 0u) {
            g_api.glTexSubImage2D(GL_TEXTURE_2D, 0, 0, 0, CLIP_TEX_W, (GLsizei)full_rows,
                GL_RGBA, GL_FLOAT, g->clips);
        }
        if (rem > 0u) {
            g_api.glTexSubImage2D(GL_TEXTURE_2D, 0, 0, (GLint)full_rows, (GLsizei)(rem * 2u), 1,
                GL_RGBA, GL_FLOAT, g->clips + ((size_t)full_rows << 8));
        }
    }
    g->prev_clip_count = cn;

    const StrokeInst *s_src = strokes_sorted ? strokes : g->strokes;
    for (uint32_t k = 0u; k < in_n; k++) {
        uint32_t sl = image_index(g->imgs[k].image);
        if (sl != UINT32_MAX && g->images[sl].atlas_page >= 0) g->imgs[k].uv = thumb_atlas_remap_uv(&g->images[sl], g->imgs[k].uv);
    }
    if (qn) upload_vbo(g->vbo_quad, g->quads, (size_t)qn * sizeof(QuadInst));
    if (tn) upload_vbo(g->vbo_tri, g->tris, (size_t)tn * sizeof(TriInst));
    if (in_n) upload_vbo(g->vbo_image, g->imgs, (size_t)in_n * sizeof(ImageInst));
    if (sn) upload_vbo(g->vbo_stroke, s_src, (size_t)sn * sizeof(StrokeInst));
    if (gn) upload_vbo(g->vbo_glyph, g->glyphs, (size_t)gn * sizeof(GlyphInst));

    compute_px_dims(g, &g->px_w, &g->px_h);
    bool use_fbo = g->headless || g->use_srgb_fbo || g->use_lin_fbo;
    if (use_fbo) {
        if (!ensure_fbo(g, g->px_w, g->px_h)) return 0uLL;
        g_api.glBindFramebuffer(GL_FRAMEBUFFER, g->fbo);
    } else {
        g_api.glBindFramebuffer(GL_FRAMEBUFFER, 0u);
    }
    if (g->has_srgb_ctrl) {
        if (g->srgb_target && !g->use_lin_fbo) g_api.glEnable(GL_FRAMEBUFFER_SRGB_EXT);
        else g_api.glDisable(GL_FRAMEBUFFER_SRGB_EXT);
    }
    g_api.glViewport(0, 0, (GLsizei)g->px_w, (GLsizei)g->px_h);
    g_api.glDisable(GL_DEPTH_TEST);
    g_api.glDisable(GL_CULL_FACE);
    g_api.glDisable(GL_SCISSOR_TEST);
    g_api.glDisable(GL_DITHER);
    if (g->transparent) g_api.glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
    else if (g->theme_light) g_api.glClearColor(srgb_to_lin(236), srgb_to_lin(236), srgb_to_lin(236), 1.0f);
    else g_api.glClearColor(srgb_to_lin(22), srgb_to_lin(22), srgb_to_lin(24), 1.0f);
    g_api.glClear(GL_COLOR_BUFFER_BIT);
    g_api.glEnable(GL_BLEND);
    g_api.glBlendEquation(GL_FUNC_ADD);
    g_api.glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);

    g_api.glActiveTexture(GL_TEXTURE0);
    g_api.glBindTexture(GL_TEXTURE_2D, g->clip_tex);

    draw_layer(g, cn, 0u, base_q, 0u, base_t, 0u, base_i, s_src, 0u, base_s,
        base_g + ov_g, base_ig, 0u, base_g,
        base_max_band, base_mask, base_ig_mask,
        (ic_prefix && base_max_band) ? base_ig_first : NULL, (ic_prefix && base_max_band) ? base_ig_count : NULL,
        base_g_mask,
        base_max_band ? base_g_first : NULL, base_max_band ? base_g_count : NULL);
    draw_layer(g, cn, base_q, ov_q, base_t, ov_t, base_i, ov_i, s_src, base_s, ov_s,
        base_g + ov_g + base_ig, ov_ig, base_g, ov_g,
        ov_max_band, ov_mask, ov_ig_mask,
        (ic_prefix && ov_max_band) ? ov_ig_first : NULL, (ic_prefix && ov_max_band) ? ov_ig_count : NULL,
        ov_g_mask,
        ov_max_band ? ov_g_first : NULL, ov_max_band ? ov_g_count : NULL);

    bool presented = true;
    if (!g->headless) {
        if (g->use_lin_fbo) {
            if (!ensure_blit_prog(g)) return 0uLL;
            g_api.glBindFramebuffer(GL_FRAMEBUFFER, 0u);
            if (g->has_srgb_ctrl) g_api.glDisable(GL_FRAMEBUFFER_SRGB_EXT);
            g_api.glDisable(GL_BLEND);
            g_api.glViewport(0, 0, (GLsizei)g->px_w, (GLsizei)g->px_h);
            g_api.glUseProgram(g->blit_prog);
            g_api.glActiveTexture(GL_TEXTURE0);
            g_api.glBindTexture(GL_TEXTURE_2D, g->fbo_tex);
            g_api.glBindVertexArray(g->vao_blit);
            g_api.glDrawArrays(GL_TRIANGLES, 0, 3);
        } else if (g->use_srgb_fbo) {
            g_api.glBindFramebuffer(GL_READ_FRAMEBUFFER, g->fbo); g_api.glBindFramebuffer(GL_DRAW_FRAMEBUFFER, 0u);
            if (g->has_srgb_ctrl) g_api.glDisable(GL_FRAMEBUFFER_SRGB_EXT);
            g_api.glBlitFramebuffer(0, 0, (GLint)g->px_w, (GLint)g->px_h, 0, 0, (GLint)g->px_w, (GLint)g->px_h, GL_COLOR_BUFFER_BIT, GL_NEAREST);
            g_api.glBindFramebuffer(GL_FRAMEBUFFER, 0u);
        }
        if (g->suspend_snapshot_pending) {
            g->suspend_snapshot_pending = false;
            capture_fb0_to_pending_shm(g);
            teardown_egl_and_gl(g, true);
            presented = true;
        } else {
            presented = g_api.swapBuffers(g->dpy, g->egl_surf) == EGL_TRUE;
            if (presented) g->frames_presented++;
        }
    } else {
        g_api.glFinish();
        g->frames_presented++;
    }
    g->frame_ix++;
    uint64_t t1 = now_ns();
    if (!presented) return 0uLL;
    uint64_t us = t1 > t0 ? (t1 - t0) / 1000uLL : 0uLL;
    return us > 0uLL ? us : 1uLL;
}

uint64_t ui_gpu_read_pixels(UiGpu *g, uint8_t *dst, uint64_t dst_cap) {
    if (!g || !g->active || !g->headless || !g->fbo || g->px_w == 0u || g->px_h == 0u) return 0uLL;
    if (dst_cap == 0uLL) return ((uint64_t)g->px_w << 32) | (uint64_t)g->px_h;
    if (!dst) return 0uLL;
    uint64_t bpr = (uint64_t)g->px_w * 4uLL;
    if ((uint64_t)g->px_h > UINT64_MAX / bpr) return 0uLL;
    uint64_t total = bpr * (uint64_t)g->px_h;
    if (dst_cap < total || total > (uint64_t)SIZE_MAX) return 0uLL;
    uint8_t *tmp = malloc((size_t)total);
    if (!tmp) return 0uLL;
    g_api.makeCurrent(g->dpy, g->egl_surf, g->egl_surf, g->ctx);
    g_api.glBindFramebuffer(GL_FRAMEBUFFER, g->fbo);
    g_api.glPixelStorei(GL_PACK_ALIGNMENT, 4);
    g_api.glReadPixels(0, 0, (GLsizei)g->px_w, (GLsizei)g->px_h, GL_RGBA, GL_UNSIGNED_BYTE, tmp);
    // Flip bottom-up GL RGBA -> top-down tight BGRA matching wgpu_linux.c.
    for (uint32_t y = 0u; y < g->px_h; y++) {
        const uint8_t *sr = tmp + (size_t)(g->px_h - 1u - y) * (size_t)bpr;
        uint8_t *dr = dst + (size_t)y * (size_t)bpr;
        for (uint32_t x = 0u; x < g->px_w; x++) {
            size_t o = (size_t)x * 4u;
            dr[o + 0u] = sr[o + 2u];
            dr[o + 1u] = sr[o + 1u];
            dr[o + 2u] = sr[o + 0u];
            dr[o + 3u] = sr[o + 3u];
        }
    }
    free(tmp);
    return total;
}

bool ui_gpu_save_png(UiGpu *g, const char *path) {
    if (!g || !g->active || !g->headless || !g->fbo || !path || g->px_w == 0u || g->px_h == 0u) return false;
    uint64_t total = (uint64_t)g->px_w * (uint64_t)g->px_h * 4uLL;
    uint8_t *px = malloc((size_t)total);
    if (!px) return false;
    if (ui_gpu_read_pixels(g, px, total) != total) { free(px); return false; }
    bool is_srgb = !g->use_lin_fbo;
    for (size_t i = 0u; i < (size_t)total; i += 4u) {
        uint8_t bl = px[i + 0u], gr = px[i + 1u], r = px[i + 2u], al = px[i + 3u];
        if (al == 0u) {
            px[i + 0u] = px[i + 1u] = px[i + 2u] = px[i + 3u] = 0u;
        } else if (al == 255u && is_srgb) {
            px[i + 0u] = r; px[i + 1u] = gr; px[i + 2u] = bl; px[i + 3u] = 255u;
        } else {
            float af = (float)al / 255.0f;
            float rl = is_srgb ? srgb_to_lin(r) : ((float)r / 255.0f);
            float gl = is_srgb ? srgb_to_lin(gr) : ((float)gr / 255.0f);
            float bll = is_srgb ? srgb_to_lin(bl) : ((float)bl / 255.0f);
            px[i + 0u] = lin_to_srgb_u8(rl / af);
            px[i + 1u] = lin_to_srgb_u8(gl / af);
            px[i + 2u] = lin_to_srgb_u8(bll / af);
            px[i + 3u] = al;
        }
    }
    bool ok = blood_linux_write_png(path, px, g->px_w, g->px_h);
    free(px);
    return ok;
}

void ui_gpu_destroy(UiGpu *g) {
    if (!g) return;
    if (g->active) teardown_egl_and_gl(g, false);
    free(g->pending_shm_px); g->pending_shm_px = NULL;
    for (uint32_t i = 0u; i < MAX_IMAGES + UI_MAX_EXTERNAL; i++) free(g->images[i].saved_rgba);
    if (g->text) {
        blood_linux_measure_forget_text(g->text);
        ui_text_destroy(g->text);
    }
    free(g->quads); free(g->tris); free(g->glyphs); free(g->clips); free(g->strokes); free(g->imgs);
    free(g);
}

#else
#include <errno.h>
UiGpu *ui_gpu_create(const UiSurface *s, uint32_t w, uint32_t h, float sc) { (void)s;(void)w;(void)h;(void)sc; errno=ENOSYS; return NULL; }
UiGpu *ui_gpu_create_lazy(const UiSurface *s, uint32_t w, uint32_t h, float sc) { (void)s;(void)w;(void)h;(void)sc; errno=ENOSYS; return NULL; }
bool ui_gpu_arm_suspend_snapshot(UiGpu *g) { (void)g; return false; }
bool ui_gpu_take_shm_snapshot(UiGpu *g, uint8_t **p, uint32_t *w, uint32_t *h, uint32_t *st) { (void)g;(void)p;(void)w;(void)h;(void)st; return false; }
bool ui_gpu_suspend_to_shm(UiGpu *g, uint8_t **p, uint32_t *w, uint32_t *h, uint32_t *st) { (void)g;(void)p;(void)w;(void)h;(void)st; return false; }
void ui_gpu_trim_scratch(UiGpu *g) { (void)g; }
bool ui_gpu_resume(UiGpu *g) { (void)g; return false; }
bool ui_gpu_is_active(const UiGpu *g) { (void)g; return false; }
uint32_t ui_gpu_max_dim(const UiGpu *g) { (void)g; return UI_MAX_IMAGE_DIM; }
void ui_gpu_enable_transparency(UiGpu *g) { (void)g; }
void ui_gpu_set_theme(UiGpu *g, bool light) { (void)g; (void)light; }
void ui_gpu_resize_px(UiGpu *g, uint32_t w, uint32_t h, uint32_t pw, uint32_t ph, float sc) { (void)g;(void)w;(void)h;(void)pw;(void)ph;(void)sc; }
void ui_gpu_resize(UiGpu *g, uint32_t w, uint32_t h, float sc) { (void)g;(void)w;(void)h;(void)sc; }
void ui_gpu_retire_swapchain(UiGpu *g) { (void)g; }
uint64_t ui_gpu_render_scene(UiGpu *g, const TriInst *t, uint32_t tc, const QuadInst *q, uint32_t qc, const TextRun *r, uint32_t rc, const uint8_t *tb, uint64_t tl, const StrokeInst *st, uint32_t sc, const ImageInst *im, uint32_t ic, const ClipRect *cl, uint32_t cc, float sw) {
    (void)g;(void)t;(void)tc;(void)q;(void)qc;(void)r;(void)rc;(void)tb;(void)tl;(void)st;(void)sc;(void)im;(void)ic;(void)cl;(void)cc;(void)sw; errno=ENOSYS; return 0uLL;
}
bool ui_gpu_register_face(UiGpu *g, uint32_t f, const uint8_t *sp, uint64_t sl, uint32_t w) { (void)g;(void)f;(void)sp;(void)sl;(void)w; errno=ENOSYS; return false; }
uint32_t ui_gpu_upload_image(UiGpu *g, uint32_t im, const uint8_t *rgba, uint64_t l, uint32_t w, uint32_t h) { (void)g;(void)im;(void)rgba;(void)l;(void)w;(void)h; errno=ENOSYS; return 0u; }
void ui_gpu_release_image(UiGpu *g, uint32_t im) { (void)g;(void)im; }
void ui_gpu_set_icon_run_prefix(UiGpu *g, uint32_t c) { (void)g;(void)c; }
UiText *ui_gpu_text(UiGpu *g) { (void)g; return NULL; }
bool ui_gpu_save_png(UiGpu *g, const char *p) { (void)g;(void)p; errno=ENOSYS; return false; }
bool ui_gpu_post_next(UiGpu *g, UiLinuxPostPass fn, void *ctx) { (void)g;(void)fn;(void)ctx; return false; }
uint64_t ui_gpu_read_pixels(UiGpu *g, uint8_t *d, uint64_t c) { (void)g;(void)d;(void)c; errno=ENOSYS; return 0uLL; }
void ui_gpu_destroy(UiGpu *g) { (void)g; }
#endif

