// GLSL ES 3.00 shaders for the Linux EGL + GLES 3.0 renderer (pkg/ui/linux/gles_shaders.h):
// exact port of all 6 passes in shaders.wgsl.inc using instanced vertex attributes (zero SSBOs,
// zero GLES 3.1 dependency), unpackHalf2x16, and a GL_RGBA32F 2D clip-rect texture (texelFetch).
#pragma once

static const char UI_GLES_COMMON_DECLS[] =
    "#version 300 es\n"
    "precision highp float;\n"
    "precision highp int;\n"
    "precision highp sampler2D;\n"
    "uniform vec2 u_viewport_pt;\n"
    "uniform vec2 u_target_px;\n"
    "uniform float u_scale;\n"
    "uniform uint u_clip_count;\n"
    "uniform sampler2D u_clips;\n"
    "\n"
    "vec4 f16x4(uvec2 v) {\n"
    "    return vec4(unpackHalf2x16(v.x), unpackHalf2x16(v.y));\n"
    "}\n"
    "\n"
    "vec4 to_ndc(vec2 pt) {\n"
    "    vec2 vp = max(u_viewport_pt, vec2(1.0));\n"
    "    return vec4((pt.x / vp.x) * 2.0 - 1.0, 1.0 - (pt.y / vp.y) * 2.0, 0.0, 1.0);\n"
    "}\n"
    "\n"
    "vec2 frag_pt(vec2 frag_coord) {\n"
    "    float s = max(u_scale, 1e-4);\n"
    "    vec2 vp = max(u_viewport_pt, vec2(1.0));\n"
    "    vec2 px = max(u_target_px, vec2(1.0));\n"
    "    // GLES gl_FragCoord.y is bottom-up while to_ndc maps pt.y=0 to NDC +1.0 (top).\n"
    "    vec2 top_pos = vec2(frag_coord.x, px.y - frag_coord.y);\n"
    "    return all(equal(px, vp * s)) ? (top_pos / s) : ((top_pos * vp) / px);\n"
    "}\n"
    "\n"
    "float sharp_fill_cov(vec4 r, vec2 pt) {\n"
    "    return (pt.x >= r.x && pt.x < r.x + r.z && pt.y >= r.y && pt.y < r.y + r.w) ? 1.0 : 0.0;\n"
    "}\n"
    "\n"
    "vec2 unit_quad(int vid) {\n"
    "    uint uv = uint(vid);\n"
    "    return vec2(float((0x1Au >> uv) & 1u), float((0x34u >> uv) & 1u));\n"
    "}\n"
    "\n"
    "bool clipped(vec4 c, vec2 pt) {\n"
    "    if (all(equal(c, vec4(0.0)))) return false;\n"
    "    return !(c.z > 0.0) || !(c.w > 0.0) || pt.x < c.x || pt.x >= c.x + c.z || pt.y < c.y || pt.y >= c.y + c.w;\n"
    "}\n"
    "\n"
    "float clip_coverage_at(uint slot, vec2 pt, float aa) {\n"
    "    if (slot >= u_clip_count) return 0.0;\n"
    "    int ix = int(slot);\n"
    "    int cx = (ix & 255) * 2;\n"
    "    int cy = ix >> 8;\n"
    "    vec4 c = texelFetch(u_clips, ivec2(cx, cy), 0);\n"
    "    if (all(equal(c, vec4(0.0)))) return 1.0;\n"
    "    float x0 = c.x;\n"
    "    float y0 = c.y;\n"
    "    float x1 = c.x + c.z;\n"
    "    float y1 = c.y + c.w;\n"
    "    if (!(c.z > 0.0 && c.w > 0.0 && c.z < 1e9 && c.w < 1e9) ||\n"
    "        !(pt.x >= x0 && pt.x <= x1 && pt.y >= y0 && pt.y <= y1)) {\n"
    "        return 0.0;\n"
    "    }\n"
    "    vec4 cr = texelFetch(u_clips, ivec2(cx + 1, cy), 0);\n"
    "    float tl = (cr.x > 0.01 && cr.x < 1e9) ? cr.x : 0.0;\n"
    "    float tr = (cr.y > 0.01 && cr.y < 1e9) ? cr.y : 0.0;\n"
    "    float br = (cr.z > 0.01 && cr.z < 1e9) ? cr.z : 0.0;\n"
    "    float bl = (cr.w > 0.01 && cr.w < 1e9) ? cr.w : 0.0;\n"
    "    float max_r = max(max(tl, tr), max(br, bl));\n"
    "    if (max_r <= 0.01) return (pt.x < x1 && pt.y < y1) ? 1.0 : 0.0;\n"
    "    vec2 qbox = vec2(max(x0 - pt.x, pt.x - x1), max(y0 - pt.y, pt.y - y1));\n"
    "    float d = length(max(qbox, vec2(0.0))) + min(max(qbox.x, qbox.y), 0.0);\n"
    "    if (tl > 0.0 && pt.x < x0 + tl && pt.y < y0 + tl) d = max(d, length(pt - vec2(x0 + tl, y0 + tl)) - tl);\n"
    "    if (tr > 0.0 && pt.x > x1 - tr && pt.y < y0 + tr) d = max(d, length(pt - vec2(x1 - tr, y0 + tr)) - tr);\n"
    "    if (br > 0.0 && pt.x > x1 - br && pt.y > y1 - br) d = max(d, length(pt - vec2(x1 - br, y1 - br)) - br);\n"
    "    if (bl > 0.0 && pt.x < x0 + bl && pt.y > y1 - bl) d = max(d, length(pt - vec2(x0 + bl, y1 - bl)) - bl);\n"
    "    return clamp(0.5 - d / (2.0 * aa), 0.0, 1.0);\n"
    "}\n"
    "\n"
    "float ign_dither(vec2 pixel_pos) {\n"
    "    float n = fract(52.9829189 * fract(dot(pixel_pos, vec2(0.06711056, 0.00583715))));\n"
    "    return (n - 0.5) / 255.0;\n"
    "}\n"
    "\n"
    "vec3 ign_dither_srgb(vec2 pixel_pos, vec4 premul) {\n"
    "    float d = ign_dither(pixel_pos);\n"
    "    vec3 unpre = premul.rgb / max(premul.a, 1e-6);\n"
    "    vec3 slope = clamp(2.27488 * pow(max(unpre, vec3(0.0031308)), vec3(7.0 / 12.0)),\n"
    "                       vec3(1.0 / 12.92), vec3(1.0));\n"
    "    return max(premul.rgb + d * slope * premul.a, vec3(0.0));\n"
    "}\n";

static const char UI_GLES_QUAD_VS[] =
    "#version 300 es\n"
    "precision highp float;\n"
    "precision highp int;\n"
    "uniform vec2 u_viewport_pt;\n"
    "layout(location = 0) in vec4 a_rect;\n"
    "layout(location = 1) in vec4 a_clip;\n"
    "layout(location = 2) in uvec2 a_kind_flags;\n"
    "layout(location = 3) in uvec2 a_radii;\n"
    "layout(location = 4) in uvec2 a_border;\n"
    "layout(location = 5) in uvec2 a_fill;\n"
    "layout(location = 6) in uvec2 a_second_ink;\n"
    "layout(location = 7) in uvec2 a_shadow;\n"
    "out vec2 v_pt;\n"
    "flat out vec4 v_rect;\n"
    "flat out vec4 v_clip;\n"
    "flat out uvec2 v_kind_flags;\n"
    "flat out uvec2 v_radii;\n"
    "flat out uvec2 v_border;\n"
    "flat out uvec2 v_fill;\n"
    "flat out uvec2 v_second_ink;\n"
    "flat out uvec2 v_shadow;\n"
    "void main() {\n"
    "    vec4 sh = vec4(unpackHalf2x16(a_shadow.x), unpackHalf2x16(a_shadow.y));\n"
    "    float pad = (a_kind_flags.x == 0u && sh.x > 0.01 && sh.w > 0.001)\n"
    "        ? (sh.x * 2.4 + abs(sh.y) + 2.0) : 1.5;\n"
    "    vec2 lo = a_rect.xy - vec2(pad);\n"
    "    vec2 hi = a_rect.xy + a_rect.zw + vec2(pad);\n"
    "    uint uv = uint(gl_VertexID);\n"
    "    vec2 o = vec2(float((0x1Au >> uv) & 1u), float((0x34u >> uv) & 1u));\n"
    "    vec2 pt = mix(lo, hi, o);\n"
    "    vec2 vp = max(u_viewport_pt, vec2(1.0));\n"
    "    v_pt = pt;\n"
    "    v_rect = a_rect;\n"
    "    v_clip = a_clip;\n"
    "    v_kind_flags = a_kind_flags;\n"
    "    v_radii = a_radii;\n"
    "    v_border = a_border;\n"
    "    v_fill = a_fill;\n"
    "    v_second_ink = a_second_ink;\n"
    "    v_shadow = a_shadow;\n"
    "    gl_Position = vec4((pt.x / vp.x) * 2.0 - 1.0, 1.0 - (pt.y / vp.y) * 2.0, 0.0, 1.0);\n"
    "}\n";

