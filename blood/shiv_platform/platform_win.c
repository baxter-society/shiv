// Win32 OS/FFI shim for shiv_platform (compiled on Windows only).
// Implements filesystem primitives, ShellExecuteW URL opening, Win32 clipboard,
// and common file/folder dialogs without spawning a shell.

#if defined(_WIN32)

#include "platform_shim.h"

#include <commdlg.h>
#include <shellapi.h>
#include <shlobj.h>

static int64_t g_win_tmp_seq = 0;

static wchar_t *win_utf8_to_wide(const uint8_t *s, uint64_t len, uint64_t max_len) {
    if (len > max_len) return NULL;
    if (len > 0u && !s) return NULL;
    for (uint64_t i = 0u; i < len; i++) {
        if (s[i] == 0u) return NULL;
    }
    if (len == 0u) {
        wchar_t *empty = (wchar_t *)calloc(1u, sizeof(wchar_t));
        return empty;
    }
    if (len > (uint64_t)INT_MAX) return NULL;
    int need = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, (const char *)s, (int)len, NULL, 0);
    if (need <= 0) return NULL;
    wchar_t *w = (wchar_t *)malloc(((size_t)need + 1u) * sizeof(wchar_t));
    if (!w) return NULL;
    int got = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, (const char *)s, (int)len, w, need);
    if (got <= 0) {
        free(w);
        return NULL;
    }
    w[got] = L'\0';
    return w;
}

static bool win_wide_to_utf8(const wchar_t *w, size_t wlen, uint8_t **out_ptr, uint64_t *out_len) {
    if (!out_ptr || !out_len) return false;
    *out_ptr = NULL;
    *out_len = 0u;
    if (!w || wlen == 0u) return true;
    if (wlen > (size_t)INT_MAX) return false;
    int need = WideCharToMultiByte(CP_UTF8, 0, w, (int)wlen, NULL, 0, NULL, NULL);
    if (need <= 0) return false;
    uint8_t *buf = (uint8_t *)malloc((size_t)need);
    if (!buf) return false;
    int got = WideCharToMultiByte(CP_UTF8, 0, w, (int)wlen, (char *)buf, need, NULL, NULL);
    if (got <= 0) {
        free(buf);
        return false;
    }
    *out_ptr = buf;
    *out_len = (uint64_t)got;
    return true;
}

static bool win_make_tmp_sibling(const wchar_t *dst, wchar_t *out, size_t out_cap) {
    LONG64 seq = InterlockedIncrement64(&g_win_tmp_seq);
    const wchar_t *sl = wcsrchr(dst, L'\\');
    const wchar_t *fs = wcsrchr(dst, L'/');
    const wchar_t *sep = (sl && (!fs || sl > fs)) ? sl : fs;
    int n = 0;
    if (sep) {
        size_t dlen = (size_t)(sep - dst) + 1u;
        n = swprintf(out, out_cap, L"%.*ls.%ls.tmp.%lu.%llu",
            (int)dlen, dst, sep + 1u, (unsigned long)GetCurrentProcessId(), (unsigned long long)seq);
    } else {
        n = swprintf(out, out_cap, L".%ls.tmp.%lu.%llu",
            dst, (unsigned long)GetCurrentProcessId(), (unsigned long long)seq);
    }
    return n > 0 && (size_t)n < out_cap;
}

static bool win_is_dir_attr(const wchar_t *path) {
    DWORD attr = GetFileAttributesW(path);
    return attr != INVALID_FILE_ATTRIBUTES && (attr & FILE_ATTRIBUTE_DIRECTORY) != 0u;
}

