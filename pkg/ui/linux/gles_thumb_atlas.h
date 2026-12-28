// Packed 1920x1080 GL_SRGB8_ALPHA8 thumbnail atlas for exact 480x270 (16:9) slots.
// On NVIDIA RTX 4090, 16 separate 480x270 textures take +22 MiB due to block alignment
// whereas one 1920x1080 page takes +10 MiB while keeping full native sharpness.
#pragma once

static inline void thumb_atlas_tile_origin(uint8_t slot, uint32_t *ox, uint32_t *oy) {
    *ox = ((uint32_t)slot % UI_THUMB_ATLAS_COLS) * UI_THUMB_TILE_W;
    *oy = ((uint32_t)slot / UI_THUMB_ATLAS_COLS) * UI_THUMB_TILE_H;
}

static inline blood_f32x4 thumb_atlas_remap_uv(const ImageSlot *im, blood_f32x4 uv) {
    uint32_t ox = 0u, oy = 0u;
    thumb_atlas_tile_origin(im->atlas_slot, &ox, &oy);
    float u0 = ((float)ox + 0.5f) / (float)UI_THUMB_ATLAS_W;
    float u1 = ((float)(ox + UI_THUMB_TILE_W) - 0.5f) / (float)UI_THUMB_ATLAS_W;
    float v0 = ((float)oy + 0.5f) / (float)UI_THUMB_ATLAS_H;
    float v1 = ((float)(oy + UI_THUMB_TILE_H) - 0.5f) / (float)UI_THUMB_ATLAS_H;
    float du = u1 - u0, dv = v1 - v0;
    return (blood_f32x4){ u0 + uv[0] * du, v0 + uv[1] * dv, u0 + uv[2] * du, v0 + uv[3] * dv };
}

static bool thumb_atlas_upload(UiGpu *g, ImageSlot *im, const uint8_t *rgba) {
    if (im->atlas_page >= 0 && (uint32_t)im->atlas_page < UI_THUMB_ATLAS_PAGES) {
        ThumbAtlasPage *pg = &g->thumb_pages[im->atlas_page];
        if (pg->tex) {
            uint32_t ox = 0u, oy = 0u;
            thumb_atlas_tile_origin(im->atlas_slot, &ox, &oy);
            g_api.glActiveTexture(GL_TEXTURE1);
            g_api.glBindTexture(GL_TEXTURE_2D, pg->tex);
            g_api.glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
            g_api.glPixelStorei(GL_UNPACK_ROW_LENGTH, 0);
            g_api.glTexSubImage2D(GL_TEXTURE_2D, 0, (GLint)ox, (GLint)oy,
                (GLsizei)UI_THUMB_TILE_W, (GLsizei)UI_THUMB_TILE_H, GL_RGBA, GL_UNSIGNED_BYTE, rgba);
            im->tex = pg->tex;
            im->w = UI_THUMB_TILE_W;
            im->h = UI_THUMB_TILE_H;
            return true;
        }
        im->atlas_page = -1;
        im->atlas_slot = 0u;
        im->tex = 0u;
    }

    int chosen = -1;
    // Prefer an already-allocated page with a free slot before creating a new GPU page.
    for (uint32_t p = 0u; p < UI_THUMB_ATLAS_PAGES; p++) {
        if (g->thumb_pages[p].tex && g->thumb_pages[p].used_mask != 0xFFFFu) {
            chosen = (int)p;
            break;
        }
    }
    if (chosen < 0) {
        for (uint32_t p = 0u; p < UI_THUMB_ATLAS_PAGES; p++) {
            if (!g->thumb_pages[p].tex) {
                chosen = (int)p;
                break;
            }
        }
    }
    if (chosen < 0) return false;

    ThumbAtlasPage *pg = &g->thumb_pages[chosen];
    g_api.glActiveTexture(GL_TEXTURE1);
    if (!pg->tex) {
        g_api.glGenTextures(1, &pg->tex);
        g_api.glBindTexture(GL_TEXTURE_2D, pg->tex);
        g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
        g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
        g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
        g_api.glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
        g_api.glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
        g_api.glPixelStorei(GL_UNPACK_ROW_LENGTH, 0);
        g_api.glTexImage2D(GL_TEXTURE_2D, 0, GL_SRGB8_ALPHA8,
            (GLsizei)UI_THUMB_ATLAS_W, (GLsizei)UI_THUMB_ATLAS_H, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
        pg->used_mask = 0u;
    } else {
        g_api.glBindTexture(GL_TEXTURE_2D, pg->tex);
    }

    uint8_t slot = 0u;
    while (slot < UI_THUMB_ATLAS_SLOTS && (pg->used_mask & (uint16_t)(1u << slot)) != 0u) slot++;
    if (slot >= UI_THUMB_ATLAS_SLOTS) return false;

    uint32_t ox = 0u, oy = 0u;
    thumb_atlas_tile_origin(slot, &ox, &oy);
    g_api.glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
    g_api.glPixelStorei(GL_UNPACK_ROW_LENGTH, 0);
    g_api.glTexSubImage2D(GL_TEXTURE_2D, 0, (GLint)ox, (GLint)oy,
        (GLsizei)UI_THUMB_TILE_W, (GLsizei)UI_THUMB_TILE_H, GL_RGBA, GL_UNSIGNED_BYTE, rgba);
    pg->used_mask |= (uint16_t)(1u << slot);
    im->tex = pg->tex;
    im->w = UI_THUMB_TILE_W;
    im->h = UI_THUMB_TILE_H;
    im->atlas_page = (int8_t)chosen;
    im->atlas_slot = slot;
    return true;
}

static void thumb_atlas_release(UiGpu *g, ImageSlot *im) {
    if (im->atlas_page < 0 || (uint32_t)im->atlas_page >= UI_THUMB_ATLAS_PAGES) return;
    ThumbAtlasPage *pg = &g->thumb_pages[im->atlas_page];
    pg->used_mask &= (uint16_t)~(1u << im->atlas_slot);
    if (pg->used_mask == 0u && pg->tex) {
        g_api.glDeleteTextures(1, &pg->tex);
        pg->tex = 0u;
    }
    im->atlas_page = -1;
    im->atlas_slot = 0u;
    im->tex = 0u;
}

static void thumb_atlas_destroy_all(UiGpu *g) {
    for (uint32_t p = 0u; p < UI_THUMB_ATLAS_PAGES; p++) {
        if (g->thumb_pages[p].tex) {
            g_api.glDeleteTextures(1, &g->thumb_pages[p].tex);
            g->thumb_pages[p].tex = 0u;
        }
        g->thumb_pages[p].used_mask = 0u;
    }
}
