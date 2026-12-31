// Direct single-pass HarfBuzz/FreeType/Fontconfig width measurement for Linux (extracted from
// wgpu_linux.c). Reuses text_linux.c's resolved system-face paths to eliminate duplicate FcInit()
// and 8x FcFontMatch() calls at startup.
#define _POSIX_C_SOURCE 200809L
#include "ui_linux.h"
#include "../ui_ime.h"

#if !defined(UI_LINUX_MEASURE_DIRECT_HB) && UI_LINUX_HAS_TEXT && defined(__has_include)
#  if __has_include(<fontconfig/fontconfig.h>) && __has_include(<ft2build.h>) && \
      __has_include(<hb.h>) && __has_include(<hb-ft.h>)
#    define UI_LINUX_MEASURE_DIRECT_HB 1
#  endif
#endif
#ifndef UI_LINUX_MEASURE_DIRECT_HB
#  define UI_LINUX_MEASURE_DIRECT_HB 0
#endif

#if UI_LINUX_HAS_TEXT
#include <math.h>
#include <string.h>

static uint16_t ui_linux_size_milli(float size_pt) {
    if (!(size_pt > 0.0f) || !isfinite(size_pt)) return 0u;
    if (size_pt >= 1023.984375f) return 65535u;
    long long sm = llround((double)size_pt * 64.0);
    if (sm < 1) sm = 1;
    return (uint16_t)sm;
}

static uint32_t ui_linux_px_q4(uint16_t size_milli, float sc) {
    float pt = (float)size_milli / 64.0f;
    if (pt < 6.0f) pt = 6.0f;
    float q4 = roundf(pt * sc * 4.0f);
    return q4 < 24.0f ? 24u : (q4 > 65535.0f ? 65535u : (uint32_t)q4);
}

static uint64_t ui_measure_fnv1a(const uint8_t *bytes, size_t len) {
    uint64_t hv = 14695981039346656037uLL;
    for (size_t i = 0; i < len; i++) {
        hv = (hv ^ bytes[i]) * 1099511628211uLL;
    }
    return hv == 0uLL ? 1uLL : hv;
}

#define MEASURE_WIDTH_CAP       1024u
#define MEASURE_WIDTH_MAX_BYTES 96u
_Static_assert((MEASURE_WIDTH_CAP & (MEASURE_WIDTH_CAP - 1u)) == 0u, "MEASURE_WIDTH_CAP must be power of two");

typedef struct {
    uint64_t owner_id;
    uint64_t hash;
    float    width_pt;
    uint32_t px_q4;
    uint32_t scale_bits;
    uint16_t size_milli;
    uint8_t  face;
    uint8_t  len;
    bool     used;
    uint8_t  bytes[MEASURE_WIDTH_MAX_BYTES];
} MeasureWidthEntry;

static uint32_t ui_measure_scale_bits(float sc) {
    uint32_t bits = 0u;
    memcpy(&bits, &sc, sizeof(bits));
    return bits;
}

static uint64_t ui_measure_width_hash(
    uint64_t owner_id, const uint8_t *text, size_t text_len,
    uint32_t px_q4, uint32_t scale_bits, uint16_t size_milli, uint8_t face
) {
    uint64_t wh = ui_measure_fnv1a(text, text_len);
    wh = (wh ^ (uint64_t)text_len) * 1099511628211uLL;
    for (uint32_t b = 0u; b < 8u; b++) {
        wh = (wh ^ ((owner_id >> (b * 8u)) & 0xFFuLL)) * 1099511628211uLL;
    }
    for (uint32_t b = 0u; b < 4u; b++) {
        wh = (wh ^ (((uint64_t)px_q4 >> (b * 8u)) & 0xFFuLL)) * 1099511628211uLL;
    }
    for (uint32_t b = 0u; b < 4u; b++) {
        wh = (wh ^ (((uint64_t)scale_bits >> (b * 8u)) & 0xFFuLL)) * 1099511628211uLL;
    }
    wh = (wh ^ (uint64_t)(size_milli & 0xFFu)) * 1099511628211uLL;
    wh = (wh ^ (uint64_t)(size_milli >> 8u)) * 1099511628211uLL;
    wh = (wh ^ (uint64_t)face) * 1099511628211uLL;
    wh = (wh ^ (wh >> 30)) * 0xbf58476d1ce4e5b9uLL;
    wh = (wh ^ (wh >> 27)) * 0x94d049bb133111ebuLL;
    wh ^= wh >> 31;
    return wh == 0uLL ? 1uLL : wh;
}

static uint32_t ui_measure_width_slot(uint64_t wh) {
    return (uint32_t)(wh ^ (wh >> 32)) & (MEASURE_WIDTH_CAP - 1u);
}

static bool ui_measure_width_matches(
    const MeasureWidthEntry *we, uint64_t owner_id, uint64_t wh,
    uint32_t px_q4, uint32_t scale_bits, uint16_t size_milli, uint8_t face,
    const uint8_t *text, size_t text_len
) {
    if (text_len > MEASURE_WIDTH_MAX_BYTES || (!text && text_len > 0u)) return false;
    return we->used && we->owner_id == owner_id && we->hash == wh &&
           we->px_q4 == px_q4 && we->scale_bits == scale_bits &&
           we->size_milli == size_milli && we->face == face &&
           we->len == (uint8_t)text_len &&
           (text_len == 0u || memcmp(we->bytes, text, text_len) == 0);
}

static void ui_measure_width_store(
    MeasureWidthEntry *we, uint64_t owner_id, uint64_t wh, float width_pt,
    uint32_t px_q4, uint32_t scale_bits, uint16_t size_milli, uint8_t face,
    const uint8_t *text, size_t text_len
) {
    if (text_len > MEASURE_WIDTH_MAX_BYTES || (!text && text_len > 0u)) return;
    we->owner_id = owner_id;
    we->hash = wh;
    we->width_pt = width_pt;
    we->px_q4 = px_q4;
    we->scale_bits = scale_bits;
    we->size_milli = size_milli;
    we->face = face;
    we->len = (uint8_t)text_len;
    if (text_len > 0u) memcpy(we->bytes, text, text_len);
    we->used = true;
}

#if UI_LINUX_MEASURE_DIRECT_HB
UI_LINUX_DEP_LIB("harfbuzz");
UI_LINUX_DEP_LIB("fontconfig");
UI_LINUX_DEP_LIB("freetype");
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <strings.h>
#include <fontconfig/fontconfig.h>
#include "fc_linux.h"
#include <ft2build.h>
#include FT_FREETYPE_H
#include <hb.h>
#include <hb-ft.h>
#include "hb_linux.h"

#define MEASURE_PATH_CAP  1024u
#define MEASURE_FONT_CAP  64u
#define MEASURE_REG_CAP   256u
#define MEASURE_FALLBACK_CAP 16u