int32_t shiv_plat_ensure_dir(const uint8_t *path, uint64_t path_len) {
    wchar_t *wp = win_utf8_to_wide(path, path_len, SHIV_MAX_PATH_BYTES);
    if (!wp || wp[0] == L'\0') {
        free(wp);
        return SHIV_ERR_INVALID_ARG;
    }
    size_t len = wcslen(wp);
    size_t start = 0u;
    if (len >= 3u && ((wp[0] >= L'A' && wp[0] <= L'Z') || (wp[0] >= L'a' && wp[0] <= L'z')) && wp[1] == L':') {
        start = 3u;
    } else if (len >= 2u && wp[0] == L'\\' && wp[1] == L'\\') {
        start = 2u;
    }
    int32_t rc = SHIV_OK;
    for (size_t i = start; i <= len; i++) {
        if (wp[i] == L'/' || wp[i] == L'\\' || wp[i] == L'\0') {
            wchar_t saved = wp[i];
            wp[i] = L'\0';
            if (wp[0] != L'\0') {
                if (!CreateDirectoryW(wp, NULL)) {
                    DWORD err = GetLastError();
                    if (err != ERROR_ALREADY_EXISTS || !win_is_dir_attr(wp)) {
                        rc = SHIV_ERR_IO;
                        break;
                    }
                }
            }
            wp[i] = saved;
        }
    }
    free(wp);
    return rc;
}

int32_t shiv_plat_ensure_private_dir(const uint8_t *path, uint64_t path_len) {
    return shiv_plat_ensure_dir(path, path_len);
}

int32_t shiv_plat_stat_path(
    const uint8_t *path, uint64_t path_len,
    uint32_t follow_links,
    uint64_t *out_size,
    int64_t *out_mtime_sec,
    uint64_t *out_inode,
    uint32_t *out_mode,
    uint32_t *out_is_dir,
    uint32_t *out_is_symlink
) {
    (void)follow_links;
    wchar_t *wp = win_utf8_to_wide(path, path_len, SHIV_MAX_PATH_BYTES);
    if (!wp || wp[0] == L'\0') {
        free(wp);
        return SHIV_ERR_INVALID_ARG;
    }
    WIN32_FILE_ATTRIBUTE_DATA fad;
    BOOL ok = GetFileAttributesExW(wp, GetFileExInfoStandard, &fad);
    DWORD err = ok ? 0u : GetLastError();
    free(wp);
    if (!ok) {
        return (err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND) ? SHIV_ERR_NOT_FOUND : SHIV_ERR_IO;
    }
    uint64_t sz = ((uint64_t)fad.nFileSizeHigh << 32) | (uint64_t)fad.nFileSizeLow;
    uint64_t ft = ((uint64_t)fad.ftLastWriteTime.dwHighDateTime << 32) | (uint64_t)fad.ftLastWriteTime.dwLowDateTime;
    int64_t mtime = 0;
    if (ft >= 116444736000000000ULL) {
        mtime = (int64_t)((ft - 116444736000000000ULL) / 10000000ULL);
    }
    if (out_size) *out_size = sz;
    if (out_mtime_sec) *out_mtime_sec = mtime;
    if (out_inode) *out_inode = 0u;
    if (out_mode) *out_mode = (uint32_t)fad.dwFileAttributes;
    if (out_is_dir) *out_is_dir = (fad.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) ? 1u : 0u;
    if (out_is_symlink) *out_is_symlink = (fad.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) ? 1u : 0u;
    return SHIV_OK;
}