static const char UI_GLES_QUAD_FS_BODY[] =
    "in vec2 v_pt;\n"
    "flat in vec4 v_rect;\n"
    "flat in vec4 v_clip;\n"
    "flat in uvec2 v_kind_flags;\n"
    "flat in uvec2 v_radii;\n"
    "flat in uvec2 v_border;\n"
    "flat in uvec2 v_fill;\n"
    "flat in uvec2 v_second_ink;\n"
    "flat in uvec2 v_shadow;\n"
    "out vec4 o_color;\n"
    "\n"
    "float poly_erf(float x) {\n"
    "    float s = sign(x);\n"
    "    float a = abs(x);\n"
    "    float t = 1.0 / (1.0 + 0.3275911 * a);\n"
    "    float y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-a * a);\n"
    "    return s * y;\n"
    "}\n"
    "\n"
    "float shadow_rounded_box(vec2 p, vec2 half_size, float r, float sigma, bool sharp) {\n"
    "    float s = max(sigma * 0.5, 0.5);\n"
    "    float inv_s = 1.0 / (1.41421356 * s);\n"
    "    vec2 qa = abs(p);\n"
    "    if (sharp) {\n"
    "        float gx = 0.5 * (poly_erf((half_size.x - qa.x) * inv_s) + poly_erf((half_size.x + qa.x) * inv_s));\n"
    "        float gy = 0.5 * (poly_erf((half_size.y - qa.y) * inv_s) + poly_erf((half_size.y + qa.y) * inv_s));\n"
    "        return clamp(gx * gy, 0.0, 1.0);\n"
    "    }\n"
    "    float rad = clamp(r, 0.0, min(half_size.x, half_size.y));\n"
    "    vec2 q = qa - (half_size - vec2(rad));\n"
    "    vec2 qp = max(q, vec2(0.0));\n"
    "    float d = length(qp) + min(max(q.x, q.y), 0.0) - rad;\n"
    "    float base = 0.5 * (1.0 - poly_erf(d * inv_s));\n"
    "    float delta = 3.0 * s * s / (2.0 * max(rad, 1e-3));\n"
    "    float arc = 0.6666667 * base + 0.3333333 * (0.5 * (1.0 - poly_erf((d + delta) * inv_s)));\n"
    "    float corner_w = 0.0;\n"
    "    if (q.x > 0.0 && q.y > 0.0) corner_w = 1.0;\n"
    "    else if (q.y > 0.0) corner_w = clamp(0.5 + q.x * (0.5 / s), 0.0, 1.0);\n"
    "    else if (q.x > 0.0) corner_w = clamp(0.5 + q.y * (0.5 / s), 0.0, 1.0);\n"
    "    return clamp(mix(base, arc, corner_w), 0.0, 1.0);\n"
    "}\n"
    "\n"
    "float sdf_rrect(vec2 p, vec2 half_size, float r, bool squircle) {\n"
    "    float min_half = min(half_size.x, half_size.y);\n"
    "    float rad = min(r, min_half);\n"
    "    vec2 q = abs(p) - (half_size - vec2(rad));\n"
    "    vec2 qp = max(q, vec2(0.0));\n"
    "    float outer;\n"
    "    if (squircle && rad > 1.5 && rad < min_half * 0.95 && qp.x > 0.0 && qp.y > 0.0) {\n"
    "        float ratio = rad / max(min_half, 1e-4);\n"
    "        float exp_p = mix(2.7, 2.0, smoothstep(0.55, 0.95, ratio));\n"
    "        vec2 n = qp / rad;\n"
    "        outer = pow(pow(n.x, exp_p) + pow(n.y, exp_p), 1.0 / exp_p) * rad;\n"
    "    } else {\n"
    "        outer = length(qp);\n"
    "    }\n"
    "    return outer + min(max(q.x, q.y), 0.0) - rad;\n"
    "}\n"
    "\n"
    "float quad_corner_radius(vec2 p, vec4 r) {\n"
    "    vec2 pair = (p.x > 0.0) ? r.yz : r.xw;\n"
    "    return max((p.y > 0.0) ? pair.y : pair.x, 0.0);\n"
    "}\n"
    "\n"
    "float shadow_corner_radius(vec2 sp, vec4 r, float sigma) {\n"
    "    float s = max(sigma * 0.5, 0.5);\n"
    "    float tx = smoothstep(-s, s, sp.x);\n"
    "    float ty = smoothstep(-s, s, sp.y);\n"
    "    float top_r = mix(max(r.x, 0.0), max(r.y, 0.0), tx);\n"
    "    float bot_r = mix(max(r.w, 0.0), max(r.z, 0.0), tx);\n"
    "    return mix(top_r, bot_r, ty);\n"
    "}\n"
    "\n"
    "void main() {\n"
    "    uint kind = v_kind_flags.x;\n"
    "    uint flags = v_kind_flags.y;\n"
    "    vec4 fill = f16x4(v_fill);\n"
    "    float aa = 0.5 / max(u_scale, 1.0);\n"
    "    vec2 pt = frag_pt(gl_FragCoord.xy);\n"
    "    float clip_cov = 1.0;\n"
    "    if ((flags & 32u) != 0u) {\n"
    "        clip_cov = clip_coverage_at(flags >> 16u, pt, aa);\n"
    "        if (clip_cov <= 0.0005) discard;\n"
    "    } else if (clipped(v_clip, pt)) {\n"
    "        discard;\n"
    "    }\n"
    "    vec2 half_sz = v_rect.zw * 0.5;\n"
    "    vec2 p = pt - (v_rect.xy + half_sz);\n"
    "    vec4 r4 = f16x4(v_radii);\n"
    "    float rad = quad_corner_radius(p, r4);\n"
    "    float max_rad = max(max(r4.x, r4.y), max(r4.z, r4.w));\n"
    "    float d = sdf_rrect(p, half_sz, rad, (flags & 1u) != 0u);\n"
    "    float fill_cov = clamp(0.5 - d / (2.0 * aa), 0.0, 1.0);\n"
    "    if (max_rad <= 0.01) {\n"
    "        fill_cov = sharp_fill_cov(v_rect, pt);\n"
    "    }\n"
    "    if (kind == 1u) {\n"
    "        float vc = fill_cov * clip_cov;\n"
    "        if (vc <= 0.0005) discard;\n"
    "        o_color = fill * vc;\n"
    "        return;\n"
    "    }\n"
    "    if (kind == 4u) {\n"
    "        vec2 ur = p / max(half_sz, vec2(1e-4));\n"
    "        float d2 = dot(ur, ur);\n"
    "        if (d2 >= 1.0) discard;\n"
    "        float s0 = f16x4(v_shadow).x;\n"
    "        float sigma = (s0 > 0.01) ? s0 : 0.45;\n"
    "        float k = 0.5 / (sigma * sigma);\n"
    "        float edge = exp(-k);\n"
    "        float fall = clamp((exp(-k * d2) - edge) / max(1.0 - edge, 1e-5), 0.0, 1.0) * (1.0 - d2);\n"
    "        vec4 out_col = fill * (fall * clip_cov);\n"
    "        if (out_col.a <= 0.0005) discard;\n"
    "        o_color = vec4(ign_dither_srgb(gl_FragCoord.xy, out_col), out_col.a);\n"
    "        return;\n"
    "    }\n"
    "    if (kind == 2u || kind == 3u) {\n"
    "        if (fill_cov <= 0.0005) discard;\n"
    "        vec4 rim = f16x4(v_border);\n"
    "        vec4 lit = f16x4(v_shadow);\n"
    "        vec4 rim_ink = f16x4(v_second_ink);\n"
    "        bool pill = (kind == 3u);\n"
    "        vec2 k = min(vec2(max(max_rad * 1.25, 12.0)), max(half_sz * 0.85, vec2(2.0)));\n"
    "        vec2 d_pos = max(half_sz - p, vec2(0.0));\n"
    "        vec2 d_neg = max(half_sz + p, vec2(0.0));\n"
    "        vec2 raw_n = exp(-d_pos / k) - exp(-d_neg / k);\n"
    "        vec2 n = raw_n / sqrt(dot(raw_n, raw_n) + 0.015);\n"
    "        float top_light = clamp(-n.y, 0.0, 1.0);\n"
    "        float bot_bounce = clamp(n.y, 0.0, 1.0);\n"
    "        float tl_dot = clamp(dot(n, normalize(vec2(-0.65, -0.76))), 0.0, 1.0);\n"
    "        float br_dot = clamp(dot(n, normalize(vec2(0.65, 0.76))), 0.0, 1.0);\n"
    "        float diag_tl = tl_dot > 0.0 ? pow(tl_dot, 2.1) : 0.0;\n"
    "        float diag_br = br_dot > 0.0 ? pow(br_dot, 2.4) : 0.0;\n"
    "        vec3 hi = vec3(1.0);\n"
    "        if (rim_ink.w > 0.0005) {\n"
    "            vec3 unpre = clamp(rim_ink.rgb / max(rim_ink.w, 0.0005), vec3(0.0), vec3(1.0));\n"
    "            hi = unpre / max(max(unpre.r, unpre.g), max(unpre.b, 0.001));\n"
    "        }\n"
    "        vec4 col = fill * fill_cov;\n"
    "        if (lit.z > 0.0005) {\n"
    "            float wash_span = min(max(v_rect.w, 1.0) / 5.2, 6.0);\n"
    "            float sheen = exp(-max(pt.y - v_rect.y, 0.0) / wash_span) * lit.z * fill_cov;\n"
    "            col = vec4(col.rgb + hi * sheen, clamp(col.a + sheen * 0.4, 0.0, 1.0));\n"
    "        }\n"
    "        if (rim.z > 0.0005) {\n"
    "            float fresnel = exp(-max(-d, 0.0) / (max(rim.y, 1.0) * 0.36)) * fill_cov;\n"
    "            float dir_w = pill ? (0.45 + 0.65 * top_light)\n"
    "                               : (0.72 + 0.28 * top_light + 0.14 * bot_bounce + lit.y * (0.25 * diag_tl + 0.18 * diag_br));\n"
    "            float g = fresnel * rim.z * dir_w;\n"
    "            vec4 gc = vec4(hi * g, clamp(g * 0.82, 0.0, 0.88));\n"
    "            col = gc + col * (1.0 - gc.a);\n"
    "        }\n"
    "        float ring = clamp(fill_cov - clamp(0.5 - (d + max(rim.x, 0.5)) / (2.0 * aa), 0.0, 1.0), 0.0, 1.0);\n"
    "        if (ring > 0.0005 && rim_ink.w > 0.0005) {\n"
    "            float rim_w = pill ? (0.30 + 0.85 * top_light)\n"
    "                               : (0.45 + 0.55 * top_light + 0.25 * bot_bounce + lit.x * (0.35 * diag_tl + 0.22 * diag_br));\n"
    "            vec4 bc = rim_ink * (ring * rim_w);\n"
    "            if ((flags & 16u) == 0u && rim.w > 0.0005) {\n"
    "                float prism = rim.w * ring * (0.35 + 0.65 * (diag_tl + diag_br));\n"
    "                vec3 disp = vec3(clamp(-n.x, 0.0, 1.0), clamp(abs(n.y), 0.0, 1.0) * 0.5, clamp(n.x, 0.0, 1.0));\n"
    "                bc = vec4(bc.rgb + disp * (prism * 0.35), bc.a);\n"
    "            }\n"
    "            col = bc + col * (1.0 - clamp(bc.a, 0.0, 1.0));\n"
    "        }\n"
    "        col *= clip_cov;\n"
    "        if (col.a <= 0.0005) discard;\n"
    "        o_color = vec4(ign_dither_srgb(gl_FragCoord.xy, col), col.a);\n"
    "        return;\n"
    "    }\n"
    "    if (kind == 5u) {\n"
    "        if (fill_cov <= 0.0005) discard;\n"
    "        vec4 gsh = f16x4(v_shadow);\n"
    "        vec4 gb = f16x4(v_border);\n"
    "        float tx = clamp((pt.x - v_rect.x) / max(v_rect.z, 1.0), 0.0, 1.0);\n"
    "        float ty = clamp((pt.y - v_rect.y) / max(v_rect.w, 1.0), 0.0, 1.0);\n"
    "        float t = (gsh.x > 0.5) ? ty : tx;\n"
    "        vec4 grad = mix(fill, f16x4(v_second_ink), t);\n"
    "        float ra = 0.0;\n"
    "        if (gb.x > 0.01 && gsh.y > 0.001) {\n"
    "            float ring = clamp(fill_cov - clamp(0.5 - (d + gb.x) / (2.0 * aa), 0.0, 1.0), 0.0, 1.0);\n"
    "            ra = clamp(gsh.y * ring, 0.0, 1.0);\n"
    "        }\n"
    "        vec4 gcol = (vec4(ra) + grad * max(fill_cov - ra, 0.0)) * clip_cov;\n"
    "        if (gcol.a <= 0.0005) discard;\n"
    "        o_color = vec4(ign_dither_srgb(gl_FragCoord.xy, gcol), gcol.a);\n"
    "        return;\n"
    "    }\n"
    "    vec4 out_col = vec4(0.0);\n"
    "    vec4 shadow = f16x4(v_shadow);\n"
    "    bool has_shadow = shadow.x > 0.01 && shadow.w > 0.001 && fill_cov < 1.0;\n"
    "    if (has_shadow) {\n"
    "        vec2 sp = p - vec2(0.0, shadow.y);\n"
    "        out_col = vec4(0.0, 0.0, 0.0, shadow_rounded_box(sp, half_sz, shadow_corner_radius(sp, r4, shadow.x), shadow.x, max_rad <= 0.01) * shadow.w);\n"
    "    }\n"
    "    vec4 bc = vec4(0.0);\n"
    "    float bw = f16x4(v_border).x;\n"
    "    vec4 ink = f16x4(v_second_ink);\n"
    "    if (bw > 0.01 && ink.w > 0.001) {\n"
    "        float inner_cov = clamp(0.5 - (d + bw) / (2.0 * aa), 0.0, 1.0);\n"
    "        bc = ink * clamp(fill_cov - inner_cov, 0.0, 1.0);\n"
    "    }\n"
    "    vec4 quad_col = bc + fill * max(fill_cov - bc.a, 0.0);\n"
    "    out_col = quad_col + out_col * (1.0 - fill_cov);\n"
    "    out_col *= clip_cov;\n"
    "    if (out_col.a <= 0.0005) discard;\n"
    "    if (has_shadow) {\n"
    "        out_col = vec4(ign_dither_srgb(gl_FragCoord.xy, out_col), out_col.a);\n"
    "    }\n"
    "    o_color = out_col;\n"
    "}\n";