typedef struct {
    char     path[MEASURE_PATH_CAP];
    uint64_t path_hash;
    int      face_ix;
    bool     set;
} MeasureFaceFile;

typedef struct {
    const UiText   *owner;
    uint64_t        id;
    uint8_t         face;
    bool            used;
    MeasureFaceFile file;
} MeasureRegFace;

typedef struct {
    char       path[MEASURE_PATH_CAP];
    uint64_t   path_hash;
    int        face_ix;
    uint32_t   px_q4;
    FT_Face    ft;
    hb_font_t *hb;
    float      bitmap_scale;
    uint64_t   last_use;
    bool       used;
} MeasureSizedFont;

extern bool blood_linux_fc_find_for_char(uint32_t codepoint, char *out_path, size_t out_path_cap, int *out_index);
extern bool blood_linux_text_get_sys_face(UiText *t, uint32_t slot, char *out_path, size_t out_path_cap, int *out_index);
extern bool blood_linux_text_get_base_fallback(UiText *t, char *out_path, size_t out_path_cap, int *out_index);

typedef struct {
    bool              inited;
    bool              failed;
    bool              fc_inited;
    bool              sys_tried[UI_FACE_USER];
    bool              base_fb_tried;
    bool              emoji_tried;
    FT_Library        ft;
    hb_buffer_t      *buf;
    hb_buffer_t      *emoji_buf;
    MeasureFaceFile   sys_faces[UI_FACE_USER];
    MeasureFaceFile   emoji;
    MeasureFaceFile   fallbacks[MEASURE_FALLBACK_CAP];
    uint32_t          fallback_count;
    MeasureRegFace    reg_faces[MEASURE_REG_CAP];
    MeasureSizedFont  fonts[MEASURE_FONT_CAP];
    uint64_t          clock;
    uint64_t          next_reg_id;
    MeasureWidthEntry widths[MEASURE_WIDTH_CAP];
} UiMeasureCtx;

static pthread_mutex_t g_measure_mu = PTHREAD_MUTEX_INITIALIZER;
static UiMeasureCtx    g_measure = { 0 };

static int ui_measure_fc_weight(uint32_t w) {
    if (w == UI_FACE_LIGHT) return FC_WEIGHT_LIGHT;
    return w == 0u ? FC_WEIGHT_REGULAR : (w == 1u ? FC_WEIGHT_MEDIUM : (w == 2u ? FC_WEIGHT_SEMIBOLD : FC_WEIGHT_BOLD));
}

static bool ui_measure_ensure_fc(void) {
    if (!g_measure.fc_inited) {
        if (!FcInit()) return false;
        g_measure.fc_inited = true;
    }
    return true;
}

static bool ui_measure_fc_find(const char *name, int weight, bool exact, MeasureFaceFile *out) {
    if (!ui_measure_ensure_fc()) return false;
    size_t n = 0u;
    if (!ui_fc_find_family(name, weight, exact, out->path, sizeof(out->path), &out->face_ix, &n)) {
        return false;
    }
    out->path_hash = ui_measure_fnv1a((const uint8_t *)out->path, n);
    out->set = true;
    return true;
}

static bool ui_measure_resolve_spec(FT_Library ft, const char *name, size_t len, uint32_t weight, bool allow_generic, MeasureFaceFile *out) {
    memset(out, 0, sizeof(*out));
    if (memchr(name, '/', len) != NULL) {
        FT_Face probe = NULL;
        if (FT_New_Face(ft, name, 0, &probe) == 0) {
            FT_Done_Face(probe);
            if (len < sizeof(out->path)) {
                memcpy(out->path, name, len);
                out->path[len] = '\0';
                out->path_hash = ui_measure_fnv1a((const uint8_t *)out->path, len);
                out->face_ix = 0;
                out->set = true;
                return true;
            }
        }
        return false;
    }
    if (!ui_measure_ensure_fc()) return false;
    int fw = ui_measure_fc_weight(weight == UI_FACE_LIGHT ? UI_FACE_LIGHT : (weight > 3u ? 3u : weight));
    size_t n = 0u;
    bool ok = allow_generic
        ? ui_fc_resolve_name(name, fw, out->path, sizeof(out->path), &out->face_ix, &n)
        : (ui_fc_find_family(name, fw, true, out->path, sizeof(out->path), &out->face_ix, &n) ||
           ui_fc_find_postscript(name, out->path, sizeof(out->path), &out->face_ix, &n));
    if (ok) {
        out->path_hash = ui_measure_fnv1a((const uint8_t *)out->path, n);
        out->set = true;
    }
    return ok;
}

static const MeasureFaceFile *ui_measure_ensure_sys_face_locked(UiText *t, uint32_t slot) {
    if (slot >= UI_FACE_USER) return NULL;
    if (!g_measure.sys_tried[slot]) {
        g_measure.sys_tried[slot] = true;
        if (slot == UI_FACE_TABULAR_MONO) {
            const MeasureFaceFile *m = ui_measure_ensure_sys_face_locked(t, UI_FACE_MONO);
            if (m) g_measure.sys_faces[slot] = *m;
        } else {
            char path[MEASURE_PATH_CAP];
            int fix = 0;
            if (t && blood_linux_text_get_sys_face(t, slot, path, sizeof(path), &fix)) {
                MeasureFaceFile *ff = &g_measure.sys_faces[slot];
                snprintf(ff->path, sizeof(ff->path), "%s", path);
                ff->path_hash = ui_measure_fnv1a((const uint8_t *)ff->path, strlen(ff->path));
                ff->face_ix = fix;
                ff->set = true;
            } else if (slot == UI_FACE_MONO) {
                ui_measure_fc_find("monospace", FC_WEIGHT_REGULAR, false, &g_measure.sys_faces[slot]);
            } else if (slot == UI_FACE_LIGHT) {
                ui_measure_fc_find("sans-serif", FC_WEIGHT_LIGHT, false, &g_measure.sys_faces[slot]);
            } else if (slot < 4u) {
                ui_measure_fc_find("sans-serif", ui_measure_fc_weight(slot), false, &g_measure.sys_faces[slot]);
            }
        }
    }
    return g_measure.sys_faces[slot].set ? &g_measure.sys_faces[slot] : NULL;
}