int32_t shiv_plat_write_atomic(
    const uint8_t *path, uint64_t path_len,
    const uint8_t *data, uint64_t data_len
) {
    if (data_len > 0u && !data) return SHIV_ERR_INVALID_ARG;
    wchar_t *wp = win_utf8_to_wide(path, path_len, SHIV_MAX_PATH_BYTES);
    if (!wp || wp[0] == L'\0') {
        free(wp);
        return SHIV_ERR_INVALID_ARG;
    }
    wchar_t tmp[SHIV_MAX_PATH_BYTES + 128u];
    if (!win_make_tmp_sibling(wp, tmp, sizeof(tmp) / sizeof(tmp[0]))) {
        free(wp);
        return SHIV_ERR_INVALID_ARG;
    }
    HANDLE h = CreateFileW(
        tmp, GENERIC_WRITE, 0u, NULL, CREATE_NEW,
        FILE_ATTRIBUTE_NORMAL, NULL
    );
    if (h == INVALID_HANDLE_VALUE) {
        free(wp);
        return SHIV_ERR_IO;
    }
    bool ok = true;
    uint64_t off = 0u;
    while (off < data_len) {
        uint64_t rem = data_len - off;
        DWORD chunk = (rem > (uint64_t)UINT32_MAX) ? 0x40000000u : (DWORD)rem;
        DWORD wrote = 0u;
        if (!WriteFile(h, data + off, chunk, &wrote, NULL) || wrote == 0u) {
            ok = false;
            break;
        }
        off += (uint64_t)wrote;
    }
    if (ok && !FlushFileBuffers(h)) ok = false;
    if (!CloseHandle(h)) ok = false;
    if (!ok) {
        DeleteFileW(tmp);
        free(wp);
        return SHIV_ERR_IO;
    }
    if (!MoveFileExW(tmp, wp, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) {
        DeleteFileW(tmp);
        free(wp);
        return SHIV_ERR_IO;
    }
    free(wp);
    return SHIV_OK;
}

int32_t shiv_plat_reflink_or_copy(
    const uint8_t *src, uint64_t src_len,
    const uint8_t *dst, uint64_t dst_len
) {
    wchar_t *ws = win_utf8_to_wide(src, src_len, SHIV_MAX_PATH_BYTES);
    wchar_t *wd = win_utf8_to_wide(dst, dst_len, SHIV_MAX_PATH_BYTES);
    if (!ws || !wd || ws[0] == L'\0' || wd[0] == L'\0') {
        free(ws);
        free(wd);
        return SHIV_ERR_INVALID_ARG;
    }
    DWORD attr = GetFileAttributesW(ws);
    if (attr == INVALID_FILE_ATTRIBUTES) {
        DWORD err = GetLastError();
        free(ws);
        free(wd);
        return (err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND) ? SHIV_ERR_NOT_FOUND : SHIV_ERR_IO;
    }
    if ((attr & FILE_ATTRIBUTE_DIRECTORY) || (attr & FILE_ATTRIBUTE_REPARSE_POINT)) {
        free(ws);
        free(wd);
        return SHIV_ERR_FORBIDDEN_TYPE;
    }
    wchar_t tmp[SHIV_MAX_PATH_BYTES + 128u];
    if (!win_make_tmp_sibling(wd, tmp, sizeof(tmp) / sizeof(tmp[0]))) {
        free(ws);
        free(wd);
        return SHIV_ERR_INVALID_ARG;
    }
    int32_t mode = 0;
    if (CreateHardLinkW(tmp, ws, NULL)) {
        mode = 2;
    } else if (CopyFileW(ws, tmp, TRUE)) {
        mode = 0;
    } else {
        DeleteFileW(tmp);
        free(ws);
        free(wd);
        return SHIV_ERR_IO;
    }
    if (!MoveFileExW(tmp, wd, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) {
        DeleteFileW(tmp);
        free(ws);
        free(wd);
        return SHIV_ERR_IO;
    }
    free(ws);
    free(wd);
    return mode;
}

int32_t shiv_plat_open_url(const uint8_t *url, uint64_t len) {
    int32_t v = shiv_plat_validate_url(url, len);
    if (v != SHIV_OK) return v;
    wchar_t *wurl = win_utf8_to_wide(url, len, SHIV_MAX_URL_BYTES);
    if (!wurl) return SHIV_ERR_INVALID_URL;
    HINSTANCE r = ShellExecuteW(NULL, L"open", wurl, NULL, NULL, SW_SHOWNORMAL);
    free(wurl);
    return ((INT_PTR)r > 32) ? SHIV_OK : SHIV_ERR_FAILED;
}

int32_t shiv_plat_clipboard_write(const uint8_t *data, uint64_t len) {
    if (len > SHIV_MAX_CLIP_BYTES) return SHIV_ERR_TOO_LARGE;
    if (len > 0u && !data) return SHIV_ERR_INVALID_ARG;
    wchar_t *w = win_utf8_to_wide(data, len, SHIV_MAX_CLIP_BYTES);
    if (!w) return SHIV_ERR_INVALID_ARG;
    size_t bytes = (wcslen(w) + 1u) * sizeof(wchar_t);
    HGLOBAL hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
    if (!hmem) {
        free(w);
        return SHIV_ERR_IO;
    }
    void *dst = GlobalLock(hmem);
    if (!dst) {
        GlobalFree(hmem);
        free(w);
        return SHIV_ERR_IO;
    }
    memcpy(dst, w, bytes);
    GlobalUnlock(hmem);
    free(w);
    if (!OpenClipboard(NULL)) {
        GlobalFree(hmem);
        return SHIV_ERR_FAILED;
    }
    EmptyClipboard();
    HANDLE set_res = SetClipboardData(CF_UNICODETEXT, hmem);
    CloseClipboard();
    if (!set_res) {
        GlobalFree(hmem);
        return SHIV_ERR_FAILED;
    }
    return SHIV_OK;
}

int32_t shiv_plat_clipboard_read(uint64_t *out_tok, uint64_t *out_len) {
    if (!out_tok || !out_len) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    *out_len = 0u;
    if (!OpenClipboard(NULL)) return SHIV_ERR_FAILED;
    HANDLE h = GetClipboardData(CF_UNICODETEXT);
    if (!h) {
        CloseClipboard();
        return SHIV_OK;
    }
    const wchar_t *w = (const wchar_t *)GlobalLock(h);
    if (!w) {
        CloseClipboard();
        return SHIV_ERR_FAILED;
    }
    size_t max_chars = (size_t)(SHIV_MAX_CLIP_BYTES / 2u);
    size_t wlen = wcsnlen(w, max_chars);
    uint8_t *utf8 = NULL;
    uint64_t ulen = 0u;
    bool ok = win_wide_to_utf8(w, wlen, &utf8, &ulen);
    GlobalUnlock(h);
    CloseClipboard();
    if (!ok) return SHIV_ERR_IO;
    return shiv_plat_i_buf_store(utf8, ulen, out_tok, out_len);
}

static bool build_ext_filter(const uint8_t *exts_nl, uint64_t exts_len, wchar_t *out, size_t out_cap) {
    if (out_cap < 32u) return false;
    if (!exts_nl || exts_len == 0u) {
        static const wchar_t all_only[] = L"All Files\0*.*\0";
        memcpy(out, all_only, sizeof(all_only));
        return true;
    }
    char *ce = shiv_plat_i_cstr(exts_nl, exts_len, 4096u);
    if (!ce) return false;
    wchar_t patterns[1024];
    size_t plen = 0u;
    const char *p = ce;
    while (*p) {
        while (*p == '\n' || *p == '\r' || *p == ' ' || *p == '.') p++;
        const char *start = p;
        while (*p && *p != '\n' && *p != '\r' && *p != ' ') p++;
        if (p > start) {
            int n = swprintf(patterns + plen, (sizeof(patterns) / sizeof(patterns[0])) - plen,
                L"%ls*.%.*hs", plen > 0u ? L";" : L"", (int)(p - start), start);
            if (n <= 0 || plen + (size_t)n >= (sizeof(patterns) / sizeof(patterns[0]))) break;
            plen += (size_t)n;
        }
    }
    free(ce);
    if (plen == 0u) {
        static const wchar_t all_only[] = L"All Files\0*.*\0";
        memcpy(out, all_only, sizeof(all_only));
        return true;
    }
    patterns[plen] = L'\0';
    size_t pos = 0u;
    const wchar_t *lbl = L"Supported Files";
    size_t llen = wcslen(lbl);
    if (pos + llen + 1u + plen + 1u + 16u >= out_cap) return false;
    memcpy(out + pos, lbl, (llen + 1u) * sizeof(wchar_t));
    pos += llen + 1u;
    memcpy(out + pos, patterns, (plen + 1u) * sizeof(wchar_t));
    pos += plen + 1u;
    static const wchar_t tail[] = L"All Files\0*.*\0";
    memcpy(out + pos, tail, sizeof(tail));
    return true;
}

int32_t shiv_plat_pick_files(
    const uint8_t *title, uint64_t title_len,
    const uint8_t *start_dir, uint64_t start_len,
    const uint8_t *exts_nl, uint64_t exts_len,
    uint32_t multi,
    uint64_t *out_tok, uint64_t *out_len
) {
    if (!out_tok || !out_len) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    *out_len = 0u;
    wchar_t *wt = win_utf8_to_wide(title, title_len, 1024u);
    wchar_t *wd = (start_len > 0u) ? win_utf8_to_wide(start_dir, start_len, SHIV_MAX_PATH_BYTES) : NULL;
    wchar_t filter[1280];
    if (!build_ext_filter(exts_nl, exts_len, filter, sizeof(filter) / sizeof(filter[0]))) {
        free(wt);
        free(wd);
        return SHIV_ERR_INVALID_ARG;
    }
    size_t buf_chars = multi ? 32768u : 4096u;
    wchar_t *buf = (wchar_t *)calloc(buf_chars, sizeof(wchar_t));
    if (!buf) {
        free(wt);
        free(wd);
        return SHIV_ERR_IO;
    }
    OPENFILENAMEW ofn;
    ZeroMemory(&ofn, sizeof(ofn));
    ofn.lStructSize = sizeof(ofn);
    ofn.lpstrFilter = filter;
    ofn.lpstrFile = buf;
    ofn.nMaxFile = (DWORD)buf_chars;
    ofn.lpstrInitialDir = (wd && wd[0] != L'\0') ? wd : NULL;
    ofn.lpstrTitle = (wt && wt[0] != L'\0') ? wt : NULL;
    ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
        | (multi ? OFN_ALLOWMULTISELECT : 0u);
    BOOL ok = GetOpenFileNameW(&ofn);
    free(wt);
    free(wd);
    if (!ok) {
        free(buf);
        return (CommDlgExtendedError() == 0u) ? SHIV_CANCELLED : SHIV_ERR_FAILED;
    }
    ByteBuf out = { 0 };
    size_t first_len = wcslen(buf);
    if (multi && buf[first_len + 1u] != L'\0') {
        const wchar_t *dir = buf;
        const wchar_t *p = buf + first_len + 1u;
        bool add_sep = first_len > 0u && dir[first_len - 1u] != L'\\' && dir[first_len - 1u] != L'/';
        while (*p != L'\0') {
            wchar_t full[4096];
            int n = swprintf(full, sizeof(full) / sizeof(full[0]), add_sep ? L"%ls\\%ls" : L"%ls%ls", dir, p);
            if (n > 0 && (size_t)n < sizeof(full) / sizeof(full[0])) {
                uint8_t *u = NULL;
                uint64_t ul = 0u;
                if (win_wide_to_utf8(full, (size_t)n, &u, &ul)) {
                    if (out.len > 0u) (void)shiv_plat_i_bb_append(&out, "\n", 1u);
                    (void)shiv_plat_i_bb_append(&out, u, (size_t)ul);
                    free(u);
                }
            }
            p += wcslen(p) + 1u;
        }
    } else {
        uint8_t *u = NULL;
        uint64_t ul = 0u;
        if (win_wide_to_utf8(buf, first_len, &u, &ul)) {
            (void)shiv_plat_i_bb_append(&out, u, (size_t)ul);
            free(u);
        }
    }
    free(buf);
    if (out.len == 0u) {
        shiv_plat_i_bb_free(&out);
        return SHIV_CANCELLED;
    }
    return shiv_plat_i_buf_store(out.data, (uint64_t)out.len, out_tok, out_len);
}

int32_t shiv_plat_save_file(
    const uint8_t *title, uint64_t title_len,
    const uint8_t *start_dir, uint64_t start_len,
    const uint8_t *default_name, uint64_t name_len,
    const uint8_t *exts_nl, uint64_t exts_len,
    uint64_t *out_tok, uint64_t *out_len
) {
    if (!out_tok || !out_len) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    *out_len = 0u;
    wchar_t *wt = win_utf8_to_wide(title, title_len, 1024u);
    wchar_t *wd = (start_len > 0u) ? win_utf8_to_wide(start_dir, start_len, SHIV_MAX_PATH_BYTES) : NULL;
    wchar_t *wn = (name_len > 0u) ? win_utf8_to_wide(default_name, name_len, 512u) : NULL;
    wchar_t filter[1280];
    if (!build_ext_filter(exts_nl, exts_len, filter, sizeof(filter) / sizeof(filter[0]))) {
        free(wt); free(wd); free(wn);
        return SHIV_ERR_INVALID_ARG;
    }
    wchar_t buf[4096];
    ZeroMemory(buf, sizeof(buf));
    if (wn) wcsncpy(buf, wn, (sizeof(buf) / sizeof(buf[0])) - 1u);
    OPENFILENAMEW ofn;
    ZeroMemory(&ofn, sizeof(ofn));
    ofn.lStructSize = sizeof(ofn);
    ofn.lpstrFilter = filter;
    ofn.lpstrFile = buf;
    ofn.nMaxFile = (DWORD)(sizeof(buf) / sizeof(buf[0]));
    ofn.lpstrInitialDir = (wd && wd[0] != L'\0') ? wd : NULL;
    ofn.lpstrTitle = (wt && wt[0] != L'\0') ? wt : NULL;
    ofn.Flags = OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    BOOL ok = GetSaveFileNameW(&ofn);
    free(wt); free(wd); free(wn);
    if (!ok) {
        return (CommDlgExtendedError() == 0u) ? SHIV_CANCELLED : SHIV_ERR_FAILED;
    }
    uint8_t *utf8 = NULL;
    uint64_t ulen = 0u;
    if (!win_wide_to_utf8(buf, wcslen(buf), &utf8, &ulen)) return SHIV_ERR_IO;
    return shiv_plat_i_buf_store(utf8, ulen, out_tok, out_len);
}

int32_t shiv_plat_pick_folder(
    const uint8_t *title, uint64_t title_len,
    const uint8_t *start_dir, uint64_t start_len,
    uint64_t *out_tok, uint64_t *out_len
) {
    (void)start_dir;
    (void)start_len;
    if (!out_tok || !out_len) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    *out_len = 0u;
    wchar_t *wt = win_utf8_to_wide(title, title_len, 1024u);
    wchar_t display[MAX_PATH];
    ZeroMemory(display, sizeof(display));
    BROWSEINFOW bi;
    ZeroMemory(&bi, sizeof(bi));
    bi.pszDisplayName = display;
    bi.lpszTitle = (wt && wt[0] != L'\0') ? wt : NULL;
    bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
    PIDLIST_ABSOLUTE pidl = SHBrowseForFolderW(&bi);
    free(wt);
    if (!pidl) return SHIV_CANCELLED;
    wchar_t path_buf[4096];
    BOOL got = SHGetPathFromIDListW(pidl, path_buf);
    CoTaskMemFree(pidl);
    if (!got) return SHIV_ERR_FAILED;
    uint8_t *utf8 = NULL;
    uint64_t ulen = 0u;
    if (!win_wide_to_utf8(path_buf, wcslen(path_buf), &utf8, &ulen)) return SHIV_ERR_IO;
    return shiv_plat_i_buf_store(utf8, ulen, out_tok, out_len);
}

#endif // _WIN32