static const char UI_GLES_VIBRANCY_FS_BODY[] =
    "in vec2 v_pt;\n"
    "flat in vec4 v_rect;\n"
    "flat in vec4 v_clip;\n"
    "flat in uvec2 v_kind_flags;\n"
    "flat in uvec2 v_radii;\n"
    "out vec4 o_color;\n"
    "float sdf_rrect(vec2 p, vec2 half_size, float r, bool squircle) {\n"
    "    float min_half = min(half_size.x, half_size.y);\n"
    "    float rad = min(r, min_half);\n"
    "    vec2 q = abs(p) - (half_size - vec2(rad));\n"
    "    vec2 qp = max(q, vec2(0.0));\n"
    "    float outer;\n"
    "    if (squircle && rad > 1.5 && rad < min_half * 0.95 && qp.x > 0.0 && qp.y > 0.0) {\n"
    "        float ratio = rad / max(min_half, 1e-4);\n"
    "        float exp_p = mix(2.7, 2.0, smoothstep(0.55, 0.95, ratio));\n"
    "        vec2 n = qp / rad;\n"
    "        outer = pow(pow(n.x, exp_p) + pow(n.y, exp_p), 1.0 / exp_p) * rad;\n"
    "    } else {\n"
    "        outer = length(qp);\n"
    "    }\n"
    "    return outer + min(max(q.x, q.y), 0.0) - rad;\n"
    "}\n"
    "float quad_corner_radius(vec2 p, vec4 r) {\n"
    "    vec2 pair = (p.x > 0.0) ? r.yz : r.xw;\n"
    "    return max((p.y > 0.0) ? pair.y : pair.x, 0.0);\n"
    "}\n"
    "void main() {\n"
    "    uint flags = v_kind_flags.y;\n"
    "    vec2 pt = frag_pt(gl_FragCoord.xy);\n"
    "    float aa = 0.5 / max(u_scale, 1.0);\n"
    "    float clip_cov = 1.0;\n"
    "    if ((flags & 32u) != 0u) {\n"
    "        clip_cov = clip_coverage_at(flags >> 16u, pt, aa);\n"
    "        if (clip_cov <= 0.0005) discard;\n"
    "    } else if (clipped(v_clip, pt)) {\n"
    "        discard;\n"
    "    }\n"
    "    vec2 half_sz = v_rect.zw * 0.5;\n"
    "    vec2 p = pt - (v_rect.xy + half_sz);\n"
    "    vec4 r4 = f16x4(v_radii);\n"
    "    float rad = quad_corner_radius(p, r4);\n"
    "    float max_rad = max(max(r4.x, r4.y), max(r4.z, r4.w));\n"
    "    float d = sdf_rrect(p, half_sz, rad, (flags & 1u) != 0u);\n"
    "    float fill_cov = clamp(0.5 - d / (2.0 * aa), 0.0, 1.0);\n"
    "    if (max_rad <= 0.01) {\n"
    "        fill_cov = sharp_fill_cov(v_rect, pt);\n"
    "    }\n"
    "    fill_cov *= clip_cov;\n"
    "    if (fill_cov <= 0.0005) discard;\n"
    "    o_color = vec4(0.0, 0.0, 0.0, fill_cov);\n"
    "}\n";