static void ui_measure_ensure_base_fallback_locked(UiText *t) {
    if (g_measure.base_fb_tried) return;
    g_measure.base_fb_tried = true;
    if (g_measure.fallback_count > 0u) return;
    char path[MEASURE_PATH_CAP];
    int fix = 0;
    if (t && blood_linux_text_get_base_fallback(t, path, sizeof(path), &fix)) {
        MeasureFaceFile *fb0 = &g_measure.fallbacks[0];
        snprintf(fb0->path, sizeof(fb0->path), "%s", path);
        fb0->path_hash = ui_measure_fnv1a((const uint8_t *)fb0->path, strlen(fb0->path));
        fb0->face_ix = fix;
        fb0->set = true;
        g_measure.fallback_count = 1u;
        return;
    }
    MeasureFaceFile base_fb = { 0 };
    if (ui_measure_fc_find("DejaVu Sans", FC_WEIGHT_REGULAR, true, &base_fb) ||
        ui_measure_fc_find("Noto Sans", FC_WEIGHT_REGULAR, true, &base_fb)) {
        g_measure.fallbacks[0] = base_fb;
        g_measure.fallback_count = 1u;
    } else {
        const MeasureFaceFile *f0 = ui_measure_ensure_sys_face_locked(t, 0u);
        if (f0) {
            g_measure.fallbacks[0] = *f0;
            g_measure.fallback_count = 1u;
        }
    }
}

static bool ui_measure_ensure_init_locked(const UiText *t) {
    (void)t;
    if (g_measure.inited) return !g_measure.failed;
    g_measure.inited = true;
    g_measure.buf = hb_buffer_create();
    g_measure.emoji_buf = hb_buffer_create();
    if (!hb_buffer_allocation_successful(g_measure.buf) ||
        !hb_buffer_allocation_successful(g_measure.emoji_buf) ||
        FT_Init_FreeType(&g_measure.ft) != 0) {
        if (g_measure.buf) { hb_buffer_destroy(g_measure.buf); g_measure.buf = NULL; }
        if (g_measure.emoji_buf) { hb_buffer_destroy(g_measure.emoji_buf); g_measure.emoji_buf = NULL; }
        if (g_measure.ft) { FT_Done_FreeType(g_measure.ft); g_measure.ft = NULL; }
        g_measure.failed = true;
        return false;
    }
    return true;
}

static void ui_measure_ensure_emoji_locked(void) {
    if (g_measure.emoji_tried) return;
    g_measure.emoji_tried = true;
    if (!ui_measure_ensure_fc()) return;
    size_t n = 0u;
    if (ui_fc_find_emoji(g_measure.emoji.path, sizeof(g_measure.emoji.path), &g_measure.emoji.face_ix, &n)) {
        g_measure.emoji.path_hash = ui_measure_fnv1a((const uint8_t *)g_measure.emoji.path, n);
        g_measure.emoji.set = true;
    }
}

static MeasureSizedFont *ui_measure_get_sized_locked(const MeasureFaceFile *ff, uint32_t px_q4) {
    if (!ff || !ff->set) return NULL;
    uint32_t free_ix = MEASURE_FONT_CAP;
    uint32_t cold = MEASURE_FONT_CAP;
    for (uint32_t i = 0; i < MEASURE_FONT_CAP; i++) {
        MeasureSizedFont *e = &g_measure.fonts[i];
        if (e->used && e->px_q4 == px_q4 && e->face_ix == ff->face_ix &&
            e->path_hash == ff->path_hash && strcmp(e->path, ff->path) == 0) {
            e->last_use = ++g_measure.clock;
            return e;
        }
        if (!e->used) {
            if (free_ix == MEASURE_FONT_CAP) free_ix = i;
        } else if (cold == MEASURE_FONT_CAP || e->last_use < g_measure.fonts[cold].last_use) {
            cold = i;
        }
    }
    MeasureSizedFont *slot = &g_measure.fonts[free_ix < MEASURE_FONT_CAP ? free_ix : cold];
    if (slot->used) {
        if (slot->hb) hb_font_destroy(slot->hb);
        if (slot->ft) FT_Done_Face(slot->ft);
        memset(slot, 0, sizeof(*slot));
    }
    FT_Face ft_face = NULL;
    if (FT_New_Face(g_measure.ft, ff->path, ff->face_ix, &ft_face) != 0) return NULL;
    float bitmap_scale = 1.0f;
    if (!ui_ft_set_size(ft_face, px_q4, &bitmap_scale)) {
        FT_Done_Face(ft_face);
        return NULL;
    }
    hb_font_t *hb = hb_ft_font_create_referenced(ft_face);
    if (!hb) {
        FT_Done_Face(ft_face);
        return NULL;
    }
    if (FT_HAS_COLOR(ft_face)) hb_ft_font_set_load_flags(hb, FT_LOAD_COLOR | FT_LOAD_DEFAULT);
    memcpy(slot->path, ff->path, sizeof(slot->path));
    slot->path_hash = ff->path_hash;
    slot->face_ix = ff->face_ix;
    slot->px_q4 = px_q4;
    slot->ft = ft_face;
    slot->hb = hb;
    slot->bitmap_scale = bitmap_scale;
    slot->last_use = ++g_measure.clock;
    slot->used = true;
    return slot;
}

static const MeasureRegFace *ui_measure_find_reg_locked(const UiText *t, uint8_t face) {
    for (uint32_t i = 0u; i < MEASURE_REG_CAP; i++) {
        if (g_measure.reg_faces[i].used &&
            g_measure.reg_faces[i].owner == t &&
            g_measure.reg_faces[i].face == face) {
            return &g_measure.reg_faces[i];
        }
    }
    return NULL;
}

static void ui_measure_clear_widths_for_locked(MeasureWidthEntry *widths, uint64_t owner_id) {
    if (!widths || owner_id == 0uLL) return;
    for (uint32_t i = 0u; i < MEASURE_WIDTH_CAP; i++) {
        if (widths[i].used && widths[i].owner_id == owner_id) {
            widths[i].used = false;
        }
    }
}

