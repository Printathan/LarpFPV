/* SPDX-License-Identifier: GPL-3.0-or-later
 * Per-install INI in PengVIn's data directory. Paths and values stay UTF-8,
 * independent of LC_CTYPE in the game. Keep unrelated sections and keys. */
static char g_ini[PATH_MAX], g_custom_rates[PATH_MAX], g_toml[PATH_MAX];

static bool join_path(char *dst, size_t n, const char *dir, const char *name) {
    int len = snprintf(dst, n, "%s/%s", dir, name);
    return len >= 0 && (size_t)len < n;
}

static bool make_dirs(const char *path) {
    char dir[PATH_MAX];
    if (!path[0] || strlen(path) >= sizeof dir) return false;
    strcpy(dir, path);
    for (char *p = dir + 1; ; p++) {
        if (*p && *p != '/') continue;
        char c = *p;
        *p = 0;
        if (mkdir(dir, 0700) && errno != EEXIST) return false;
        if (!c) return true;
        *p = c;
    }
}

/* A mod path may be supplied before the first profile exists. */
static const char *ini_start(const char *s) {
    if (!strncmp(s, "\xef\xbb\xbf", 3)) s += 3;
    return s + strspn(s, " \t");
}

static bool ini_section(const char *s, const char *name) {
    if (*s != '[') return false;
    s = ini_start(s + 1);
    return !strncasecmp(s, name, strlen(name)) && *ini_start(s + strlen(name)) == ']';
}

static const char *ini_value(const char *s, const char *key) {
    if (strncasecmp(s, key, strlen(key))) return NULL;
    s = ini_start(s + strlen(key));
    return *s == '=' ? ini_start(s + 1) : NULL;
}

static size_t ini_read(const char *path, const char *section, const char *key, char *dst, size_t n) {
    dst[0] = 0;
    FILE *f = fopen(path, "r");
    if (!f) return 0;
    char *line = NULL;
    size_t capacity = 0;
    bool in = false;
    while (getline(&line, &capacity, f) >= 0) {
        const char *s = ini_start(line);
        if (*s == '[') in = ini_section(s, section);
        const char *v = in ? ini_value(s, key) : NULL;
        if (!v) continue;
        size_t len = strcspn(v, "\r\n#;");
        while (len && (v[len - 1] == ' ' || v[len - 1] == '\t')) --len;
        if (len > 1 && (*v == '"' || *v == '\'') && *v == v[len - 1]) {
            ++v;
            len -= 2;
        }
        if (len < n) {
            memcpy(dst, v, len);
            dst[len] = 0;
        }
        break;
    }
    free(line);
    fclose(f);
    return strlen(dst);
}

static size_t setting_text(const char *key, char *dst, size_t n) {
    return ini_read(g_ini, "settings", key, dst, n);
}

static int setting_int(const char *key, int fallback) {
    char value[48], *end;
    if (!setting_text(key, value, sizeof value)) return fallback;
    long n = strtol(value, &end, 10);
    if (*end || n < INT_MIN || n > INT_MAX) return fallback;
    return (int)n;
}

static void ini_append(FILE *f, const Setting *set, size_t count, bool seen[]) {
    for (size_t i = 0; i < count; ++i) {
        if (!seen[i]) fprintf(f, "%s=%s\n", set[i].key, set[i].value);
        seen[i] = true;
    }
}

/* The Fly tab sends a whole batch. Never expose half a save to libfpv's
 * callbacks, and leave the last complete INI alone on write failure. */
static bool ini_replace(const Setting *set, size_t count) {
    bool seen[MAX_OPTIONS + 4] = {0};
    if (count > sizeof seen / sizeof seen[0]) return false;
    for (size_t i = 0; i < count; ++i)
        if (strpbrk(set[i].value, "\r\n")) return false;
    char tmp[sizeof g_ini + 16];
    snprintf(tmp, sizeof tmp, "%s.XXXXXX", g_ini);
    int fd = mkstemp(tmp);
    if (fd < 0) return false;
    FILE *out = fdopen(fd, "w");
    if (!out) {
        close(fd);
        unlink(tmp);
        return false;
    }
    FILE *in = fopen(g_ini, "r");
    bool ok = in || errno == ENOENT;
    char *line = NULL;
    size_t cap = 0;
    bool settings = false, found = false, needs_lf = false;
    while (in && getline(&line, &cap, in) >= 0) {
        const char *s = ini_start(line);
        if (*s == '[') {
            if (settings) ini_append(out, set, count, seen);
            settings = ini_section(s, "settings");
            found |= settings;
        }
        needs_lf = !strchr(line, '\n');
        size_t i = 0;
        if (settings) {
            for (; i < count; ++i) {
                const char *v = ini_value(s, set[i].key);
                if (!v) continue;
                const char *end = v + strcspn(v, "#;\r\n");
                while (end > v && (end[-1] == ' ' || end[-1] == '\t')) --end;
                fwrite(line, 1, (size_t)(v - line), out);
                fputs(set[i].value, out);
                fputs(end, out);
                seen[i] = true;
                break;
            }
        }
        if (!settings || i == count) fputs(line, out);
    }
    free(line);
    if (in) {
        if (ferror(in) || !feof(in)) ok = false;
        fclose(in);
    }
    if (needs_lf) fputc('\n', out);
    if (!found) fputs("[settings]\n", out);
    if (!found || settings) ini_append(out, set, count, seen);
    if (ferror(out) || fflush(out) || fsync(fd)) ok = false;
    if (fclose(out)) ok = false;
    if (ok && !rename(tmp, g_ini)) return true;
    unlink(tmp);
    return false;
}

static void settings_write(const Setting *set, size_t count) {
    /* Wind may be saved from a render thread as the host saves other rows. */
    static pthread_mutex_t writer = PTHREAD_MUTEX_INITIALIZER;
    pthread_mutex_lock(&writer);
    if (!ini_replace(set, count)) logf_("could not save larpfpv.ini");
    pthread_mutex_unlock(&writer);
}