static const char UI_GLES_GLYPH_VS[] =
    "#version 300 es\n"
    "precision highp float;\n"
    "precision highp int;\n"
    "uniform vec2 u_viewport_pt;\n"
    "uniform float u_scale;\n"
    "layout(location = 0) in vec2 a_pos;\n"
    "layout(location = 1) in uvec2 a_color;\n"
    "layout(location = 2) in uint a_size;\n"
    "layout(location = 3) in uint a_uv_pos;\n"
    "layout(location = 4) in uint a_uv_size;\n"
    "layout(location = 5) in uint a_clip_ix;\n"
    "out vec2 v_uv;\n"
    "out vec2 v_pt;\n"
    "flat out vec4 v_color;\n"
    "flat out uint v_clip_ix;\n"
    "out vec2 v_cell;\n"
    "flat out vec2 v_frac;\n"
    "flat out vec2 v_size;\n"
    "void main() {\n"
    "    uint uv = uint(gl_VertexID);\n"
    "    vec2 o = vec2(float((0x1Au >> uv) & 1u), float((0x34u >> uv) & 1u));\n"
    "    vec2 px0 = floor(a_pos);\n"
    "    vec2 frac = a_pos - px0;\n"
    "    vec2 grow = ceil(frac);\n"
    "    vec2 sz = unpackHalf2x16(a_size);\n"
    "    vec2 uvs = unpackHalf2x16(a_uv_size);\n"
    "    vec2 cell = o * sz + o * grow;\n"
    "    vec2 pt = (px0 + cell) / max(u_scale, 1e-4);\n"
    "    vec2 vp = max(u_viewport_pt, vec2(1.0));\n"
    "    v_cell = cell;\n"
    "    v_pt = pt;\n"
    "    v_uv = unpackHalf2x16(a_uv_pos) + o * uvs + o * grow * (uvs / max(sz, vec2(1.0)));\n"
    "    v_color = vec4(unpackHalf2x16(a_color.x), unpackHalf2x16(a_color.y));\n"
    "    v_clip_ix = a_clip_ix;\n"
    "    v_frac = frac;\n"
    "    v_size = sz;\n"
    "    gl_Position = vec4((pt.x / vp.x) * 2.0 - 1.0, 1.0 - (pt.y / vp.y) * 2.0, 0.0, 1.0);\n"
    "}\n";

static const char UI_GLES_GLYPH_FS_BODY[] =
    "uniform sampler2D u_atlas;\n"
    "in vec2 v_uv;\n"
    "in vec2 v_pt;\n"
    "flat in vec4 v_color;\n"
    "flat in uint v_clip_ix;\n"
    "in vec2 v_cell;\n"
    "flat in vec2 v_frac;\n"
    "flat in vec2 v_size;\n"
    "out vec4 o_color;\n"
    "float txb_srgb_encode(float l) {\n"
    "    return (l <= 0.0031308) ? (l * 12.92) : (1.055 * pow(max(l, 0.0031308), 1.0 / 2.4) - 0.055);\n"
    "}\n"
    "float txb_srgb_decode(float c) {\n"
    "    return (c <= 0.04045) ? (c / 12.92) : pow(max(c + 0.055, 0.09545) / 1.055, 2.4);\n"
    "}\n"
    "float txb_srgb_cov(float a, float ink_lin, float ink_srgb, float bg_srgb) {\n"
    "    float bg_lin = txb_srgb_decode(bg_srgb);\n"
    "    float denom = ink_lin - bg_lin;\n"
    "    if (abs(denom) < 0.02) return a;\n"
    "    float target_lin = txb_srgb_decode(mix(bg_srgb, ink_srgb, a));\n"
    "    return clamp((target_lin - bg_lin) / denom, 0.0, 1.0);\n"
    "}\n"
    "float txb_text_coverage(float cov, float luminance, uint pol) {\n"
    "    float a = clamp(cov, 0.0, 1.0);\n"
    "    float ink_lin = clamp(luminance, 0.0, 1.0);\n"
    "    float ink_srgb = txb_srgb_encode(ink_lin);\n"
    "    if (pol == 1u) return txb_srgb_cov(a, ink_lin, ink_srgb, 0.94);\n"
    "    if (pol == 2u) return txb_srgb_cov(a, ink_lin, ink_srgb, 0.06);\n"
    "    float t = smoothstep(0.35, 0.65, ink_srgb);\n"
    "    return mix(txb_srgb_cov(a, ink_lin, ink_srgb, 0.94), txb_srgb_cov(a, ink_lin, ink_srgb, 0.06), t);\n"
    "}\n"
    "void main() {\n"
    "    float coverage_scale = 1.0;\n"
    "    uint pol = v_clip_ix >> 30u;\n"
    "    uint slot = v_clip_ix & 0xFFFFu;\n"
    "    if (slot < u_clip_count) {\n"
    "        vec2 pt = frag_pt(gl_FragCoord.xy);\n"
    "        float cc = clip_coverage_at(slot, pt, 0.5 / max(u_scale, 1.0));\n"
    "        if (cc <= 0.0005) discard;\n"
    "        coverage_scale = cc;\n"
    "        uint feather = (v_clip_ix >> 16u) & 0x3FFFu;\n"
    "        if (feather != 0u) {\n"
    "            int ix = int(slot);\n"
    "            vec4 box = texelFetch(u_clips, ivec2((ix & 255) * 2, ix >> 8), 0);\n"
    "            float edge = min(pt.y - box.y, box.y + box.w - pt.y);\n"
    "            coverage_scale *= clamp(edge * (64.0 / float(feather)), 0.0, 1.0);\n"
    "        }\n"
    "    }\n"
    "    float cov = textureLod(u_atlas, v_uv, 0.0).r;\n"
    "    if (v_frac.x > 0.0 || v_frac.y > 0.0) {\n"
    "        vec2 texel = 1.0 / vec2(textureSize(u_atlas, 0));\n"
    "        vec2 here = step(v_cell, v_size);\n"
    "        vec2 back = step(vec2(1.0), v_cell);\n"
    "        float c00 = cov * here.x * here.y;\n"
    "        float c10 = textureLod(u_atlas, v_uv - vec2(texel.x, 0.0), 0.0).r * back.x * here.y;\n"
    "        float c01 = textureLod(u_atlas, v_uv - vec2(0.0, texel.y), 0.0).r * here.x * back.y;\n"
    "        float c11 = textureLod(u_atlas, v_uv - texel, 0.0).r * back.x * back.y;\n"
    "        cov = mix(mix(c00, c10, v_frac.x), mix(c01, c11, v_frac.x), v_frac.y);\n"
    "    }\n"
    "    if (cov <= 0.002) discard;\n"
    "    vec4 lin = v_color;\n"
    "    float alpha = max(lin.a, 1e-6);\n"
    "    float luminance = clamp(dot(lin.rgb / alpha, vec3(0.2126, 0.7152, 0.0722)), 0.0, 1.0);\n"
    "    float boosted = txb_text_coverage(cov, luminance, pol) * coverage_scale;\n"
    "    if (boosted <= 0.002) discard;\n"
    "    o_color = lin * boosted;\n"
    "}\n";