__attribute__((visibility("hidden")))
void blood_linux_measure_note_face(const UiText *t, uint32_t face, const uint8_t *spec, uint64_t spec_len, uint32_t weight, bool registered) {
    if (!t || face < UI_FACE_USER || face >= UI_FACE_SLOTS) return;
    pthread_mutex_lock(&g_measure_mu);
    uint32_t slot = MEASURE_REG_CAP;
    uint32_t free_ix = MEASURE_REG_CAP;
    for (uint32_t i = 0; i < MEASURE_REG_CAP; i++) {
        if (g_measure.reg_faces[i].used && g_measure.reg_faces[i].owner == t && g_measure.reg_faces[i].face == (uint8_t)face) {
            slot = i;
            break;
        }
        if (!g_measure.reg_faces[i].used && free_ix == MEASURE_REG_CAP) free_ix = i;
    }
    if (slot < MEASURE_REG_CAP) {
        ui_measure_clear_widths_for_locked(g_measure.widths, g_measure.reg_faces[slot].id);
    }
    if (!registered || !spec || spec_len == 0 || spec_len >= MEASURE_PATH_CAP || memchr(spec, 0, (size_t)spec_len) != NULL) {
        if (slot < MEASURE_REG_CAP) memset(&g_measure.reg_faces[slot], 0, sizeof(g_measure.reg_faces[slot]));
        pthread_mutex_unlock(&g_measure_mu);
        return;
    }
    if (ui_measure_ensure_init_locked(t)) {
        char name[MEASURE_PATH_CAP];
        memcpy(name, spec, (size_t)spec_len);
        name[spec_len] = '\0';
        MeasureFaceFile ff;
        if (ui_measure_resolve_spec(g_measure.ft, name, (size_t)spec_len, weight, false, &ff)) {
            uint32_t dst_ix = slot < MEASURE_REG_CAP ? slot : free_ix;
            if (dst_ix < MEASURE_REG_CAP) {
                uint64_t id = ++g_measure.next_reg_id;
                if (id == 0uLL) id = ++g_measure.next_reg_id;
                g_measure.reg_faces[dst_ix].owner = t;
                g_measure.reg_faces[dst_ix].id = id;
                g_measure.reg_faces[dst_ix].face = (uint8_t)face;
                g_measure.reg_faces[dst_ix].used = true;
                g_measure.reg_faces[dst_ix].file = ff;
            }
        } else if (slot < MEASURE_REG_CAP) {
            memset(&g_measure.reg_faces[slot], 0, sizeof(g_measure.reg_faces[slot]));
        }
    }
    pthread_mutex_unlock(&g_measure_mu);
}

__attribute__((visibility("hidden")))
void blood_linux_measure_forget_text(const UiText *t) {
    if (!t) return;
    pthread_mutex_lock(&g_measure_mu);
    for (uint32_t i = 0; i < MEASURE_REG_CAP; i++) {
        if (g_measure.reg_faces[i].used && g_measure.reg_faces[i].owner == t) {
            ui_measure_clear_widths_for_locked(g_measure.widths, g_measure.reg_faces[i].id);
            memset(&g_measure.reg_faces[i], 0, sizeof(g_measure.reg_faces[i]));
        }
    }
    pthread_mutex_unlock(&g_measure_mu);
}

static bool ui_measure_resolve_fallback_adv_locked(UiText *t, uint32_t codepoint, uint32_t px_q4, double *out_adv_px) {
    if (codepoint == 0u || codepoint > 0x10FFFFu) return false;
    ui_measure_ensure_base_fallback_locked(t);
    for (uint32_t k = 0u; k < g_measure.fallback_count; k++) {
        MeasureSizedFont *fb = ui_measure_get_sized_locked(&g_measure.fallbacks[k], px_q4);
        if (!fb || !fb->used) continue;
        FT_UInt fg = FT_Get_Char_Index(fb->ft, codepoint);
        if (fg != 0u && FT_Load_Glyph(fb->ft, fg, FT_LOAD_DEFAULT | FT_LOAD_TARGET_LIGHT) == 0) {
            *out_adv_px = (double)fb->ft->glyph->advance.x / 64.0;
            return true;
        }
    }
    if (g_measure.fallback_count >= MEASURE_FALLBACK_CAP) return false;
    MeasureFaceFile found = { 0 };
    if (!blood_linux_fc_find_for_char(codepoint, found.path, sizeof(found.path), &found.face_ix)) {
        return false;
    }
    found.path_hash = ui_measure_fnv1a((const uint8_t *)found.path, strlen(found.path));
    found.set = true;
    for (uint32_t k = 0u; k < g_measure.fallback_count; k++) {
        if (g_measure.fallbacks[k].face_ix == found.face_ix &&
            g_measure.fallbacks[k].path_hash == found.path_hash &&
            strcmp(g_measure.fallbacks[k].path, found.path) == 0) {
            return false;
        }
    }
    uint32_t slot = g_measure.fallback_count;
    g_measure.fallbacks[slot] = found;
    g_measure.fallback_count++;
    for (uint32_t i = 0u; i < MEASURE_WIDTH_CAP; i++) g_measure.widths[i].used = false;
    MeasureSizedFont *fb = ui_measure_get_sized_locked(&g_measure.fallbacks[slot], px_q4);
    if (!fb || !fb->used) return false;
    FT_UInt fg = FT_Get_Char_Index(fb->ft, codepoint);
    if (fg != 0u && FT_Load_Glyph(fb->ft, fg, FT_LOAD_DEFAULT | FT_LOAD_TARGET_LIGHT) == 0) {
        *out_adv_px = ((double)fb->ft->glyph->advance.x / 64.0) * (double)fb->bitmap_scale;
        return true;
    }
    return false;
}

