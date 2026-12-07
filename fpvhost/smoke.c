/* Offline check of fpvhost.dll: start, spawn, let it write a fake camera object for 3 s. */
#include <windows.h>
#include <stdint.h>
#include <stdio.h>

typedef struct {
    uint32_t magic, version;
    volatile LONG request, done;
    uint32_t command;
    float spawn[3], heading, ground;
    volatile int64_t camera;
    volatile LONG writing, state, writes;
    float position[3], speed_kmh;
    uint32_t armed;
    char message[160];
} Bridge;

int main(int argc, char **argv) {
    (void)argc;
    (void)argv;
    HMODULE m = LoadLibraryExW(L"fpvhost.dll", NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!m) { printf("load failed %lu\n", GetLastError()); return 1; }
    Bridge *(*start)(const wchar_t *) = (void *)GetProcAddress(m, "fpvhost_start");
    wchar_t dir[MAX_PATH];
    GetCurrentDirectoryW(MAX_PATH, dir);
    Bridge *b = start(dir);
    for (int i = 0; i < 300 && b->state == 0; i++) Sleep(20);
    printf("state %ld: %s\n", b->state, b->message);
    if (b->state != 1) return 1;
    static __declspec(align(16)) float cam[64];
    ((uintptr_t *)cam)[0] = 0x1234;
    b->spawn[0] = 100.0f; b->spawn[1] = 200.0f; b->spawn[2] = 30.0f;
    b->heading = 0.5f; b->ground = 30.0f;
    b->command = 1;
    InterlockedIncrement(&b->request);
    Sleep(100);
    b->camera = (int64_t)(uintptr_t)cam;
    Sleep(3000);
    printf("state %ld (%s), writes %ld, pos (%.2f %.2f %.2f) armed %u\n", b->state, b->message, b->writes,
           b->position[0], b->position[1], b->position[2], b->armed);
    float *r = cam + 8;
    printf("right (%.3f %.3f %.3f) fwd (%.3f %.3f %.3f) up (%.3f %.3f %.3f)\n", r[0], r[1], r[2], r[4], r[5], r[6], r[8], r[9], r[10]);
    int16_t sec[2];
    memcpy(sec, &cam[23], 4);
    printf("pos rem (%.3f %.3f) z %.3f sector (%d %d) -> (%.3f %.3f), fov %.1f\n", cam[20], cam[21], cam[22], sec[0], sec[1],
           cam[20] + sec[0] * 32.0f, cam[21] + sec[1] * 32.0f, cam[28]);
    b->camera = 0;
    b->command = 2;
    InterlockedIncrement(&b->request);
    Sleep(200);
    printf("state %ld (%s)\n", b->state, b->message);
    return 0;
}