static const char UI_GLES_COLOR_GLYPH_FS_BODY[] =
    "uniform sampler2D u_atlas;\n"
    "in vec2 v_uv;\n"
    "in vec2 v_pt;\n"
    "flat in vec4 v_color;\n"
    "flat in uint v_clip_ix;\n"
    "in vec2 v_cell;\n"
    "flat in vec2 v_frac;\n"
    "flat in vec2 v_size;\n"
    "out vec4 o_color;\n"
    "float txb_srgb_decode(float c) {\n"
    "    return (c <= 0.04045) ? (c / 12.92) : pow(max(c + 0.055, 0.09545) / 1.055, 2.4);\n"
    "}\n"
    "void main() {\n"
    "    float clip_cov = 1.0;\n"
    "    uint slot = v_clip_ix & 0xFFFFu;\n"
    "    if (slot < u_clip_count) {\n"
    "        vec2 pt = frag_pt(gl_FragCoord.xy);\n"
    "        float cc = clip_coverage_at(slot, pt, 0.5 / max(u_scale, 1.0));\n"
    "        if (cc <= 0.0005) discard;\n"
    "        clip_cov = cc;\n"
    "        uint feather = (v_clip_ix >> 16u) & 0x3FFFu;\n"
    "        if (feather != 0u) {\n"
    "            int ix = int(slot);\n"
    "            vec4 box = texelFetch(u_clips, ivec2((ix & 255) * 2, ix >> 8), 0);\n"
    "            float edge = min(pt.y - box.y, box.y + box.w - pt.y);\n"
    "            clip_cov *= clamp(edge * (64.0 / float(feather)), 0.0, 1.0);\n"
    "            if (clip_cov <= 0.0005) discard;\n"
    "        }\n"
    "    }\n"
    "    vec4 tex = textureLod(u_atlas, v_uv, 0.0);\n"
    "    if (v_frac.x > 0.0 || v_frac.y > 0.0) {\n"
    "        vec2 texel = 1.0 / vec2(textureSize(u_atlas, 0));\n"
    "        vec2 here = step(v_cell, v_size);\n"
    "        vec2 back = step(vec2(1.0), v_cell);\n"
    "        vec4 c00 = tex * here.x * here.y;\n"
    "        vec4 c10 = textureLod(u_atlas, v_uv - vec2(texel.x, 0.0), 0.0) * back.x * here.y;\n"
    "        vec4 c01 = textureLod(u_atlas, v_uv - vec2(0.0, texel.y), 0.0) * here.x * back.y;\n"
    "        vec4 c11 = textureLod(u_atlas, v_uv - texel, 0.0) * back.x * back.y;\n"
    "        tex = mix(mix(c00, c10, v_frac.x), mix(c01, c11, v_frac.x), v_frac.y);\n"
    "    }\n"
    "    if (tex.a <= 0.002) discard;\n"
    "    float alpha = clamp(-v_color.a, 0.0, 1.0);\n"
    "    float sc = alpha * clip_cov;\n"
    "    if (tex.a * sc <= 0.002) discard;\n"
    "    vec3 sr = clamp(tex.rgb / tex.a, vec3(0.0), vec3(1.0));\n"
    "    vec3 tex_lin = vec3(txb_srgb_decode(sr.r), txb_srgb_decode(sr.g), txb_srgb_decode(sr.b)) * tex.a;\n"
    "    o_color = vec4(tex_lin, tex.a) * sc;\n"
    "}\n";

static const char UI_GLES_STROKE_VS[] =
    "#version 300 es\n"
    "precision highp float;\n"
    "precision highp int;\n"
    "uniform vec2 u_viewport_pt;\n"
    "layout(location = 0) in vec4 a_ctrl;\n"
    "layout(location = 1) in vec4 a_end_w;\n"
    "layout(location = 2) in uvec2 a_arc;\n"
    "layout(location = 3) in uvec2 a_ink;\n"
    "layout(location = 4) in uvec4 a_info;\n"
    "out vec2 v_pt;\n"
    "flat out vec4 v_ctrl;\n"
    "flat out vec4 v_end_w;\n"
    "flat out uvec2 v_arc;\n"
    "flat out uvec2 v_ink;\n"
    "flat out uvec4 v_info;\n"
    "void main() {\n"
    "    float pad = a_end_w.z + 2.0;\n"
    "    vec2 lo, hi;\n"
    "    if (a_info.w == 2u) {\n"
    "        float r = a_end_w.x + pad;\n"
    "        lo = a_ctrl.xy - vec2(r);\n"
    "        hi = a_ctrl.xy + vec2(r);\n"
    "    } else {\n"
    "        lo = min(a_ctrl.xy, min(a_ctrl.zw, a_end_w.xy)) - vec2(pad);\n"
    "        hi = max(a_ctrl.xy, max(a_ctrl.zw, a_end_w.xy)) + vec2(pad);\n"
    "    }\n"
    "    uint uv = uint(gl_VertexID);\n"
    "    vec2 o = vec2(float((0x1Au >> uv) & 1u), float((0x34u >> uv) & 1u));\n"
    "    vec2 pt = mix(lo, hi, o);\n"
    "    vec2 vp = max(u_viewport_pt, vec2(1.0));\n"
    "    v_pt = pt;\n"
    "    v_ctrl = a_ctrl;\n"
    "    v_end_w = a_end_w;\n"
    "    v_arc = a_arc;\n"
    "    v_ink = a_ink;\n"
    "    v_info = a_info;\n"
    "    gl_Position = vec4((pt.x / vp.x) * 2.0 - 1.0, 1.0 - (pt.y / vp.y) * 2.0, 0.0, 1.0);\n"
    "}\n";