float ui_text_measure(
    UiText *t, float scale, const uint8_t *text, uint64_t text_len,
    float size_pt, uint32_t weight, const uint8_t *family, uint64_t family_len
) {
    if (!t || !text || text_len == 0 || text_len > 1048576u || !isfinite(size_pt) || !(size_pt > 0.0f)) {
        return 0.0f;
    }
    float sc = (isfinite(scale) && scale >= 0.25f) ? scale : 1.0f;
    uint16_t size_milli = ui_linux_size_milli(size_pt);
    if (size_milli == 0u) return 0.0f;
    uint32_t px_q4 = ui_linux_px_q4(size_milli, sc);
    uint8_t face = (uint8_t)(weight < UI_FACE_SLOTS ? weight : 0u);
    bool custom_family = family != NULL && family_len > 0 && family_len < MEASURE_PATH_CAP &&
                         memchr(family, 0, (size_t)family_len) == NULL;

    uint32_t scale_bits = ui_measure_scale_bits(sc);
    uint64_t owner_id = 0uLL;
    uint64_t wh = 0uLL;
    uint32_t wslot = 0u;
    bool cacheable = !custom_family && text_len <= MEASURE_WIDTH_MAX_BYTES;

    pthread_mutex_lock(&g_measure_mu);
    const MeasureRegFace *reg = (!custom_family && face >= UI_FACE_USER)
        ? ui_measure_find_reg_locked(t, face) : NULL;
    if (cacheable) {
        owner_id = reg ? reg->id : 0uLL;
        wh = ui_measure_width_hash(owner_id, text, (size_t)text_len, px_q4, scale_bits, size_milli, face);
        wslot = ui_measure_width_slot(wh);
        const MeasureWidthEntry *we = &g_measure.widths[wslot];
        if (ui_measure_width_matches(we, owner_id, wh, px_q4, scale_bits, size_milli, face, text, (size_t)text_len)) {
            float cached = we->width_pt;
            pthread_mutex_unlock(&g_measure_mu);
            return cached;
        }
    }
    if (!ui_measure_ensure_init_locked(t)) {
        pthread_mutex_unlock(&g_measure_mu);
        return 0.0f;
    }

    MeasureFaceFile custom_ff;
    const MeasureFaceFile *ff = NULL;
    if (custom_family) {
        char fname[MEASURE_PATH_CAP];
        memcpy(fname, family, (size_t)family_len);
        fname[family_len] = '\0';
        uint32_t cw = weight == UI_FACE_LIGHT ? UI_FACE_LIGHT : (weight <= 3u ? weight : 0u);
        if (ui_measure_resolve_spec(g_measure.ft, fname, (size_t)family_len, cw, true, &custom_ff)) {
            ff = &custom_ff;
        }
    }
    if (!ff) {
        if (face >= UI_FACE_USER) {
            if (custom_family) reg = ui_measure_find_reg_locked(t, face);
            if (reg) ff = &reg->file;
        } else {
            ff = ui_measure_ensure_sys_face_locked(t, face);
        }
        if (!ff) ff = ui_measure_ensure_sys_face_locked(t, 0u);
    }

    uint32_t fb_count_before = g_measure.fallback_count;
    MeasureSizedFont *f = ui_measure_get_sized_locked(ff, px_q4);
    if (!f) {
        pthread_mutex_unlock(&g_measure_mu);
        return 0.0f;
    }

    ui_hb_shape_utf8(f->hb, f->ft, g_measure.buf, text, (uint32_t)text_len);
    unsigned int count = 0;
    const hb_glyph_info_t *info = hb_buffer_get_glyph_infos(g_measure.buf, &count);
    const hb_glyph_position_t *pos = hb_buffer_get_glyph_positions(g_measure.buf, &count);
    uint32_t tlen = (uint32_t)text_len;
    MeasureSizedFont *ef = NULL;
    bool ef_tried = false;
    bool has_emoji = false;
    for (uint32_t bi = 0u; bi < tlen; bi++) {
        if (text[bi] >= 0x80u) {
            ui_measure_ensure_emoji_locked();
            has_emoji = g_measure.emoji.set && g_measure.emoji_buf != NULL;
            break;
        }
    }
    uint32_t failed_emoji_start = 0u;
    uint32_t failed_emoji_end = 0u;
    double w_px = 0.0;
    for (unsigned int i = 0; i < count; ) {
        uint32_t cl = info[i].cluster;
        uint8_t ch = cl < tlen ? text[cl] : 0u;
        if (ch == '\t' || ch == '\r' || ch == '\n') {
            if (ch == '\t') {
                hb_codepoint_t sg = 0;
                if (hb_font_get_nominal_glyph(f->hb, ' ', &sg) && sg != 0) {
                    w_px += ((double)hb_font_get_glyph_h_advance(f->hb, sg) / 64.0) * (double)f->bitmap_scale;
                } else {
                    double sp_adv = 0.0;
                    if (ui_measure_resolve_fallback_adv_locked(t, ' ', px_q4, &sp_adv)) {
                        w_px += sp_adv;
                    }
                }
            }
            i++;
            continue;
        }
        if (has_emoji && !(cl >= failed_emoji_start && cl < failed_emoji_end)) {
            uint32_t b1 = ui_emoji_span_end(text, tlen, cl, info[i].codepoint == 0u);
            uint32_t next_off = ui_utf8_next_off(text, tlen, cl);
            bool ltr_ok = i == 0u || info[i - 1u].cluster <= cl;
            if (b1 > cl && (b1 == next_off || ltr_ok)) {
                if (!ef_tried) {
                    ef_tried = true;
                    f->last_use = ++g_measure.clock;
                    ef = ui_measure_get_sized_locked(&g_measure.emoji, px_q4);
                    if (ef && !FT_HAS_COLOR(ef->ft)) ef = NULL;
                }
                if (ef) {
                    ui_hb_shape_utf8(ef->hb, ef->ft, g_measure.emoji_buf, text + cl, b1 - cl);
                    unsigned int en = 0;
                    const hb_glyph_info_t *ei = hb_buffer_get_glyph_infos(g_measure.emoji_buf, &en);
                    const hb_glyph_position_t *ep = hb_buffer_get_glyph_positions(g_measure.emoji_buf, &en);
                    uint32_t fail_end = ui_emoji_shape_fail_end(ei, en, text + cl, b1 - cl);
                    if (fail_end == 0u) {
                        for (unsigned int k = 0; k < en; k++) {
                            if (ei[k].codepoint != 0u) {
                                w_px += ((double)ep[k].x_advance / 64.0) * (double)ef->bitmap_scale;
                            }
                        }
                        i++;
                        while (i < count && info[i].cluster >= cl && info[i].cluster < b1) i++;
                        continue;
                    }
                    failed_emoji_start = cl;
                    failed_emoji_end = cl + fail_end;
                }
            }
        }
        if (info[i].codepoint == 0u) {
            uint32_t cp = ui_utf8_scalar_at(text, tlen, cl);
            if (ui_is_emoji_ignorable(cp)) {
                i++;
                continue;
            }
            double fb_adv = 0.0;
            if (ui_measure_resolve_fallback_adv_locked(t, cp, px_q4, &fb_adv)) {
                w_px += fb_adv;
                i++;
                continue;
            }
        }
        w_px += ((double)pos[i].x_advance / 64.0) * (double)f->bitmap_scale;
        i++;
    }
    float out_pt = w_px > 0.0 ? (float)(w_px / (double)sc) : 0.0f;
    if (cacheable && fb_count_before == g_measure.fallback_count) {
        ui_measure_width_store(
            &g_measure.widths[wslot], owner_id, wh, out_pt,
            px_q4, scale_bits, size_milli, face, text, (size_t)text_len
        );
    }
    pthread_mutex_unlock(&g_measure_mu);
    return out_pt;
}

#else
__attribute__((visibility("hidden")))
void blood_linux_measure_note_face(const UiText *t, uint32_t face, const uint8_t *spec, uint64_t spec_len, uint32_t weight, bool registered) {
    (void)t; (void)face; (void)spec; (void)spec_len; (void)weight; (void)registered;
}
__attribute__((visibility("hidden")))
void blood_linux_measure_forget_text(const UiText *t) { (void)t; }

typedef struct {
    const UiText *owners[UI_MAX_WINDOWS];
    uint64_t      ids[UI_MAX_WINDOWS];
    uint32_t      next_slot;
    uint64_t      next_id;
} MeasureMockOwners;

static MeasureWidthEntry g_mock_widths[MEASURE_WIDTH_CAP] = { 0 };
static MeasureMockOwners g_mock_owners = { 0 };

static uint64_t ui_measure_mock_owner_id(MeasureMockOwners *tab, const UiText *t) {
    for (uint32_t i = 0u; i < UI_MAX_WINDOWS; i++) {
        if (tab->ids[i] != 0uLL && tab->owners[i] == t) return tab->ids[i];
    }
    uint32_t dst = tab->next_slot % UI_MAX_WINDOWS;
    tab->next_slot = (dst + 1u) % UI_MAX_WINDOWS;
    uint64_t id = ++tab->next_id;
    if (id == 0uLL) id = ++tab->next_id;
    tab->owners[dst] = t;
    tab->ids[dst] = id;
    return id;
}