static const char UI_GLES_STROKE_FS_BODY[] =
    "in vec2 v_pt;\n"
    "flat in vec4 v_ctrl;\n"
    "flat in vec4 v_end_w;\n"
    "flat in uvec2 v_arc;\n"
    "flat in uvec2 v_ink;\n"
    "flat in uvec4 v_info;\n"
    "out vec4 o_color;\n"
    "vec2 bezier_at(vec2 p0, vec2 p1, vec2 p2, float t) {\n"
    "    float m = 1.0 - t;\n"
    "    return m * m * p0 + 2.0 * m * t * p1 + t * t * p2;\n"
    "}\n"
    "float bezier_t(vec2 p, vec2 p0, vec2 p1, vec2 p2) {\n"
    "    float t = 0.5;\n"
    "    for (int i = 0; i < 5; i++) {\n"
    "        float m = 1.0 - t;\n"
    "        vec2 db = 2.0 * m * (p1 - p0) + 2.0 * t * (p2 - p1);\n"
    "        t = clamp(t - dot(bezier_at(p0, p1, p2, t) - p, db) / (dot(db, db) + 1e-5), 0.0, 1.0);\n"
    "    }\n"
    "    return t;\n"
    "}\n"
    "float bezier_speed_int(float x, float d2, float eps) {\n"
    "    float r = sqrt(x * x + d2);\n"
    "    float lt = 0.0;\n"
    "    if (d2 > eps) lt = d2 * sign(x) * log(max((abs(x) + r) / sqrt(d2), 1.0));\n"
    "    return 0.5 * (x * r + lt);\n"
    "}\n"
    "float bezier_arc_len(vec2 a, vec2 b, float t) {\n"
    "    float c2 = dot(a, a);\n"
    "    float a2 = dot(b, b);\n"
    "    if (a2 <= 1e-4 * c2) return t * length(a + (0.5 * t) * b);\n"
    "    float sa = sqrt(a2);\n"
    "    float u0 = dot(a, b) / sa;\n"
    "    float u1 = u0 + sa * t;\n"
    "    float d2 = max(c2 - u0 * u0, 0.0);\n"
    "    float eps = 1e-10 * max(c2, a2);\n"
    "    return max((bezier_speed_int(u1, d2, eps) - bezier_speed_int(u0, d2, eps)) / sa, 0.0);\n"
    "}\n"
    "float bezier_t_for_s(vec2 a, vec2 b, float total, float s_norm) {\n"
    "    if (s_norm <= 0.0 || s_norm >= 1.0 || total <= 1e-6) return s_norm;\n"
    "    float goal = s_norm * total;\n"
    "    float lo = 0.0;\n"
    "    float hi = 1.0;\n"
    "    float t = s_norm;\n"
    "    for (int i = 0; i < 6; i++) {\n"
    "        float err = bezier_arc_len(a, b, t) - goal;\n"
    "        if (abs(err) <= 1e-5 * total) return t;\n"
    "        if (err < 0.0) lo = t; else hi = t;\n"
    "        float spd = length(a + t * b);\n"
    "        float mid = 0.5 * (lo + hi);\n"
    "        float cand = (spd > 1e-5) ? (t - err / spd) : mid;\n"
    "        t = (cand > lo && cand < hi) ? cand : mid;\n"
    "    }\n"
    "    return t;\n"
    "}\n"
    "void main() {\n"
    "    float hw = v_end_w.z;\n"
    "    float len = v_end_w.w;\n"
    "    float aa = 0.75 / max(u_scale, 1.0);\n"
    "    float clip_cov = 1.0;\n"
    "    uint cix = v_info.x;\n"
    "    vec2 pt = frag_pt(gl_FragCoord.xy);\n"
    "    if (cix != 0xFFFFFFFFu && cix < u_clip_count) {\n"
    "        clip_cov = clip_coverage_at(cix, pt, 0.5 / max(u_scale, 1.0));\n"
    "        if (clip_cov <= 0.0005) discard;\n"
    "    }\n"
    "    vec2 p = pt;\n"
    "    vec4 arc = f16x4(v_arc);\n"
    "    float s0 = arc.x;\n"
    "    float s1 = arc.y;\n"
    "    float feather = arc.z;\n"
    "    float period = arc.w;\n"
    "    bool dashed = (v_info.z & 16u) != 0u && period > 0.01;\n"
    "    bool is_arc = (v_info.w == 2u);\n"
    "    float a0 = v_ctrl.z;\n"
    "    float sweep = v_ctrl.w - a0;\n"
    "    float d;\n"
    "    float t;\n"
    "    if (is_arc) {\n"
    "        vec2 v = p - v_ctrl.xy;\n"
    "        d = abs(length(v) - v_end_w.x);\n"
    "        float ang = (dot(v, v) >= 1e-12) ? atan(v.y, v.x) : a0;\n"
    "        float da = ang - a0;\n"
    "        float rel = da - 6.2831853 * trunc(da / 6.2831853);\n"
    "        if (sweep >= 0.0) {\n"
    "            if (rel < 0.0) rel += 6.2831853;\n"
    "        } else if (rel > 0.0) {\n"
    "            rel -= 6.2831853;\n"
    "        }\n"
    "        t = (sweep == 0.0) ? 0.0 : (rel / sweep);\n"
    "    } else {\n"
    "        t = bezier_t(p, v_ctrl.xy, v_ctrl.zw, v_end_w.xy);\n"
    "        d = length(p - bezier_at(v_ctrl.xy, v_ctrl.zw, v_end_w.xy, t));\n"
    "    }\n"
    "    bool use_arc_len = false;\n"
    "    vec2 ba = vec2(0.0);\n"
    "    vec2 bb = vec2(0.0);\n"
    "    float bez_total = 0.0;\n"
    "    float t_raw = t;\n"
    "    if (!is_arc && (s0 > 0.0 || s1 < 1.0 || feather > 0.01 || dashed)) {\n"
    "        vec2 p0 = v_ctrl.xy;\n"
    "        vec2 p1 = v_ctrl.zw;\n"
    "        vec2 p2 = v_end_w.xy;\n"
    "        ba = p1 - p0;\n"
    "        bb = p0 - 2.0 * p1 + p2;\n"
    "        if (dot(bb, bb) > 1e-4 * dot(ba, ba)) {\n"
    "            bez_total = bezier_arc_len(ba, bb, 1.0);\n"
    "            if (bez_total > 1e-6) {\n"
    "                use_arc_len = true;\n"
    "                if (t_raw <= 0.0) t = 0.0;\n"
    "                else if (t_raw >= 1.0) t = 1.0;\n"
    "                else t = clamp(bezier_arc_len(ba, bb, t_raw) / bez_total, 0.0, 1.0);\n"
    "            }\n"
    "        }\n"
    "    }\n"
    "    if ((v_info.z & 1u) != 0u) {\n"
    "        vec2 e0, e1;\n"
    "        if (is_arc) {\n"
    "            float r = v_end_w.x;\n"
    "            e0 = v_ctrl.xy + r * vec2(cos(a0 + sweep * s0), sin(a0 + sweep * s0));\n"
    "            e1 = v_ctrl.xy + r * vec2(cos(a0 + sweep * s1), sin(a0 + sweep * s1));\n"
    "        } else {\n"
    "            float t0 = use_arc_len ? bezier_t_for_s(ba, bb, bez_total, s0) : s0;\n"
    "            float t1 = use_arc_len ? bezier_t_for_s(ba, bb, bez_total, s1) : s1;\n"
    "            e0 = bezier_at(v_ctrl.xy, v_ctrl.zw, v_end_w.xy, t0);\n"
    "            e1 = bezier_at(v_ctrl.xy, v_ctrl.zw, v_end_w.xy, t1);\n"
    "        }\n"
    "        float d0 = length(p - e0);\n"
    "        float d1 = length(p - e1);\n"
    "        float cap_d = min(d0, d1);\n"
    "        if (t < s0 || t > s1) {\n"
    "            if (cap_d > hw + aa) discard;\n"
    "            d = cap_d;\n"
    "            t = (d0 <= d1) ? s0 : s1;\n"
    "        } else {\n"
    "            d = min(d, cap_d);\n"
    "        }\n"
    "    } else {\n"
    "        if (t < s0 || t > s1) discard;\n"
    "        if (!is_arc) {\n"
    "            vec2 p0 = v_ctrl.xy;\n"
    "            vec2 p1 = v_ctrl.zw;\n"
    "            vec2 p2 = v_end_w.xy;\n"
    "            if (s0 <= 0.0 && t_raw <= 0.0) {\n"
    "                vec2 tg0 = p1 - p0;\n"
    "                if (dot(tg0, tg0) < 1e-8) tg0 = p2 - p0;\n"
    "                if (dot(p - p0, tg0) < 0.0) discard;\n"
    "            }\n"
    "            if (s1 >= 1.0 && t_raw >= 1.0) {\n"
    "                vec2 tg1 = p2 - p1;\n"
    "                if (dot(tg1, tg1) < 1e-8) tg1 = p2 - p0;\n"
    "                if (dot(p - p2, tg1) > 0.0) discard;\n"
    "            }\n"
    "        }\n"
    "    }\n"
    "    float cov = clamp((hw + 0.5 * aa - d) / max(aa, 1e-4), 0.0, 1.0) * clip_cov;\n"
    "    if (cov <= 0.002) discard;\n"
    "    float fade = 1.0;\n"
    "    if (feather > 0.01) {\n"
    "        float span = max(len * u_scale, 1e-3);\n"
    "        fade = clamp((t - s0) * span / feather, 0.0, 1.0);\n"
    "        fade = fade * fade;\n"
    "    }\n"
    "    if (dashed) {\n"
    "        float duty = float(v_info.y) / 255.0;\n"
    "        if (fract(t * len / period) > duty) discard;\n"
    "    }\n"
    "    vec4 ink = f16x4(v_ink);\n"
    "    float a = ink.a * cov * fade;\n"
    "    if (a <= 0.0005) discard;\n"
    "    vec4 out_col = vec4(ink.rgb * cov * fade, a);\n"
    "    if (feather > 0.01) out_col = vec4(ign_dither_srgb(gl_FragCoord.xy, out_col), a);\n"
    "    o_color = out_col;\n"
    "}\n";

static const char UI_GLES_IMAGE_VS[] =
    "#version 300 es\n"
    "precision highp float;\n"
    "precision highp int;\n"
    "uniform vec2 u_viewport_pt;\n"
    "layout(location = 0) in vec4 a_rect;\n"
    "layout(location = 1) in vec4 a_clip;\n"
    "layout(location = 2) in vec4 a_uv;\n"
    "layout(location = 3) in uvec2 a_tint;\n"
    "layout(location = 4) in uint a_flags;\n"
    "out vec2 v_pt;\n"
    "out vec2 v_uv;\n"
    "flat out vec4 v_clip;\n"
    "flat out uvec2 v_tint;\n"
    "flat out uint v_flags;\n"
    "void main() {\n"
    "    uint uv = uint(gl_VertexID);\n"
    "    vec2 o = vec2(float((0x1Au >> uv) & 1u), float((0x34u >> uv) & 1u));\n"
    "    vec2 pt = a_rect.xy + o * a_rect.zw;\n"
    "    vec2 vp = max(u_viewport_pt, vec2(1.0));\n"
    "    v_pt = pt;\n"
    "    v_uv = mix(a_uv.xy, a_uv.zw, o);\n"
    "    v_clip = a_clip;\n"
    "    v_tint = a_tint;\n"
    "    v_flags = a_flags;\n"
    "    gl_Position = vec4((pt.x / vp.x) * 2.0 - 1.0, 1.0 - (pt.y / vp.y) * 2.0, 0.0, 1.0);\n"
    "}\n";

static const char UI_GLES_IMAGE_FS_BODY[] =
    "uniform sampler2D u_image;\n"
    "in vec2 v_pt;\n"
    "in vec2 v_uv;\n"
    "flat in vec4 v_clip;\n"
    "flat in uvec2 v_tint;\n"
    "flat in uint v_flags;\n"
    "out vec4 o_color;\n"
    "void main() {\n"
    "    float clip_cov = 1.0;\n"
    "    vec2 pt = frag_pt(gl_FragCoord.xy);\n"
    "    if ((v_flags & 32u) != 0u) {\n"
    "        clip_cov = clip_coverage_at(v_flags >> 16u, pt, 0.5 / max(u_scale, 1.0));\n"
    "        if (clip_cov <= 0.0005) discard;\n"
    "    } else if (clipped(v_clip, pt)) {\n"
    "        discard;\n"
    "    }\n"
    "    vec4 c = textureLod(u_image, v_uv, 0.0);\n"
    "    vec4 out_col = vec4(c.rgb * c.a, c.a) * f16x4(v_tint) * clip_cov;\n"
    "    if (out_col.a <= 0.0005) discard;\n"
    "    o_color = out_col;\n"
    "}\n";

static const char UI_GLES_TRI_VS[] =
    "#version 300 es\n"
    "precision highp float;\n"
    "precision highp int;\n"
    "uniform vec2 u_viewport_pt;\n"
    "layout(location = 0) in vec2 a_a;\n"
    "layout(location = 1) in vec2 a_b;\n"
    "layout(location = 2) in vec2 a_c;\n"
    "layout(location = 3) in uvec2 a_ink_a;\n"
    "layout(location = 4) in uvec2 a_ink_b;\n"
    "layout(location = 5) in uvec2 a_ink_c;\n"
    "layout(location = 6) in uint a_clip_ix;\n"
    "out vec2 v_pt;\n"
    "out vec4 v_color;\n"
    "flat out uint v_clip_ix;\n"
    "void main() {\n"
    "    vec2 pt = (gl_VertexID == 0) ? a_a : ((gl_VertexID == 1) ? a_b : a_c);\n"
    "    uvec2 ink = (gl_VertexID == 0) ? a_ink_a : ((gl_VertexID == 1) ? a_ink_b : a_ink_c);\n"
    "    vec2 vp = max(u_viewport_pt, vec2(1.0));\n"
    "    v_pt = pt;\n"
    "    v_color = vec4(unpackHalf2x16(ink.x), unpackHalf2x16(ink.y));\n"
    "    v_clip_ix = a_clip_ix;\n"
    "    gl_Position = vec4((pt.x / vp.x) * 2.0 - 1.0, 1.0 - (pt.y / vp.y) * 2.0, 0.0, 1.0);\n"
    "}\n";

static const char UI_GLES_TRI_FS_BODY[] =
    "in vec2 v_pt;\n"
    "in vec4 v_color;\n"
    "flat in uint v_clip_ix;\n"
    "out vec4 o_color;\n"
    "void main() {\n"
    "    uint slot = v_clip_ix & 0xFFFFu;\n"
    "    float clip_cov = 1.0;\n"
    "    if (v_clip_ix != 0xFFFFFFFFu && slot < u_clip_count) {\n"
    "        clip_cov = clip_coverage_at(slot, frag_pt(gl_FragCoord.xy), 0.5 / max(u_scale, 1.0));\n"
    "        if (clip_cov <= 0.0005) discard;\n"
    "    }\n"
    "    o_color = v_color * clip_cov;\n"
    "}\n";

// Offscreen linear RGBA16F -> sRGB fallback blit when EGL_GL_COLORSPACE_SRGB_KHR / GL_FRAMEBUFFER_SRGB_EXT is absent.
static const char UI_GLES_BLIT_VS[] =
    "#version 300 es\n"
    "precision highp float;\n"
    "out vec2 v_uv;\n"
    "void main() {\n"
    "    vec2 p = vec2((gl_VertexID == 1) ? 3.0 : -1.0, (gl_VertexID == 2) ? 3.0 : -1.0);\n"
    "    v_uv = p * 0.5 + 0.5;\n"
    "    gl_Position = vec4(p, 0.0, 1.0);\n"
    "}\n";

static const char UI_GLES_BLIT_FS[] =
    "#version 300 es\n"
    "precision highp float;\n"
    "uniform sampler2D u_src;\n"
    "in vec2 v_uv;\n"
    "out vec4 o_color;\n"
    "vec3 lin2srgb(vec3 c) {\n"
    "    c = clamp(c, 0.0, 1.0);\n"
    "    vec3 lo = c * 12.92;\n"
    "    vec3 hi = 1.055 * pow(max(c, vec3(0.0031308)), vec3(1.0 / 2.4)) - 0.055;\n"
    "    return mix(hi, lo, vec3(lessThanEqual(c, vec3(0.0031308))));\n"
    "}\n"
    "void main() {\n"
    "    vec4 p = textureLod(u_src, v_uv, 0.0);\n"
    "    float a = clamp(p.a, 0.0, 1.0);\n"
    "    vec3 unpre = (a > 1e-6) ? (p.rgb / a) : vec3(0.0);\n"
    "    vec3 enc = lin2srgb(unpre) * a;\n"
    "    o_color = vec4(enc, a);\n"
    "}\n";

// ---- Minimal inline EGL 1.5 / GLES 3.0 / wayland-egl ABI (zero GL header deps) ----
typedef void         *EGLDisplay;
typedef void         *EGLConfig;
typedef void         *EGLSurface;
typedef void         *EGLContext;
typedef void         *EGLClientBuffer;
typedef void         *EGLDeviceEXT;
typedef int           EGLint;
typedef unsigned int  EGLBoolean;
typedef unsigned int  EGLenum;
typedef intptr_t      EGLAttrib;
typedef void         *EGLNativeDisplayType;
typedef uintptr_t     EGLNativeWindowType;

#define EGL_TRUE                       1u
#define EGL_FALSE                      0u
#define EGL_NO_DISPLAY                 ((EGLDisplay)0)
#define EGL_NO_SURFACE                 ((EGLSurface)0)
#define EGL_NO_CONTEXT                 ((EGLContext)0)
#define EGL_DEFAULT_DISPLAY            ((EGLNativeDisplayType)0)
#define EGL_NONE                       0x3038
#define EGL_ALPHA_SIZE                 0x3021
#define EGL_BLUE_SIZE                  0x3022
#define EGL_GREEN_SIZE                 0x3023
#define EGL_RED_SIZE                   0x3024
#define EGL_DEPTH_SIZE                 0x3025
#define EGL_STENCIL_SIZE               0x3026
#define EGL_SURFACE_TYPE               0x3033
#define EGL_WINDOW_BIT                 0x0004
#define EGL_PBUFFER_BIT                0x0001
#define EGL_RENDERABLE_TYPE            0x3040
#define EGL_OPENGL_ES3_BIT             0x0040
#define EGL_CONTEXT_CLIENT_VERSION     0x3098
#define EGL_WIDTH                      0x3057
#define EGL_HEIGHT                     0x3056
#define EGL_OPENGL_ES_API              0x30A0
#define EGL_EXTENSIONS                 0x3055
#define EGL_SWAP_BEHAVIOR              0x3093
#define EGL_BUFFER_PRESERVED           0x3094
#define EGL_GL_COLORSPACE_KHR          0x309D
#define EGL_GL_COLORSPACE_SRGB_KHR     0x3089
#define EGL_PLATFORM_WAYLAND_KHR       0x31D8
#define EGL_PLATFORM_XCB_EXT           0x31DC
#define EGL_PLATFORM_SURFACELESS_MESA  0x31DD
#define EGL_PLATFORM_DEVICE_EXT        0x313F

typedef unsigned int GLenum;
typedef unsigned int GLbitfield;
typedef unsigned int GLuint;
typedef int          GLint;
typedef int          GLsizei;
typedef unsigned char GLboolean;
typedef char         GLchar;
typedef float        GLfloat;
typedef ptrdiff_t    GLsizeiptr;
typedef ptrdiff_t    GLintptr;

#define GL_FALSE                       0
#define GL_TRUE                        1
#define GL_TRIANGLES                   0x0004
#define GL_ZERO                        0
#define GL_ONE                         1
#define GL_ONE_MINUS_SRC_ALPHA         0x0303
#define GL_FUNC_ADD                    0x8006
#define GL_BLEND                       0x0BE2
#define GL_DEPTH_TEST                  0x0B71
#define GL_CULL_FACE                   0x0B44
#define GL_SCISSOR_TEST                0x0C11
#define GL_DITHER                      0x0BD0
#define GL_COLOR_BUFFER_BIT            0x00004000
#define GL_FRAMEBUFFER_SRGB_EXT        0x8DB9
#define GL_MAX_TEXTURE_SIZE            0x0D33
#define GL_UNPACK_ALIGNMENT            0x0CF5
#define GL_PACK_ALIGNMENT              0x0D05
#define GL_UNPACK_ROW_LENGTH           0x0CF2
#define GL_TEXTURE_2D                  0x0DE1
#define GL_TEXTURE0                    0x84C0
#define GL_TEXTURE1                    0x84C1
#define GL_TEXTURE2                    0x84C2
#define GL_TEXTURE_MAG_FILTER          0x2800
#define GL_TEXTURE_MIN_FILTER          0x2801
#define GL_TEXTURE_WRAP_S              0x2802
#define GL_TEXTURE_WRAP_T              0x2803
#define GL_NEAREST                     0x2600
#define GL_LINEAR                      0x2601
#define GL_CLAMP_TO_EDGE               0x812F
#define GL_RED                         0x1903
#define GL_R8                          0x8229
#define GL_RGBA                        0x1908
#define GL_RGBA8                       0x8058
#define GL_SRGB8_ALPHA8                0x8C43
#define GL_RGBA16F                     0x881A
#define GL_RGBA32F                     0x8814
#define GL_UNSIGNED_BYTE               0x1401
#define GL_UNSIGNED_INT                0x1405
#define GL_FLOAT                       0x1406
#define GL_HALF_FLOAT                  0x140B
#define GL_ARRAY_BUFFER                0x8892
#define GL_STREAM_DRAW                 0x88E0
#define GL_FRAMEBUFFER                 0x8D40
#define GL_RENDERBUFFER                0x8D41
#define GL_READ_FRAMEBUFFER            0x8CA8
#define GL_DRAW_FRAMEBUFFER            0x8CA9
#define GL_BACK                        0x0405
#define GL_FRAMEBUFFER_ATTACHMENT_COLOR_ENCODING 0x8210
#define GL_SRGB                        0x8C40
#define GL_COLOR_ATTACHMENT0           0x8CE0
#define GL_FRAMEBUFFER_COMPLETE        0x8CD5
#define GL_VERTEX_SHADER               0x8B31
#define GL_FRAGMENT_SHADER             0x8B30
#define GL_COMPILE_STATUS              0x8B81
#define GL_LINK_STATUS                 0x8B82
#define GL_INFO_LOG_LENGTH             0x8B84
#define GL_VENDOR                      0x1F00
#define GL_RENDERER                    0x1F01
#define GL_VERSION                     0x1F02
#define GL_EXTENSIONS                  0x1F03
#define GL_PROGRAM_BINARY_LENGTH       0x8741
#define GL_PROGRAM_BINARY_RETRIEVABLE_HINT 0x8257