static uint32_t ui_linux_utf8_scalars(const uint8_t *s, uint64_t len) {
    uint32_t n = 0;
    for (uint64_t i = 0; i < len; i++) {
        if ((s[i] & 0xC0u) != 0x80u) n++;
    }
    return n;
}

static bool ui_linux_measure_visible(
    UiText *t, float sc, uint8_t face, uint16_t size_milli,
    const uint8_t *s, uint32_t len, float *out_pt
) {
    uint16_t eff_sm = size_milli < 384u ? 384u : size_milli;
    float real_pt = (float)eff_sm / 64.0f;
    double need_w = (double)len * (double)real_pt * 2.0 + 512.0;
    float box_w = need_w > 1048576.0 ? 1048576.0f : (float)need_w;
    float box_h = real_pt * 1.5f;
    float q_pt = 0.25f / sc;
    double sum_lead = 0.0;
    double sum_trail = 0.0;
    for (uint32_t k = 0; k < 4u; k++) {
        TextRun tr;
        memset(&tr, 0, sizeof(tr));
        tr.rect = (blood_f32x4){ (float)k * q_pt, 0.0f, box_w, box_h };
        tr.byte_off = 0u;
        tr.byte_len = len;
        tr.size_milli = eff_sm;
        tr.rgba[3] = 255u;
        tr.face = face;
        tr.align = 0u;
        tr.loose = 1.0f;
        GlyphInst gi;
        memset(&gi, 0, sizeof(gi));
        ClipRect dummy_clip;
        uint32_t dummy_cn = 0u;
        uint32_t wrote = ui_text_shape(t, &tr, 1u, s, len, false, &gi, 0u, 1u, &dummy_clip, &dummy_cn, 1u, 0u);
        if (wrote == 0u && k == 0u) {
            ui_text_begin_frame(t);
            dummy_cn = 0u;
            wrote = ui_text_shape(t, &tr, 1u, s, len, false, &gi, 0u, 1u, &dummy_clip, &dummy_cn, 1u, 0u);
        }
        if (wrote == 0u) return false;
        sum_lead += (double)gi.pos[0];
        tr.align = 2u;
        GlyphInst gi_r;
        memset(&gi_r, 0, sizeof(gi_r));
        dummy_cn = 0u;
        if (ui_text_shape(t, &tr, 1u, s, len, false, &gi_r, 0u, 1u, &dummy_clip, &dummy_cn, 1u, 0u) == 0u) return false;
        sum_trail += (double)gi_r.pos[0];
    }
    double tw_px = (double)box_w * (double)sc - 0.25 * (sum_trail - sum_lead);
    double w_pt = tw_px / (double)sc;
    *out_pt = w_pt > 0.0 ? (float)w_pt : 0.0f;
    return true;
}

float ui_text_measure(
    UiText *t, float scale, const uint8_t *text, uint64_t text_len,
    float size_pt, uint32_t weight, const uint8_t *family, uint64_t family_len
) {
    if (!t || !text || text_len == 0 || text_len > 1048576u || !isfinite(size_pt) || !(size_pt > 0.0f)) return 0.0f;
    float sc = (isfinite(scale) && scale >= 0.25f) ? scale : 1.0f;
    uint16_t size_milli = ui_linux_size_milli(size_pt);
    if (size_milli == 0u) return 0.0f;
    if (size_milli < 384u) size_milli = 384u;
    uint8_t face = (uint8_t)(weight < UI_FACE_SLOTS ? weight : 0u);
    if (family && family_len == 9u && memcmp(family, "monospace", 9u) == 0) face = UI_FACE_MONO;
    uint32_t px_q4 = ui_linux_px_q4(size_milli, sc);
    uint32_t scale_bits = ui_measure_scale_bits(sc);
    uint64_t owner_id = 0uLL, wh = 0uLL;
    uint32_t wslot = 0u;
    if (text_len <= MEASURE_WIDTH_MAX_BYTES) {
        owner_id = ui_measure_mock_owner_id(&g_mock_owners, t);
        wh = ui_measure_width_hash(owner_id, text, (size_t)text_len, px_q4, scale_bits, size_milli, face);
        wslot = ui_measure_width_slot(wh);
        const MeasureWidthEntry *we = &g_mock_widths[wslot];
        if (ui_measure_width_matches(we, owner_id, wh, px_q4, scale_bits, size_milli, face, text, (size_t)text_len)) {
            return we->width_pt;
        }
    }
    float out_pt = 0.0f;
    if (!ui_linux_measure_visible(t, sc, face, size_milli, text, (uint32_t)text_len, &out_pt)) {
        static const uint8_t ii[2] = { 'I', 'I' };
        float w_ii = 0.0f;
        if (!ui_linux_measure_visible(t, sc, face, size_milli, ii, 2u, &w_ii)) return 0.0f;
        if (text_len <= 256u) {
            uint8_t bracket[260];
            bracket[0] = 'I';
            memcpy(bracket + 1, text, (size_t)text_len);
            bracket[text_len + 1] = 'I';
            float w_br = 0.0f;
            if (!ui_linux_measure_visible(t, sc, face, size_milli, bracket, (uint32_t)text_len + 2u, &w_br)) return 0.0f;
            out_pt = w_br > w_ii ? (w_br - w_ii) : 0.0f;
        } else {
            static const uint8_t isi[3] = { 'I', ' ', 'I' };
            float w_isi = 0.0f;
            if (!ui_linux_measure_visible(t, sc, face, size_milli, isi, 3u, &w_isi) || !(w_isi > w_ii)) return 0.0f;
            out_pt = (w_isi - w_ii) * (float)ui_linux_utf8_scalars(text, text_len);
        }
    }
    if (text_len <= MEASURE_WIDTH_MAX_BYTES) {
        ui_measure_width_store(
            &g_mock_widths[wslot], owner_id, wh, out_pt,
            px_q4, scale_bits, size_milli, face, text, (size_t)text_len
        );
    }
    return out_pt;
}
#endif
#else
#include <errno.h>
__attribute__((visibility("hidden")))
void blood_linux_measure_note_face(const UiText *t, uint32_t face, const uint8_t *spec, uint64_t spec_len, uint32_t weight, bool registered) {
    (void)t; (void)face; (void)spec; (void)spec_len; (void)weight; (void)registered;
}
__attribute__((visibility("hidden")))
void blood_linux_measure_forget_text(const UiText *t) { (void)t; }