typedef struct {
    bool        loaded;
    void       *egl_so;
    void       *gl_so;
    void       *wl_egl_so;
    EGLDisplay (*getDisplay)(EGLNativeDisplayType);
    EGLDisplay (*getPlatformDisplay)(EGLenum, void *, const EGLAttrib *);
    EGLDisplay (*getPlatformDisplayEXT)(EGLenum, void *, const EGLint *);
    EGLBoolean (*initialize)(EGLDisplay, EGLint *, EGLint *);
    EGLBoolean (*terminate)(EGLDisplay);
    EGLBoolean (*bindAPI)(EGLenum);
    EGLBoolean (*chooseConfig)(EGLDisplay, const EGLint *, EGLConfig *, EGLint, EGLint *);
    EGLContext (*createContext)(EGLDisplay, EGLConfig, EGLContext, const EGLint *);
    EGLBoolean (*destroyContext)(EGLDisplay, EGLContext);
    EGLSurface (*createWindowSurface)(EGLDisplay, EGLConfig, EGLNativeWindowType, const EGLint *);
    EGLSurface (*createPbufferSurface)(EGLDisplay, EGLConfig, const EGLint *);
    EGLBoolean (*destroySurface)(EGLDisplay, EGLSurface);
    EGLBoolean (*makeCurrent)(EGLDisplay, EGLSurface, EGLSurface, EGLContext);
    EGLBoolean (*swapBuffers)(EGLDisplay, EGLSurface);
    EGLBoolean (*swapInterval)(EGLDisplay, EGLint);
    EGLBoolean (*surfaceAttrib)(EGLDisplay, EGLSurface, EGLint, EGLint);
    EGLBoolean (*querySurface)(EGLDisplay, EGLSurface, EGLint, EGLint *);
    const char *(*queryString)(EGLDisplay, EGLint);
    void      *(*getProcAddress)(const char *);
    EGLBoolean (*queryDevicesEXT)(EGLint, EGLDeviceEXT *, EGLint *);
    const char *(*queryDeviceStringEXT)(EGLDeviceEXT, EGLint);
    void      *(*wl_egl_window_create)(void *, int, int);
    void       (*wl_egl_window_destroy)(void *);
    void       (*wl_egl_window_resize)(void *, int, int, int, int);

    void (*glEnable)(GLenum);
    void (*glDisable)(GLenum);
    void (*glBlendEquation)(GLenum);
    void (*glBlendFunc)(GLenum, GLenum);
    void (*glViewport)(GLint, GLint, GLsizei, GLsizei);
    void (*glClearColor)(GLfloat, GLfloat, GLfloat, GLfloat);
    void (*glClear)(GLbitfield);
    void (*glFinish)(void);
    void (*glGetIntegerv)(GLenum, GLint *);
    void (*glPixelStorei)(GLenum, GLint);
    void (*glReadPixels)(GLint, GLint, GLsizei, GLsizei, GLenum, GLenum, void *);
    void (*glGenTextures)(GLsizei, GLuint *);
    void (*glDeleteTextures)(GLsizei, const GLuint *);
    void (*glActiveTexture)(GLenum);
    void (*glBindTexture)(GLenum, GLuint);
    void (*glTexParameteri)(GLenum, GLenum, GLint);
    void (*glTexImage2D)(GLenum, GLint, GLint, GLsizei, GLsizei, GLint, GLenum, GLenum, const void *);
    void (*glTexSubImage2D)(GLenum, GLint, GLint, GLint, GLsizei, GLsizei, GLenum, GLenum, const void *);
    void (*glGenBuffers)(GLsizei, GLuint *);
    void (*glDeleteBuffers)(GLsizei, const GLuint *);
    void (*glBindBuffer)(GLenum, GLuint);
    void (*glBufferData)(GLenum, GLsizeiptr, const void *, GLenum);
    void (*glBufferSubData)(GLenum, GLintptr, GLsizeiptr, const void *);
    void (*glGenVertexArrays)(GLsizei, GLuint *);
    void (*glDeleteVertexArrays)(GLsizei, const GLuint *);
    void (*glBindVertexArray)(GLuint);
    void (*glEnableVertexAttribArray)(GLuint);
    void (*glVertexAttribPointer)(GLuint, GLint, GLenum, GLboolean, GLsizei, const void *);
    void (*glVertexAttribIPointer)(GLuint, GLint, GLenum, GLsizei, const void *);
    void (*glVertexAttribDivisor)(GLuint, GLuint);
    void (*glDrawArraysInstanced)(GLenum, GLint, GLsizei, GLsizei);
    void (*glDrawArrays)(GLenum, GLint, GLsizei);
    void (*glGenFramebuffers)(GLsizei, GLuint *);
    void (*glDeleteFramebuffers)(GLsizei, const GLuint *);
    void (*glBindFramebuffer)(GLenum, GLuint);
    void (*glFramebufferTexture2D)(GLenum, GLenum, GLenum, GLuint, GLint);
    void (*glGenRenderbuffers)(GLsizei, GLuint *);
    void (*glDeleteRenderbuffers)(GLsizei, const GLuint *);
    void (*glBindRenderbuffer)(GLenum, GLuint);
    void (*glRenderbufferStorage)(GLenum, GLenum, GLsizei, GLsizei);
    void (*glFramebufferRenderbuffer)(GLenum, GLenum, GLenum, GLuint);
    void (*glGetFramebufferAttachmentParameteriv)(GLenum, GLenum, GLenum, GLint *);
    void (*glBlitFramebuffer)(GLint, GLint, GLint, GLint, GLint, GLint, GLint, GLint, GLbitfield, GLenum);
    GLenum (*glCheckFramebufferStatus)(GLenum);
    GLuint (*glCreateShader)(GLenum);
    void (*glShaderSource)(GLuint, GLsizei, const GLchar *const *, const GLint *);
    void (*glCompileShader)(GLuint);
    void (*glGetShaderiv)(GLuint, GLenum, GLint *);
    void (*glGetShaderInfoLog)(GLuint, GLsizei, GLsizei *, GLchar *);
    void (*glDeleteShader)(GLuint);
    GLuint (*glCreateProgram)(void);
    void (*glAttachShader)(GLuint, GLuint);
    void (*glLinkProgram)(GLuint);
    void (*glGetProgramiv)(GLuint, GLenum, GLint *);
    void (*glGetProgramInfoLog)(GLuint, GLsizei, GLsizei *, GLchar *);
    void (*glDeleteProgram)(GLuint);
    void (*glUseProgram)(GLuint);
    void (*glProgramParameteri)(GLuint, GLenum, GLint);
    void (*glGetProgramBinary)(GLuint, GLsizei, GLsizei *, GLenum *, void *);
    void (*glProgramBinary)(GLuint, GLenum, const void *, GLsizei);
    void (*glReleaseShaderCompiler)(void);
    GLint (*glGetUniformLocation)(GLuint, const GLchar *);
    void (*glUniform1i)(GLint, GLint);
    void (*glUniform1f)(GLint, GLfloat);
    void (*glUniform1ui)(GLint, GLuint);
    void (*glUniform2f)(GLint, GLfloat, GLfloat);
    const unsigned char *(*glGetString)(GLenum);
} GlesApi;