float ui_text_measure(
    UiText *t, float scale, const uint8_t *text, uint64_t text_len,
    float size_pt, uint32_t weight, const uint8_t *family, uint64_t family_len
) {
    (void)t; (void)scale; (void)text; (void)text_len;
    (void)size_pt; (void)weight; (void)family; (void)family_len;
    errno = ENOSYS;
    return 0.0f;
}
#endif

#include "../ui_clips.h"
#include <stdio.h>
#include <stdlib.h>
__attribute__((visibility("hidden")))
bool blood_linux_strokes_direct_banded(
    const StrokeInst *strokes, uint32_t sn, uint64_t stroke_count, uint32_t cap, uint32_t fb_cn,
    uint32_t *out_base, uint32_t *out_base_max_band, uint32_t base_mask[UI_BAND_MASK_WORDS],
    uint32_t *out_ov_max_band, uint32_t ov_mask[UI_BAND_MASK_WORDS]
) {
    uint32_t bm[UI_BAND_MASK_WORDS] = { 0 };
    uint32_t om[UI_BAND_MASK_WORDS] = { 0 };
    bool seen_ov = false;
    uint32_t base = 0u, base_max = 0u, ov_max = 0u, prev_b = 0u;
    for (uint32_t i = 0u; i < sn; i++) {
        if (!clip_ok(strokes[i].meta[0], fb_cn)) return false;
        uint32_t b = ui_stroke_band(&strokes[i]);
        if ((strokes[i].meta[2] & UI_STROKE_OVERLAY) != 0u) {
            if (!seen_ov) { seen_ov = true; prev_b = 0u; }
            if (b < prev_b) return false;
            prev_b = b;
            if (b > ov_max) ov_max = b;
            ui_band_mask_set(om, b);
        } else if (seen_ov) {
            return false;
        } else {
            if (b < prev_b) return false;
            prev_b = b;
            if (b > base_max) base_max = b;
            ui_band_mask_set(bm, b);
            base++;
        }
    }
    if (seen_ov && stroke_count > cap) return false;
    memcpy(base_mask, bm, sizeof(bm));
    memcpy(ov_mask, om, sizeof(om));
    *out_base = base;
    *out_base_max_band = base_max;
    *out_ov_max_band = ov_max;
    return true;
}

__attribute__((visibility("hidden")))
uint32_t blood_linux_shape_layer_glyphs(
    UiText *text, const TextRun *runs, uint32_t run_count,
    const uint8_t *text_bytes, uint64_t text_len, bool overlay,
    GlyphInst *glyphs, uint32_t start, uint32_t glyph_cap,
    ClipRect *clips, uint32_t *cn, uint32_t clip_cap, uint32_t fb_cn,
    uint32_t max_band, const uint32_t g_mask[UI_BAND_MASK_WORDS],
    uint32_t *g_first, uint32_t *g_count
) {
    if (max_band == 0u) {
        return ui_text_shape(text, runs, run_count, text_bytes, text_len, overlay,
            glyphs, start, glyph_cap, clips, cn, clip_cap, fb_cn);
    }
    memset(g_first, 0, (UI_MAX_DRAW_BAND + 1u) * sizeof(uint32_t));
    memset(g_count, 0, (UI_MAX_DRAW_BAND + 1u) * sizeof(uint32_t));
    uint32_t total = 0u;
    for (uint32_t b = ui_band_mask_next(g_mask, 0u); b <= UI_MAX_DRAW_BAND; b = ui_band_mask_next(g_mask, b + 1u)) {
        uint32_t pos = start + total;
        g_first[b] = pos;
        if (pos >= glyph_cap) break;
        uint32_t wrote = ui_text_shape_band(text, runs, run_count, text_bytes, text_len, overlay,
            glyphs, pos, glyph_cap, clips, cn, clip_cap, fb_cn, (int32_t)b);
        if (wrote > glyph_cap - pos) wrote = glyph_cap - pos;
        g_count[b] = wrote;
        total += wrote;
    }
    return total;
}


// ---- Zero-dep PNG writer (identical to wgpu_linux.c) ----
static uint32_t crc32_of(uint32_t crc, const uint8_t *p, size_t n) {
    crc = ~crc;
    for (size_t i = 0; i < n; i++) {
        crc ^= p[i];
        for (int k = 0; k < 8; k++) crc = (crc >> 1) ^ (0xEDB88320u & (0u - (crc & 1u)));
    }
    return ~crc;
}
static void put_be32(uint8_t *p, uint32_t v) {
    p[0] = (uint8_t)(v >> 24); p[1] = (uint8_t)(v >> 16); p[2] = (uint8_t)(v >> 8); p[3] = (uint8_t)v;
}
static bool write_chunk(FILE *fp, const char *type, const uint8_t *data, uint32_t len) {
    uint8_t head[8], tail[4];
    put_be32(head, len); memcpy(head + 4, type, 4);
    put_be32(tail, crc32_of(crc32_of(0, head + 4, 4), data, len));
    return fwrite(head, 1, 8, fp) == 8 && (len == 0 || fwrite(data, 1, len, fp) == len) && fwrite(tail, 1, 4, fp) == 4;
}
typedef struct { uint8_t *out; size_t cap, len; uint32_t bits, nbits; bool full; } PngBitW;
static void png_bw_put(PngBitW *bw, uint32_t val, uint32_t n) {
    if (bw->full) return;
    bw->bits |= val << bw->nbits; bw->nbits += n;
    while (bw->nbits >= 8u) {
        if (bw->len >= bw->cap) { bw->full = true; bw->nbits = bw->bits = 0u; return; }
        bw->out[bw->len++] = (uint8_t)bw->bits; bw->bits >>= 8u; bw->nbits -= 8u;
    }
}
static void png_bw_huff(PngBitW *bw, uint32_t code, uint32_t n) {
    uint32_t rev = 0u;
    for (uint32_t i = 0u; i < n; i++) rev = (rev << 1u) | ((code >> i) & 1u);
    png_bw_put(bw, rev, n);
}
static void png_bw_sym(PngBitW *bw, uint32_t sym) {
    if (sym <= 143u) png_bw_huff(bw, 0x30u + sym, 8u);
    else if (sym <= 255u) png_bw_huff(bw, 0x190u + (sym - 144u), 9u);
    else if (sym <= 279u) png_bw_huff(bw, sym - 256u, 7u);
    else png_bw_huff(bw, 0xC0u + (sym - 280u), 8u);
}
static uint32_t adler32_of(const uint8_t *p, size_t n) {
    uint32_t a = 1u, b = 0u;
    for (size_t i = 0u; i < n; ) {
        size_t chunk = (n - i > 5552u) ? 5552u : (n - i);
        for (size_t k = 0u; k < chunk; k++) { a += p[i + k]; b += a; }
        a %= 65521u; b %= 65521u; i += chunk;
    }
    return (b << 16u) | a;
}
static size_t zlib_deflate_fixed(const uint8_t *src, size_t n, uint8_t *out, size_t cap, uint32_t adler) {
    static const uint16_t lbase[29] = { 3,4,5,6,7,8,9,10,11,13,15,17,19,23,27,31,35,43,51,59,67,83,99,115,131,163,195,227,258 };
    static const uint8_t  lext[29]  = { 0,0,0,0,0,0,0,0,1,1,1,1,2,2,2,2,3,3,3,3,4,4,4,4,5,5,5,5,0 };
    static const uint16_t dbase[30] = { 1,2,3,4,5,7,9,13,17,25,33,49,65,97,129,193,257,385,513,769,1025,1537,2049,3073,4097,6145,8193,12289,16385,24577 };
    static const uint8_t  dext[30]  = { 0,0,0,0,1,1,2,2,3,3,4,4,5,5,6,6,7,7,8,8,9,9,10,10,11,11,12,12,13,13 };
    if (cap < 10u) return 0u;
    uint32_t *ht = calloc(16384u, sizeof(uint32_t));
    if (!ht) return 0u;
    out[0] = 0x78u; out[1] = 0x01u;
    PngBitW bw = { .out = out + 2, .cap = cap - 6u };
    png_bw_put(&bw, 3u, 3u);
    for (size_t i = 0u; i < n && !bw.full; ) {
        size_t best_len = 0u, best_dist = 0u;
        if (i + 3u <= n) {
            uint32_t h = (((uint32_t)src[i] << 16u) | ((uint32_t)src[i + 1u] << 8u) | src[i + 2u]) * 0x1E35A7BDu >> 18u;
            uint32_t prev1 = ht[h & 16383u];
            ht[h & 16383u] = (uint32_t)(i + 1u);
            if (prev1 > 0u) {
                size_t p = (size_t)(prev1 - 1u), dist = i - p;
                if (dist >= 1u && dist <= 32768u && src[p] == src[i] && src[p + 1u] == src[i + 1u] && src[p + 2u] == src[i + 2u]) {
                    size_t lim = (n - i > 258u) ? 258u : (n - i), ml = 3u;
                    while (ml < lim && src[p + ml] == src[i + ml]) ml++;
                    best_len = ml; best_dist = dist;
                }
            }
        }
        if (best_len >= 3u) {
            uint32_t li = 0u, di = 0u;
            while (li < 28u && best_len >= (size_t)lbase[li + 1u]) li++;
            png_bw_sym(&bw, 257u + li);
            if (lext[li]) png_bw_put(&bw, (uint32_t)(best_len - lbase[li]), lext[li]);
            while (di < 29u && best_dist >= (size_t)dbase[di + 1u]) di++;
            png_bw_huff(&bw, di, 5u);
            if (dext[di]) png_bw_put(&bw, (uint32_t)(best_dist - dbase[di]), dext[di]);
            i += best_len;
        } else {
            png_bw_sym(&bw, src[i++]);
        }
    }
    free(ht);
    png_bw_sym(&bw, 256u);
    if (bw.nbits > 0u) png_bw_put(&bw, 0u, 8u - bw.nbits);
    if (bw.full) return 0u;
    size_t total = 2u + bw.len;
    put_be32(out + total, adler);
    return total + 4u;
}
__attribute__((visibility("hidden")))
bool blood_linux_write_png(const char *path, const uint8_t *rgba, uint32_t w, uint32_t h) {
    if (!path || !rgba || w == 0u || h == 0u || (size_t)w > (SIZE_MAX - 1u) / 4u) return false;
    size_t bpr = (size_t)w * 4u, row = bpr + 1u;
    if ((size_t)h > SIZE_MAX / row) return false;
    size_t raw_len = row * (size_t)h;
    if (raw_len > 0x7FFFFFFFu) return false;
    size_t z_cap = 2u + raw_len + ((raw_len + 65534u) / 65535u) * 5u + 4u;
    uint8_t *raw = malloc(raw_len), *z = malloc(z_cap);
    if (!raw || !z) { free(raw); free(z); return false; }
    for (uint32_t y = 0u; y < h; y++) {
        uint8_t *dst = raw + (size_t)y * row;
        const uint8_t *src = rgba + (size_t)y * bpr;
        dst[0] = 1u;
        for (size_t x = 0u; x < bpr; x++) dst[1u + x] = (uint8_t)(src[x] - (x >= 4u ? src[x - 4u] : 0u));
    }
    uint32_t adler = adler32_of(raw, raw_len);
    size_t o = zlib_deflate_fixed(raw, raw_len, z, z_cap, adler);
    if (o == 0u) {
        z[0] = 0x78u; z[1] = 0x01u; o = 2u;
        for (size_t left = raw_len, pos = 0u; left > 0u; ) {
            uint16_t n = (uint16_t)(left > 65535u ? 65535u : left), nn = (uint16_t)~n;
            z[o++] = left <= 65535u ? 1u : 0u;
            z[o++] = (uint8_t)n; z[o++] = (uint8_t)(n >> 8u);
            z[o++] = (uint8_t)nn; z[o++] = (uint8_t)(nn >> 8u);
            memcpy(z + o, raw + pos, n); o += n; pos += n; left -= n;
        }
        put_be32(z + o, adler); o += 4u;
    }
    free(raw);
    FILE *fp = fopen(path, "wb");
    bool ok = fp != NULL;
    if (ok) {
        static const uint8_t sig[8] = { 0x89, 'P', 'N', 'G', '\r', '\n', 0x1A, '\n' };
        static const uint8_t srgb_intent[1] = { 0 };
        uint8_t ihdr[13];
        put_be32(ihdr, w); put_be32(ihdr + 4, h);
        ihdr[8] = 8; ihdr[9] = 6; ihdr[10] = ihdr[11] = ihdr[12] = 0;
        ok = fwrite(sig, 1, 8, fp) == 8 && write_chunk(fp, "IHDR", ihdr, 13) &&
             write_chunk(fp, "sRGB", srgb_intent, 1) && write_chunk(fp, "IDAT", z, (uint32_t)o) &&
             write_chunk(fp, "IEND", NULL, 0);
        ok = fclose(fp) == 0 && ok;
    }
    free(z);
    return ok;
}


uint64_t ui_gpu_render(
    UiGpu *g,
    const QuadInst *quads, uint32_t quad_count,
    const TextRun *runs, uint32_t run_count,
    const uint8_t *text_bytes, uint64_t text_len,
    const StrokeInst *strokes, uint32_t stroke_count,
    const ImageInst *images, uint32_t image_count,
    const ClipRect *clips, uint32_t clip_count,
    float sidebar_w_pt
) {
    return ui_gpu_render_scene(g, NULL, 0, quads, quad_count, runs, run_count, text_bytes, text_len,
                               strokes, stroke_count, images, image_count, clips, clip_count, sidebar_w_pt);
}
